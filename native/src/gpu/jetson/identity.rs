use super::Gpu;
use std::{
    fs, io,
    path::Path,
    process::{Command, Stdio},
};

fn dt(root: &Path, property: &str) -> String {
    fs::read_to_string(root.join("proc/device-tree").join(property))
        .unwrap_or_default()
        .trim_end_matches(['\0', '\n'])
        .to_owned()
}

fn thor(model: &str, compatible: &str) -> bool {
    compatible.split('\0').any(|s| s == "nvidia,tegra264")
        || (model.contains("jetson")
            && ["thor", "t5000", "t4000"]
                .iter()
                .any(|name| model.contains(name)))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Backend {
    Sysfs,
    Nvml,
}

pub(crate) fn backend(root: &Path) -> Option<Backend> {
    select_backend(
        root,
        &dt(root, "model").to_ascii_lowercase(),
        &dt(root, "compatible"),
    )
}

fn select_backend(root: &Path, lower: &str, compatible: &str) -> Option<Backend> {
    if thor(lower, compatible) {
        return Some(Backend::Nvml);
    }
    let is_jetson = root.join("etc/nv_tegra_release").exists()
        || lower.contains("jetson")
        || (lower.contains("nvidia") && lower.contains("tegra"))
        || compatible
            .split('\0')
            .any(|s| s.to_ascii_lowercase().contains("jetson"));
    is_jetson.then_some(Backend::Sysfs)
}

pub(super) fn board(root: &Path) -> io::Result<Gpu> {
    let model = dt(root, "model");
    let compatible = dt(root, "compatible");
    let lower = model.to_lowercase();
    let compatible_model = compatible
        .split('\0')
        .find(|s| s.to_ascii_lowercase().contains("jetson"));
    if select_backend(root, &lower, &compatible).is_none() {
        return Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "NVIDIA Jetson board not detected",
        ));
    }
    let cc = if thor(&lower, &compatible) {
        Some("11.0")
    } else {
        [
            ("orin", "tegra234", "8.7"),
            ("xavier", "tegra194", "7.2"),
            ("tx2", "tegra186", "6.2"),
            ("nano", "tegra210", "5.3"),
            ("tx1", "tegra210", "5.3"),
        ]
        .into_iter()
        .find(|(name, soc, _)| {
            lower.contains(name)
                || compatible
                    .split('\0')
                    .any(|entry| entry.strip_prefix("nvidia,") == Some(*soc))
        })
        .map(|(_, _, cc)| cc)
    };
    let name = if model.is_empty() {
        compatible_model.unwrap_or("NVIDIA Jetson").to_owned()
    } else {
        model
    };
    Ok(Gpu {
        name,
        driver: l4t_version(root),
        compute_capability: cc.map(str::to_owned),
        cuda: toolkit_version(root),
        ..Gpu::default()
    })
}

pub(crate) fn l4t_version(root: &Path) -> Option<String> {
    fs::read_to_string(root.join("etc/nv_tegra_release"))
        .ok()
        .and_then(|s| {
            let (_, release) = s.split_once("# R")?;
            let major: u32 = release.split_whitespace().next()?.parse().ok()?;
            let rev = release.split_once("REVISION:")?.1.split(',').next()?.trim();
            if rev.is_empty() || !rev.split('.').all(|n| n.parse::<u32>().is_ok()) {
                return None;
            }
            Some(format!("L4T {major}.{rev}"))
        })
}

fn major_minor(s: &str) -> Option<String> {
    let mut parts = s.trim().split('.');
    let major: u32 = parts.next()?.parse().ok()?;
    let minor: u32 = parts.next()?.parse().ok()?;
    Some(format!("{major}.{minor}"))
}

fn toolkit_version(root: &Path) -> Option<String> {
    let cuda = root.join("usr/local/cuda");
    // In NVIDIA's toolkit manifest the top-level cuda record identifies the
    // distribution; neighbouring component records have independent versions.
    let manifest = fs::read_to_string(cuda.join("version.json")).ok();
    let from_manifest = manifest.as_deref().and_then(|s| {
        let object = s
            .split_once("\"cuda\"")?
            .1
            .trim_start()
            .strip_prefix(':')?
            .trim_start()
            .strip_prefix('{')?;
        let record = object.split_once('}')?.0;
        let value = record
            .split_once("\"version\"")?
            .1
            .trim_start()
            .strip_prefix(':')?
            .trim_start()
            .strip_prefix('"')?;
        major_minor(value.split_once('"')?.0)
    });
    from_manifest.or_else(|| {
        fs::read_to_string(cuda.join("version.txt"))
            .ok()?
            .split_whitespace()
            .find_map(major_minor)
    })
}

// Jetson Linux ships GNU coreutils. Bound optional utility queries at startup;
// kernel sampling and hardware operation never depend on these tools.
fn query(command: &str, args: &[&str]) -> Option<String> {
    let output = Command::new("timeout")
        .args(["--kill-after=1s", "1s", command])
        .args(args)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    output
        .status
        .success()
        .then(|| String::from_utf8_lossy(&output.stdout).into_owned())
}

pub(super) fn read_tools(gpu: &mut Gpu) {
    if gpu.cuda.is_none() {
        gpu.cuda = query("nvcc", &["--version"])
            .and_then(|text| major_minor(text.split_once("release ")?.1.split(',').next()?));
    }
    // A machine can also have a discrete GPU. Only use identity from a row
    // explicitly naming the integrated Tegra device.
    if let Some(smi) = query(
        "nvidia-smi",
        &[
            "--query-gpu=name,driver_version,uuid",
            "--format=csv,noheader,nounits",
        ],
    ) {
        if let Some((driver, uuid)) = integrated_identity(&smi) {
            if let Some(driver) = driver {
                gpu.driver = Some(match gpu.driver.take() {
                    Some(l4t) => format!("{driver} / {l4t}"),
                    None => driver.into(),
                });
            }
            gpu.uuid = uuid.map(str::to_owned);
        }
    }
    if let Some(info) = &mut gpu.jetson {
        info.power_mode = power_mode();
    }
}

pub(crate) fn power_mode() -> Option<String> {
    query("nvpmodel", &["-q"]).and_then(|s| {
        s.lines()
            .find_map(|line| line.trim().strip_prefix("NV Power Mode:"))
            .map(str::trim)
            .filter(|v| !v.is_empty())
            .map(str::to_owned)
    })
}

fn integrated_identity(text: &str) -> Option<(Option<&str>, Option<&str>)> {
    for row in text.lines() {
        let mut fields = row.split(',').map(str::trim);
        let name = fields.next()?.to_ascii_lowercase();
        if !["orin", "xavier", "tegra", "jetson"]
            .iter()
            .any(|s| name.contains(s))
        {
            continue;
        }
        let present = |s: &&str| !matches!(*s, "" | "N/A" | "[N/A]");
        return Some((fields.next().filter(present), fields.next().filter(present)));
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn smi_identity_belongs_to_the_integrated_gpu() {
        let rows = "NVIDIA RTX A6000, 540.4, GPU-other\nOrin (nvgpu), 540.4, GPU-integrated";
        assert_eq!(
            integrated_identity(rows),
            Some((Some("540.4"), Some("GPU-integrated")))
        );
        assert_eq!(
            integrated_identity("NVIDIA RTX A6000, 540.4, GPU-other"),
            None
        );
        assert_eq!(
            integrated_identity("Orin (nvgpu), N/A, [N/A]"),
            Some((None, None))
        );
    }
}
