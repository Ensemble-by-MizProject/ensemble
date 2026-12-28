use super::OsProcessTelemetryDto;
use std::{collections::BTreeSet, fs, path::Path};

// Only follow child lists belonging to this app and its WebKit helpers. In
// particular, don't follow desktop openers into an external browser or editor.
fn children(dir: &Path) -> BTreeSet<u32> {
    let mut pids = BTreeSet::new();
    if let Ok(tasks) = fs::read_dir(dir.join("task")) {
        for task in tasks.flatten() {
            if let Ok(list) = fs::read_to_string(task.path().join("children")) {
                pids.extend(
                    list.split_whitespace()
                        .filter_map(|pid| pid.parse::<u32>().ok()),
                );
            }
        }
    }
    pids
}

fn read_process(
    stat: &str,
    parent: Option<u32>,
    ticks: f64,
    page: u64,
) -> Option<OsProcessTelemetryDto> {
    let (pid, rest) = stat.split_once(" (")?;
    let (name, fields) = rest.rsplit_once(") ")?;
    let mut fields = fields.split_ascii_whitespace();
    let ppid = fields.nth(1)?.parse::<u32>().ok()?;
    let name = if let Some(parent) = parent {
        if parent != ppid {
            return None;
        }
        // Linux may truncate the thread name to 15 bytes.
        match name {
            "WebKitWebProces" | "WebKitWebProcess" => "WebKit Web Process",
            "WebKitNetworkPr" | "WebKitNetworkProcess" => "WebKit Network Process",
            "WebKitGPUProces" | "WebKitGPUProcess" => "WebKit GPU Process",
            "bwrap" | "xdg-dbus-proxy" => name,
            _ => return None,
        }
    } else {
        "Ensemble"
    };
    // Fields 14, 15, 22 and 24 of the kernel stat record.
    let user: u64 = fields.nth(9)?.parse().ok()?;
    let kernel: u64 = fields.next()?.parse().ok()?;
    let start_id = fields.nth(6)?.to_string();
    let pages: u64 = fields.nth(1)?.parse().ok()?;
    Some(OsProcessTelemetryDto {
        pid: pid.parse().ok()?,
        name: name.into(),
        start_id,
        cpu_time_ms: (user + kernel) as f64 * 1000.0 / ticks,
        resident_bytes: pages.saturating_mul(page),
    })
}

pub(super) fn processes() -> Vec<OsProcessTelemetryDto> {
    // SAFETY: sysconf takes a constant selector and no pointers.
    let (ticks, page) = unsafe {
        (
            libc::sysconf(libc::_SC_CLK_TCK),
            libc::sysconf(libc::_SC_PAGESIZE),
        )
    };
    if ticks <= 0 || page <= 0 {
        return Vec::new();
    }
    collect(
        Path::new("/proc"),
        std::process::id(),
        ticks as f64,
        page as u64,
    )
}

fn collect(root: &Path, main: u32, ticks: f64, page: u64) -> Vec<OsProcessTelemetryDto> {
    let mut pending = vec![(main, None)];
    let mut seen = BTreeSet::new();
    let mut rows = Vec::new();
    while let Some((pid, parent)) = pending.pop() {
        if !seen.insert(pid) {
            continue;
        }
        let dir = root.join(pid.to_string());
        let Ok(stat) = fs::read_to_string(dir.join("stat")) else {
            continue;
        };
        let Some(row) = read_process(&stat, parent, ticks, page) else {
            continue;
        };
        if row.pid != pid {
            continue;
        }
        pending.extend(
            children(&dir)
                .into_iter()
                .rev()
                .map(|child| (child, Some(pid))),
        );
        rows.push(row);
    }
    rows
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn samples_this_process() {
        let rows = processes();
        assert_eq!(rows[0].pid, std::process::id());
        assert!(rows[0].resident_bytes > 0);
        assert!(rows[0].cpu_time_ms.is_finite());
    }

    #[test]
    fn follows_owned_helpers_only_and_checks_parentage() {
        let fixture = tempfile::tempdir().unwrap();
        for (pid, name, parent, kids) in [
            (1, "ensemble (dev)", 0, "2 3 4 5 2"),
            (2, "bwrap", 1, "6"),
            (3, "xdg-open", 1, "7"),
            (4, "WebKitWebProces", 8, ""),
            (6, "WebKitWebProces", 2, ""),
            (7, "WebKitWebProces", 3, ""),
            (8, "ensemble", 0, ""),
        ] {
            let dir = fixture.path().join(pid.to_string());
            fs::create_dir_all(dir.join("task/123")).unwrap();
            fs::write(dir.join("task/123/children"), kids).unwrap();
            fs::write(
                dir.join("stat"),
                format!("{pid} ({name}) S {parent} 0 0 0 0 0 0 0 0 0 11 4 0 0 0 0 0 0 456 0 10"),
            )
            .unwrap();
        }
        let rows = collect(fixture.path(), 1, 100., 4096);
        assert_eq!(rows.iter().map(|p| p.pid).collect::<Vec<_>>(), [1, 2, 6]);
        assert_eq!(rows[0].cpu_time_ms, 150.);
        assert_eq!(rows[0].resident_bytes, 40960);
        assert_eq!(rows[0].start_id, "456");
    }
}
