use std::collections::{HashMap, HashSet};

use nvml_wrapper::{
    device::Device,
    enums::device::UsedGpuMemory,
    error::{nvml_sym, nvml_try, nvml_try_count, NvmlError},
    struct_wrappers::device::ProcessInfo,
};
use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System, Uid, UpdateKind};

use super::super::Process;

pub(super) struct Entry {
    pid: u32,
    kind: &'static str,
    memory: Option<u64>,
}

pub(super) fn entries(device: &Device<'_>) -> Option<Vec<Entry>> {
    let lib = device.nvml().lib();
    let compute = on_missing(device.running_compute_processes(), || {
        device.running_compute_processes_v2()
    });
    let graphics = on_missing(device.running_graphics_processes(), || {
        device.running_graphics_processes_v2()
    });
    let mps = on_missing(device.mps_running_compute_processes(), || {
        let query = nvml_sym(lib.nvmlDeviceGetMPSComputeRunningProcesses_v2.as_ref())?;
        // SAFETY: this symbol and its v2 record type come from the device's live library.
        let records = unsafe { legacy_records(device.handle(), *query) }?;
        Ok(records.into_iter().map(ProcessInfo::from).collect())
    });
    let lists = [
        (
            "compute",
            compute,
            &lib.nvmlDeviceGetComputeRunningProcesses,
        ),
        (
            "graphics",
            graphics,
            &lib.nvmlDeviceGetGraphicsRunningProcesses,
        ),
        ("mps", mps, &lib.nvmlDeviceGetMPSComputeRunningProcesses),
    ];
    flatten(lists.map(|(kind, result, v1)| {
        (
            kind,
            on_missing(result, || {
                let query = nvml_sym(v1.as_ref())?;
                // SAFETY: all three unversioned functions take the smaller v1
                // record. Using the v2 stride here would mix data between PIDs.
                let records = unsafe { legacy_records(device.handle(), *query) }?;
                Ok(records
                    .into_iter()
                    .map(|p| ProcessInfo {
                        pid: p.pid,
                        used_gpu_memory: p.usedGpuMemory.into(),
                        gpu_instance_id: None,
                        compute_instance_id: None,
                    })
                    .collect())
            }),
        )
    }))
}

fn on_missing<T>(
    value: Result<T, NvmlError>,
    older: impl FnOnce() -> Result<T, NvmlError>,
) -> Result<T, NvmlError> {
    match value {
        Err(NvmlError::FailedToLoadSymbol(_)) => older(),
        other => other,
    }
}

// Older drivers expose these versioned symbols through the wrapper's raw API.
// The caller must supply a valid NVML device and a process-list query with its
// original ABI, which initializes the returned number of records on success.
unsafe fn legacy_records<Handle: Copy, Record>(
    handle: Handle,
    query: unsafe extern "C" fn(Handle, *mut u32, *mut Record) -> u32,
) -> Result<Vec<Record>, NvmlError> {
    let mut count = 0;
    nvml_try_count(unsafe { query(handle, &mut count, std::ptr::null_mut()) })?;
    if count == 0 {
        return Ok(Vec::new());
    }
    // Leave room for processes starting between the count and data queries.
    let capacity = count.saturating_add(5);
    let mut records = Vec::with_capacity(capacity as usize);
    count = capacity;
    nvml_try(unsafe { query(handle, &mut count, records.as_mut_ptr()) })?;
    if count > capacity {
        return Err(NvmlError::InsufficientSize(Some(count as usize)));
    }
    // SAFETY: the successful call initialized exactly these records.
    unsafe { records.set_len(count as usize) };
    Ok(records)
}

fn flatten(lists: [(&'static str, Result<Vec<ProcessInfo>, NvmlError>); 3]) -> Option<Vec<Entry>> {
    let mut entries = None;
    let mut seen = HashSet::new();
    for (kind, result) in lists {
        let Ok(values) = result else { continue };
        let entries = entries.get_or_insert_with(Vec::new);
        for value in values {
            if seen.insert((kind, value.pid)) {
                let memory = match value.used_gpu_memory {
                    UsedGpuMemory::Used(bytes) => Some(bytes),
                    UsedGpuMemory::Unavailable => None, // Windows WDDM
                };
                entries.push(Entry {
                    pid: value.pid,
                    kind,
                    memory,
                });
            }
        }
    }
    entries
}

pub(super) fn current_uid() -> Option<Uid> {
    let mut system = System::new();
    let pid = Pid::from_u32(std::process::id());
    system.refresh_processes_specifics(
        ProcessesToUpdate::Some(&[pid]),
        true,
        ProcessRefreshKind::nothing()
            .without_tasks()
            .with_user(UpdateKind::Always),
    );
    system.process(pid)?.user_id().cloned()
}

/// Resolve ownership once per distinct PID for all cards. A fresh process map
/// per poll drops exited GPU jobs and avoids retaining stale owner/argv data.
pub(super) fn resolve(
    cards: Vec<Option<Vec<Entry>>>,
    current: Option<&Uid>,
) -> Vec<Option<Vec<Process>>> {
    let Some(current) = current else {
        return cards.into_iter().map(|_| None).collect();
    };
    let mut pids: Vec<_> = cards
        .iter()
        .flatten()
        .flatten()
        .map(|p| Pid::from_u32(p.pid))
        .collect();
    pids.sort_unstable();
    pids.dedup();
    let mut system = System::new();
    let mut owners = HashMap::new();
    if !pids.is_empty() {
        let basics = ProcessRefreshKind::nothing().without_tasks();
        system.refresh_processes_specifics(
            ProcessesToUpdate::Some(&pids),
            true,
            basics.with_user(UpdateKind::Always),
        );
        for pid in &pids {
            if let Some(owner) = system.process(*pid).and_then(|p| p.user_id()) {
                owners.insert(*pid, owner == current);
            }
        }
        pids.retain(|pid| owners.get(pid) == Some(&true));
        if !pids.is_empty() {
            // Re-check the owner on this second lookup in case the OS reused a PID.
            system.refresh_processes_specifics(
                ProcessesToUpdate::Some(&pids),
                true,
                basics
                    .with_user(UpdateKind::Always)
                    .with_cmd(UpdateKind::Always),
            );
        }
    }
    cards
        .into_iter()
        .map(|entries| {
            let entries = entries?;
            // In a container NVML can return host PIDs which are invisible in our
            // PID namespace. Such a list cannot establish that this user has no jobs.
            let has_unresolved = entries
                .iter()
                .any(|entry| !owners.contains_key(&Pid::from_u32(entry.pid)));
            let mut rows: Vec<_> = entries
                .into_iter()
                .filter_map(|entry| {
                    let pid = Pid::from_u32(entry.pid);
                    if owners.get(&pid) != Some(&true) {
                        return None;
                    }
                    let proc = system.process(pid)?;
                    if proc.user_id() != Some(current) {
                        return None;
                    }
                    let name = proc.name().to_string_lossy().into_owned();
                    let command = proc
                        .cmd()
                        .iter()
                        .map(|arg| arg.to_string_lossy())
                        .collect::<Vec<_>>()
                        .join(" ");
                    Some(Process {
                        pid: entry.pid,
                        kind: entry.kind.into(),
                        name,
                        command,
                        memory: entry.memory,
                    })
                })
                .collect();
            rows.sort_by(|a, b| {
                b.memory
                    .cmp(&a.memory)
                    .then(a.pid.cmp(&b.pid))
                    .then(a.kind.cmp(&b.kind))
            });
            if rows.is_empty() && has_unresolved {
                None
            } else {
                Some(rows)
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn old_driver_uses_its_own_process_record_stride() {
        #[repr(C)]
        #[derive(Clone, Copy)]
        struct V1 {
            pid: u32,
            memory: u64,
        }
        unsafe extern "C" fn legacy(_: u32, count: *mut u32, records: *mut V1) -> u32 {
            let processes = [
                V1 {
                    pid: 123,
                    memory: u64::MAX,
                },
                V1 {
                    pid: 456,
                    memory: 8192,
                },
            ];
            // SAFETY: legacy_records supplies the count pointer and storage for
            // the advertised number of records on its second call.
            unsafe {
                if records.is_null() || *count < 2 {
                    *count = 2;
                    return 7; // NVML_ERROR_INSUFFICIENT_SIZE
                }
                records.copy_from_nonoverlapping(processes.as_ptr(), 2);
                *count = 2;
            }
            0
        }
        let records = on_missing(Err(NvmlError::FailedToLoadSymbol("v3".into())), || {
            // SAFETY: test stub accepts this dummy handle and implements the v1 ABI.
            unsafe { legacy_records(0, legacy) }
        })
        .unwrap();
        assert_eq!(
            (records[0].pid, records[1].pid, records[1].memory),
            (123, 456, 8192)
        );
        assert!(matches!(
            on_missing::<()>(Err(NvmlError::NoPermission), || panic!("older API called")),
            Err(NvmlError::NoPermission)
        ));
    }

    fn info(pid: u32, memory: UsedGpuMemory) -> ProcessInfo {
        ProcessInfo {
            pid,
            used_gpu_memory: memory,
            gpu_instance_id: None,
            compute_instance_id: None,
        }
    }

    #[test]
    fn deduplicates_within_each_api_and_preserves_missing_memory() {
        let pid = std::process::id();
        let raw = flatten([
            (
                "compute",
                Ok(vec![
                    info(pid, UsedGpuMemory::Unavailable),
                    info(pid, UsedGpuMemory::Unavailable),
                ]),
            ),
            ("graphics", Ok(vec![info(pid, UsedGpuMemory::Used(0))])),
            ("mps", Err(NvmlError::NotSupported)),
        ]);
        let rows = resolve(vec![raw], current_uid().as_ref())
            .remove(0)
            .unwrap();
        assert_eq!(rows.len(), 2);
        assert_eq!(
            (rows[0].kind.as_str(), rows[0].memory),
            ("graphics", Some(0))
        );
        assert_eq!((rows[1].kind.as_str(), rows[1].memory), ("compute", None));
        assert!(!rows[0].command.is_empty());
    }

    #[test]
    fn unavailable_api_and_invisible_pids_are_distinct_from_no_jobs() {
        use NvmlError::NotSupported;
        let failed = flatten([
            ("compute", Err(NotSupported)),
            ("graphics", Err(NotSupported)),
            ("mps", Err(NotSupported)),
        ]);
        let invisible = vec![Entry {
            pid: i32::MAX as u32,
            kind: "compute",
            memory: Some(0),
        }];
        let rows = resolve(
            vec![failed, Some(vec![]), Some(invisible)],
            current_uid().as_ref(),
        );
        assert!(rows[0].is_none());
        assert!(rows[1].as_ref().unwrap().is_empty());
        assert!(rows[2].is_none());
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn a_visible_process_owned_by_another_uid_is_not_displayed() {
        let other = if *current_uid().unwrap() == 0 {
            "1"
        } else {
            "0"
        };
        let raw = vec![Entry {
            pid: std::process::id(),
            kind: "compute",
            memory: Some(32),
        }];
        let rows = resolve(vec![Some(raw)], Some(&other.parse().unwrap()));
        assert!(rows[0].as_ref().unwrap().is_empty());
    }
}
