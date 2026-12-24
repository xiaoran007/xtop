use std::{fs, io, os::unix::fs::MetadataExt, path::Path};

use super::Process;

#[cfg(target_os = "linux")]
pub(super) fn current_uid() -> io::Result<u32> {
    let status = fs::read_to_string("/proc/self/status")?;
    status
        .lines()
        .find_map(|line| line.strip_prefix("Uid:"))
        .and_then(|ids| ids.split_ascii_whitespace().next()?.parse().ok())
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "missing current UID in procfs"))
}

// Tegra clients open these devices on the legacy nvhost and newer nvgpu drivers.
fn gpu_node(path: &Path) -> bool {
    matches!(
        path.to_str(),
        Some(
            "/dev/nvidia0"
                | "/dev/nvhost-gpu"
                | "/dev/nvhost-as-gpu"
                | "/dev/nvhost-ctrl-gpu"
                | "/dev/nvhost-tsg-gpu"
                | "/dev/nvgpu/igpu0/as"
                | "/dev/nvgpu/igpu0/channel"
                | "/dev/nvgpu/igpu0/ctrl"
                | "/dev/nvgpu/igpu0/tsg"
        )
    )
}

fn uses_gpu(directory: &Path) -> io::Result<bool> {
    let mut denied = None;
    for entry in fs::read_dir(directory.join("fd"))? {
        match entry.and_then(|fd| fs::read_link(fd.path())) {
            Ok(path) if gpu_node(&path) => return Ok(true),
            Err(e) if e.kind() == io::ErrorKind::PermissionDenied => denied = Some(e),
            _ => {}
        }
    }
    denied.map_or(Ok(false), Err)
}

fn clean(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes)
        .trim()
        .replace(char::is_control, " ")
}

/// These are observable clients with an open GPU device, not an allocation list.
pub(super) fn list(proc: &Path, uid: u32) -> Option<Vec<Process>> {
    let mut rows = Vec::new();
    let mut incomplete = false;
    for entry in fs::read_dir(proc).ok()? {
        let Ok(entry) = entry else {
            incomplete = true;
            continue;
        };
        let Some(pid) = entry
            .file_name()
            .to_str()
            .and_then(|s| s.parse::<u32>().ok())
        else {
            continue;
        };
        let dir = entry.path();
        let Ok(owner) = entry.metadata() else {
            continue;
        };
        if owner.uid() != uid {
            continue;
        }
        match uses_gpu(&dir) {
            Ok(true) => {}
            Err(e) if e.kind() == io::ErrorKind::PermissionDenied => {
                incomplete = true;
                continue;
            }
            _ => continue,
        }
        let name = fs::read(dir.join("comm"))
            .map(|bytes| clean(&bytes))
            .unwrap_or_default();
        let command = fs::read(dir.join("cmdline"))
            .map(|bytes| {
                bytes
                    .split(|b| *b == 0)
                    .filter(|arg| !arg.is_empty())
                    .map(clean)
                    .collect::<Vec<_>>()
                    .join(" ")
            })
            .unwrap_or_default();
        // A PID can vanish or be reassigned while the descriptor list is read.
        if !fs::metadata(&dir).is_ok_and(|m| m.uid() == uid && m.ino() == owner.ino()) {
            continue;
        }
        rows.push(Process {
            pid,
            name,
            command,
            kind: "jetson".into(),
            memory: None,
        });
    }
    rows.sort_unstable_by_key(|p| p.pid);
    if incomplete && rows.is_empty() {
        None
    } else {
        Some(rows)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{env, os::unix::fs::symlink};

    #[test]
    fn only_lists_current_users_open_gpu_nodes_and_never_invents_allocations() {
        let root = env::temp_dir().join(format!("xtop-jetson-clients-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        let uid = root.metadata().unwrap().uid();
        for (pid, target) in [
            (10, "/dev/nvgpu/igpu0/channel"),
            (11, "/dev/nvhost-gpu-other"),
            (4, "/dev/nvhost-gpu"),
        ] {
            let dir = root.join(pid.to_string());
            fs::create_dir_all(dir.join("fd")).unwrap();
            symlink(target, dir.join("fd/3")).unwrap();
            symlink(target, dir.join("fd/4")).unwrap();
            fs::write(dir.join("comm"), "client\n").unwrap();
            fs::write(dir.join("cmdline"), b"client\0--camera\0front\0").unwrap();
        }
        let rows = list(&root, uid).unwrap();
        assert_eq!(rows.iter().map(|p| p.pid).collect::<Vec<_>>(), [4, 10]);
        assert_eq!(rows[0].command, "client --camera front");
        assert_eq!(rows[0].name, "client");
        assert!(rows[0].memory.is_none());
        assert!(list(&root, uid.wrapping_add(1)).unwrap().is_empty());
        assert!(list(&root.join("missing"), uid).is_none());
        fs::remove_dir_all(root).unwrap();
    }
}
