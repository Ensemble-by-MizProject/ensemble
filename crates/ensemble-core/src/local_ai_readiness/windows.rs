#[cfg(windows)]
use ::windows::Win32::Graphics::{
    Direct3D::D3D_FEATURE_LEVEL_11_0,
    Direct3D12::{
        D3D12CreateDevice, ID3D12Device, D3D12_FEATURE_ARCHITECTURE1,
        D3D12_FEATURE_DATA_ARCHITECTURE1,
    },
    Dxgi::{
        CreateDXGIFactory1, IDXGIAdapter1, IDXGIFactory1, DXGI_ADAPTER_FLAG_REMOTE,
        DXGI_ADAPTER_FLAG_SOFTWARE,
    },
};

pub(super) struct Gpu {
    pub name: String,
    pub vendor: &'static str,
    pub vram_bytes: Option<u64>,
    pub estimated: bool,
    pub shared: bool,
}

fn adapter(name: &str, vendor_id: u32, ram: u64, uma: Option<bool>) -> Option<Gpu> {
    let name = name.trim();
    let lower = name.to_ascii_lowercase();
    if name.is_empty()
        || lower.contains("basic display")
        || lower.contains("basic render")
        || lower.contains("remote display")
        || lower == "software adapter"
    {
        return None;
    }
    let vendor = match vendor_id {
        0x8086 => "Intel",
        0x1002 => "AMD",
        0x10de => "NVIDIA",
        _ if lower.contains("intel") => "Intel",
        _ if lower.contains("amd") || lower.contains("radeon") => "AMD",
        _ if lower.contains("nvidia") || lower.contains("geforce") => "NVIDIA",
        _ => "GPU",
    };
    // Wine can expose the HD 630 as non-UMA with 3 GiB of synthetic dedicated VRAM.
    // Iris Xe MAX is discrete, and the Arc name alone doesn't identify the memory type.
    let integrated_intel = vendor == "Intel"
        && (lower.contains("hd graphics") || (lower.contains("iris") && !lower.contains("xe max")));
    let shared = integrated_intel
        || uma.unwrap_or_else(|| {
            vendor == "AMD"
                && (lower.ends_with("radeon(tm) graphics") || lower.ends_with("radeon graphics"))
        });
    Some(Gpu {
        name: name.to_owned(),
        vendor,
        vram_bytes: (!shared && ram > 0).then_some(ram),
        estimated: false,
        shared,
    })
}

#[cfg(windows)]
fn unified_memory(adapter: &IDXGIAdapter1) -> Option<bool> {
    let mut device: Option<ID3D12Device> = None;
    let mut info = D3D12_FEATURE_DATA_ARCHITECTURE1::default();
    // SAFETY: The live adapter and output slot outlast device creation. The feature
    // selector, writable buffer and size all refer to the same node-zero structure.
    unsafe {
        D3D12CreateDevice(adapter, D3D_FEATURE_LEVEL_11_0, &mut device).ok()?;
        device?
            .CheckFeatureSupport(
                D3D12_FEATURE_ARCHITECTURE1,
                std::ptr::from_mut(&mut info).cast(),
                std::mem::size_of_val(&info) as u32,
            )
            .ok()?;
    }
    Some(info.UMA.as_bool())
}

#[cfg(windows)]
fn probe_dxgi() -> Option<Gpu> {
    // SAFETY: The bindings own the COM references and allocate the descriptor.
    // Enumeration ends when DXGI runs out of adapters or reports a failure.
    let factory: IDXGIFactory1 = unsafe { CreateDXGIFactory1() }.ok()?;
    (0..)
        .map_while(|index| unsafe { factory.EnumAdapters1(index) }.ok())
        .filter_map(|gpu| {
            let desc = unsafe { gpu.GetDesc1() }.ok()?;
            if desc.Flags & (DXGI_ADAPTER_FLAG_SOFTWARE.0 | DXGI_ADAPTER_FLAG_REMOTE.0) as u32 != 0
            {
                return None;
            }
            let end = desc
                .Description
                .iter()
                .position(|&c| c == 0)
                .unwrap_or(desc.Description.len());
            adapter(
                &String::from_utf16_lossy(&desc.Description[..end]),
                desc.VendorId,
                desc.DedicatedVideoMemory as u64,
                unified_memory(&gpu),
            )
        })
        .max_by_key(|gpu| gpu.vram_bytes)
}

fn parse_wmi(output: &[u8]) -> Option<Gpu> {
    let result: serde_json::Value = serde_json::from_slice(output).ok()?;
    let rows = result
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or_else(|| std::slice::from_ref(&result));
    rows.iter()
        .filter_map(|row| {
            let ram = row.get("AdapterRAM").and_then(|v| v.as_u64()).unwrap_or(0);
            let mut gpu = adapter(row.get("Name")?.as_str()?, 0, ram, None)?;
            gpu.estimated = gpu.vram_bytes.is_some_and(|v| v >= 4_000_000_000);
            Some(gpu)
        })
        .max_by_key(|gpu| gpu.vram_bytes)
}

#[cfg(windows)]
pub(super) fn probe() -> Option<Gpu> {
    use std::os::windows::process::CommandExt;

    probe_dxgi().or_else(|| {
        let output = std::process::Command::new("powershell")
            .args([
                "-NoProfile",
                "-NonInteractive",
                "-Command",
                "[Console]::OutputEncoding = [Text.Encoding]::UTF8; Get-CimInstance Win32_VideoController | Select-Object Name,AdapterRAM | ConvertTo-Json -Compress",
            ])
            .creation_flags(0x0800_0000)
            .output()
            .ok()?;
        if !output.status.success() {
            return None;
        }
        parse_wmi(&output.stdout)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::local_ai_readiness::{GIB, MIB};

    #[test]
    fn uma_overrides_reserved_memory_and_model_name() {
        let gpu = adapter("AMD Radeon 780M", 0x1002, 2 * GIB, Some(true)).unwrap();
        assert!(gpu.shared);
        assert_eq!(gpu.vram_bytes, None);
        let discrete = adapter("Intel(R) Arc(TM) A770", 0x8086, 16 * GIB, Some(false)).unwrap();
        assert!(!discrete.shared);
        assert_eq!(discrete.vram_bytes, Some(16 * GIB));
        assert!(!discrete.estimated);
    }

    #[test]
    fn intel_hd_630_ignores_virtual_dedicated_memory_even_when_uma_is_false() {
        let gpu = adapter("Intel(R) HD Graphics 630", 0x8086, 3 * GIB, Some(false)).unwrap();
        assert!(gpu.shared);
        assert_eq!(gpu.vram_bytes, None);
    }

    #[test]
    fn wmi_identifies_intel_integrated_graphics_even_with_reserved_ram() {
        let gpu =
            parse_wmi(br#"{"Name":"Intel(R) HD Graphics 630","AdapterRAM":1073741824}"#).unwrap();
        assert_eq!(gpu.name, "Intel(R) HD Graphics 630");
        assert_eq!(gpu.vendor, "Intel");
        assert!(gpu.shared);
        assert_eq!(gpu.vram_bytes, None);
        assert!(!gpu.estimated);
    }

    #[test]
    fn wmi_prefers_dedicated_memory_over_a_larger_integrated_reservation() {
        let gpu = parse_wmi(
            br#"[
            {"Name":"Intel(R) UHD Graphics 630","AdapterRAM":4294967295},
            {"Name":"Microsoft Basic Render Driver","AdapterRAM":4294967295},
            {"Name":"AMD Radeon RX 560","AdapterRAM":2147483648}
        ]"#,
        )
        .unwrap();
        assert_eq!(gpu.vendor, "AMD");
        assert_eq!(gpu.vram_bytes, Some(2 * GIB));
        assert!(!gpu.shared);
    }

    #[test]
    fn wmi_distinguishes_capped_missing_and_shared_memory() {
        let capped =
            parse_wmi(br#"{"Name":"NVIDIA GeForce RTX 3060","AdapterRAM":4294967295}"#).unwrap();
        assert!(capped.estimated);
        let unknown = parse_wmi(br#"{"Name":"Intel(R) Arc(TM) A750","AdapterRAM":null}"#).unwrap();
        assert!(!unknown.shared);
        assert_eq!(unknown.vram_bytes, None);
        let iris = adapter("Intel(R) Iris(R) Xe Graphics", 0, 128 * MIB, None).unwrap();
        assert!(iris.shared);
        assert!(
            !adapter("Intel(R) Iris(R) Xe MAX Graphics", 0, 4 * GIB, None)
                .unwrap()
                .shared
        );
    }

    #[test]
    fn wmi_rejects_placeholders_and_broken_output() {
        assert!(parse_wmi(br#"[{},{"Name":"Microsoft Basic Display Adapter"},{"Name":"Microsoft Remote Display Adapter"}]"#).is_none());
        assert!(parse_wmi(b"").is_none());
        assert!(parse_wmi(b"invalid data").is_none());
    }
}
