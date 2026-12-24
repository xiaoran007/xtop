//! Read-only Linux telemetry shared by the ARM dashboards.

/// Return system memory in use and total capacity in KiB.
pub fn memory_kib(text: &str) -> Option<(u64, u64)> {
    let kib = |key: &str| -> Option<u64> {
        let mut fields = text
            .lines()
            .find_map(|line| line.strip_prefix(key))?
            .split_ascii_whitespace();
        let value = fields.next()?.parse().ok()?;
        (fields.next() == Some("kB")).then_some(value)
    };
    let total = kib("MemTotal:")?;
    (total > 0).then_some((total.checked_sub(kib("MemAvailable:")?)?, total))
}

/// System-wide used, total, and available memory in bytes.
pub fn memory_bytes(text: &str) -> Option<(u64, u64, u64)> {
    let (used, total) = memory_kib(text)?;
    let total = total.checked_mul(1024)?;
    let used = used.checked_mul(1024)?;
    Some((used, total, total - used))
}
