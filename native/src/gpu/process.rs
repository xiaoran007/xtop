use std::collections::{HashMap, HashSet};

use nvml_wrapper::{
    device::Device, enums::device::UsedGpuMemory, error::NvmlError,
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
    // Drivers predating the v3 entry points still expose the v2 ABI.
    let compute = device
        .running_compute_processes()
        .or_else(|error| match error {
            NvmlError::FailedToLoadSymbol(_) => device.running_compute_processes_v2(),
            _ => Err(error),
        });
    let graphics = device
        .running_graphics_processes()
        .or_else(|error| match error {
            NvmlError::FailedToLoadSymbol(_) => device.running_graphics_processes_v2(),
            _ => Err(error),
        });
    flatten([
        ("compute", compute),
        ("graphics", graphics),
        ("mps", device.mps_running_compute_processes()),
    ])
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
