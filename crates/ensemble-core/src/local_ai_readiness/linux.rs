use std::fs;
use std::path::Path;

pub(super) struct Gpu {
    pub name: String,
    pub vendor: &'static str,
    pub vram_bytes: Option<u64>,
    pub shared: bool,
}

pub(super) fn probe() -> Option<Gpu> {
    let paths = [
        "/usr/share/hwdata/pci.ids",
        "/usr/share/misc/pci.ids",
        "/usr/share/pci.ids",
    ];
    probe_drm(Path::new("/sys/class/drm"), || {
        paths.iter().find_map(|path| fs::read_to_string(path).ok())
    })
}

fn attribute(dir: &Path, key: &str) -> Option<String> {
    fs::read_to_string(dir.join(key))
        .ok()
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty())
}

fn pci_id(dir: &Path, key: &str) -> Option<u16> {
    let value = attribute(dir, key)?;
    u16::from_str_radix(value.trim_start_matches("0x"), 16).ok()
}

fn pci_model(ids: &str, vendor: u16, device: u16) -> Option<&str> {
    // Device IDs are vendor-local. Two tabs introduce subsystem IDs, not devices.
    let vendor_prefix = format!("{vendor:04x}  ");
    let device_prefix = format!("\t{device:04x}  ");
    let mut lines = ids.lines();
    lines.find(|line| line.starts_with(&vendor_prefix))?;
    lines
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .take_while(|line| line.starts_with('\t'))
        .find_map(|line| line.strip_prefix(&device_prefix))
        .map(str::trim)
        .filter(|model| !model.is_empty())
}

fn probe_drm(drm: &Path, load_ids: impl FnOnce() -> Option<String>) -> Option<Gpu> {
    let (dir, vendor_id, vendor, vram_bytes) = fs::read_dir(drm)
        .ok()?
        .flatten()
        .filter_map(|entry| {
            let filename = entry.file_name();
            filename
                .to_str()?
                .strip_prefix("card")?
                .parse::<u32>()
                .ok()?;
            let dir = entry.path().join("device");
            let vendor_id = pci_id(&dir, "vendor")?;
            let vendor = match vendor_id {
                0x1002 => "AMD",
                0x10de => "NVIDIA",
                0x8086 => "Intel",
                _ => return None,
            };
            let vram = attribute(&dir, "mem_info_vram_total")
                .and_then(|value| value.parse::<u64>().ok())
                .filter(|&bytes| bytes > 0);
            Some((dir, vendor_id, vendor, vram))
        })
        .max_by_key(|(_, _, _, vram)| *vram)?;

    // Intel's integrated display controller occupies 00:02.0. Discrete Arc
    // cards can also lack a VRAM counter, so missing VRAM alone is insufficient.
    let shared = vendor_id == 0x8086
        && vram_bytes.is_none()
        && attribute(&dir, "uevent").is_some_and(|event| {
            event
                .lines()
                .any(|line| line == "PCI_SLOT_NAME=0000:00:02.0")
        });
    let name = attribute(&dir, "product_name").unwrap_or_else(|| {
        let Some(device) = pci_id(&dir, "device") else {
            return format!("{vendor} GPU");
        };
        let ids = load_ids();
        let Some(model) = ids
            .as_deref()
            .and_then(|ids| pci_model(ids, vendor_id, device))
        else {
            return format!("{vendor} GPU ({vendor_id:04x}:{device:04x})");
        };
        let label = model
            .rsplit_once('[')
            .and_then(|(_, label)| label.strip_suffix(']'));
        format!("{vendor} {}", label.unwrap_or(model))
    });
    Some(Gpu {
        name,
        vendor,
        vram_bytes,
        shared,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::local_ai_readiness::GIB;

    fn add_card(
        root: &Path,
        card: &str,
        vendor: &str,
        device: &str,
        slot: &str,
    ) -> std::path::PathBuf {
        let dir = root.join(card).join("device");
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("vendor"), vendor).unwrap();
        fs::write(dir.join("device"), device).unwrap();
        fs::write(dir.join("uevent"), format!("PCI_SLOT_NAME={slot}\n")).unwrap();
        dir
    }

    #[test]
    fn intel_card_without_vram_or_product_name_uses_vendor_scoped_pci_id() {
        let drm = tempfile::tempdir().unwrap();
        add_card(drm.path(), "card1", "0x8086\n", "0x5912\n", "0000:00:02.0");
        let ids = "1234  Other\n\t5912  Other device\n8086  Intel\n\t5912  Kaby Lake-S GT2 [HD Graphics 630]\n";
        let gpu = probe_drm(drm.path(), || Some(ids.to_owned())).unwrap();
        assert_eq!(gpu.name, "Intel HD Graphics 630");
        assert!(gpu.shared);
        assert_eq!(gpu.vram_bytes, None);
        let fallback = probe_drm(drm.path(), || None).unwrap();
        assert_eq!(fallback.name, "Intel GPU (8086:5912)");
        assert!(fallback.shared);
    }

    #[test]
    fn missing_vram_on_a_discrete_intel_card_does_not_imply_shared_memory() {
        let drm = tempfile::tempdir().unwrap();
        add_card(drm.path(), "card0", "0x8086", "0x56a0", "0000:03:00.0");
        let gpu = probe_drm(drm.path(), || None).unwrap();
        assert_eq!(gpu.vendor, "Intel");
        assert!(!gpu.shared);
    }

    #[test]
    fn ignores_connectors_and_prefers_the_card_with_measured_vram() {
        let drm = tempfile::tempdir().unwrap();
        let connector = add_card(drm.path(), "card0-DP-1", "0x1002", "0x0000", "0000:01:00.0");
        fs::write(
            connector.join("mem_info_vram_total"),
            (16 * GIB).to_string(),
        )
        .unwrap();
        assert!(probe_drm(drm.path(), || None).is_none());
        add_card(drm.path(), "card0", "0x8086", "0x5912", "0000:00:02.0");
        let amd = add_card(drm.path(), "card2", "0x1002", "0x0001", "0000:02:00.0");
        fs::write(amd.join("product_name"), "Radeon\n").unwrap();
        fs::write(amd.join("mem_info_vram_total"), (8 * GIB).to_string()).unwrap();
        let gpu = probe_drm(drm.path(), || panic!("unnecessary PCI lookup")).unwrap();
        assert_eq!(gpu.name, "Radeon");
        assert_eq!(gpu.vram_bytes, Some(8 * GIB));
        assert!(!gpu.shared);
    }
}
