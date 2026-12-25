use serde::{Deserialize, Serialize};
use sysinfo::System;

#[cfg(target_os = "linux")]
mod linux;
#[cfg(any(windows, test))]
mod windows;

const GIB: u64 = 1024 * 1024 * 1024;
const MIB: u64 = 1024 * 1024;
const APPLE_SILICON: &str = "Apple Silicon";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct LocalAiHardwareSnapshot {
    pub os_name: String,
    pub cpu_brand: String,
    pub cpu_arch: String,
    pub physical_cores: usize,
    pub logical_threads: usize,
    pub simd_support: String,
    pub total_ram_bytes: u64,
    pub available_ram_bytes: u64,
    pub gpu_name: Option<String>,
    pub gpu_vendor: String,
    pub vram_bytes: Option<u64>,
    pub vram_estimated: bool,
    pub unified_memory: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct LocalAiScoreBreakdown {
    pub ram_points: u8,
    pub gpu_points: u8,
    pub cpu_points: u8,
    pub free_ram_penalty: u8,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct LocalAiReadinessReport {
    pub score: u8,
    pub tier: String,
    pub tier_label: String,
    pub summary: String,
    pub recommended_models: String,
    pub expected_speed: String,
    pub advisories: Vec<String>,
    pub hardware: LocalAiHardwareSnapshot,
    pub breakdown: LocalAiScoreBreakdown,
}

fn score_ram_bytes(total_ram_bytes: u64) -> u8 {
    if total_ram_bytes < 6 * GIB {
        4
    } else if total_ram_bytes < 8 * GIB {
        10
    } else if total_ram_bytes < 12 * GIB {
        16
    } else if total_ram_bytes < 16 * GIB {
        22
    } else if total_ram_bytes < 24 * GIB {
        28
    } else if total_ram_bytes < 32 * GIB {
        32
    } else {
        35
    }
}

fn score_vram_bytes(effective_vram: Option<u64>) -> u8 {
    let Some(vram) = effective_vram else {
        return 0;
    };
    if vram >= 24 * GIB {
        45
    } else if vram >= 16 * GIB {
        40
    } else if vram >= 12 * GIB {
        35
    } else if vram >= 8 * GIB {
        29
    } else if vram >= 6 * GIB {
        22
    } else if vram >= 4 * GIB {
        14
    } else if vram > 0 {
        8
    } else {
        0
    }
}

fn score_cpu(logical_threads: usize, simd_support: &str) -> u8 {
    let thread_pts = if logical_threads <= 2 {
        3
    } else if logical_threads <= 4 {
        6
    } else if logical_threads <= 8 {
        10
    } else if logical_threads <= 16 {
        14
    } else {
        16
    };
    let simd_bonus = match simd_support {
        "AVX-512" | "AVX2" | "NEON" => 4,
        _ => 0,
    };
    thread_pts + simd_bonus
}

pub fn evaluate_local_ai_readiness(hw: LocalAiHardwareSnapshot) -> LocalAiReadinessReport {
    let ram_points = score_ram_bytes(hw.total_ram_bytes);
    // The Apple Silicon heuristic would count system RAM twice on a PC with integrated graphics.
    let effective_vram = if hw.unified_memory && hw.gpu_vendor == APPLE_SILICON {
        hw.vram_bytes
            .or_else(|| Some(hw.total_ram_bytes.saturating_mul(70) / 100))
    } else {
        hw.vram_bytes
    };
    let gpu_points = score_vram_bytes(effective_vram);
    let cpu_points = score_cpu(hw.logical_threads, &hw.simd_support);

    let mut advisories: Vec<String> = Vec::new();
    let free_ram_penalty = if hw.available_ram_bytes > 0 && hw.available_ram_bytes < 3 * GIB {
        advisories.push(
            "Less than 3 GB of free RAM is currently available. Close heavy apps or browser tabs before starting llama-server to avoid stalling or swapping."
                .to_string(),
        );
        8
    } else {
        0
    };

    let raw_score = ram_points
        .saturating_add(gpu_points)
        .saturating_add(cpu_points)
        .saturating_sub(free_ram_penalty);
    let score = raw_score.min(100);

    let (tier, tier_label, summary, recommended_models, expected_speed) = match score {
        0..=24 => (
            "not_recommended",
            "Not Recommended",
            "This machine is below comfortable minimums for local LLM inference. Larger models will likely feel very sluggish or stall the system.",
            "Tiny 0.5B to 1.5B Q4_K_M models only (or skip local inference).",
            "Very slow (often under 2 to 4 tokens/sec on CPU).",
        ),
        25..=44 => (
            "limited",
            "Limited",
            "Usable for small quantized models, but 7B+ models will feel slow without dedicated GPU acceleration.",
            "1.5B to 3B Q4_K_M models (keep context at -c 2048).",
            "Slow to modest (roughly 3 to 10 tokens/sec on CPU for 3B).",
        ),
        45..=64 => (
            "moderate",
            "Capable (Mid-Range)",
            "Can run compact writing assistants reasonably well with moderate context sizes and Q4 quantization.",
            "3B to 7B/8B Q4_K_M models (context -c 2048 to 4096).",
            "Responsive on GPU (15 to 30+ tokens/sec) or modest on CPU (4 to 8 tokens/sec).",
        ),
        65..=84 => (
            "strong",
            "Strong",
            "Well suited for local drafting and revision helpers with smooth 7B to 14B quantized inference.",
            "7B to 14B Q4_K_M or Q5_K_M models (context -c 4096 to 8192).",
            "Fast with GPU offload (roughly 25 to 60+ tokens/sec for 8B).",
        ),
        _ => (
            "enthusiast",
            "Workstation / High-End",
            "Plenty of memory and compute headroom for larger quantized models and longer chapter context windows.",
            "14B to 32B+ Q4_K_M or Q6_K models (context -c 8192+).",
            "Very fast (40+ tokens/sec on 8B to 14B; smooth on 24B+).",
        ),
    };

    if hw.unified_memory && gpu_points == 0 {
        advisories.push(
            "The GPU shares system RAM, which the score already counts. Compare CPU and Vulkan speeds with llama-bench before choosing GPU offload."
                .to_string(),
        );
    } else if gpu_points == 0 && hw.gpu_name.is_some() {
        advisories.push(
            "Ensemble detected a GPU but could not measure its VRAM. Run llama-server --list-devices to check which devices llama.cpp can use."
                .to_string(),
        );
    } else if gpu_points == 0 {
        advisories.push(
            "No discrete GPU or VRAM was detected, so inference will likely run on CPU only. CPU-only runs feel noticeably sluggish above 3B parameters."
                .to_string(),
        );
    } else if hw.unified_memory {
        advisories.push(
            "Unified memory detected. Keep model size below roughly 60% of total RAM so the OS and Ensemble remain responsive."
                .to_string(),
        );
    } else {
        advisories.push(
            "When launching llama-server with a compatible GPU build (CUDA, Vulkan, or ROCm), pass -ngl 99 to offload model layers to VRAM."
                .to_string(),
        );
    }

    if hw.total_ram_bytes < 12 * GIB {
        advisories.push(
            "With under 12 GB total RAM, keep llama-server context small (for example -c 2048) to avoid heavy disk swapping."
                .to_string(),
        );
    }

    if hw.vram_estimated && !hw.unified_memory {
        advisories.push(
            "Windows WMI reports AdapterRAM up to a 4 GB 32-bit cap for some GPUs. Actual dedicated VRAM may be higher; check Task Manager or canirun.ai."
                .to_string(),
        );
    }

    LocalAiReadinessReport {
        score,
        tier: tier.to_string(),
        tier_label: tier_label.to_string(),
        summary: summary.to_string(),
        recommended_models: recommended_models.to_string(),
        expected_speed: expected_speed.to_string(),
        advisories,
        hardware: hw,
        breakdown: LocalAiScoreBreakdown {
            ram_points,
            gpu_points,
            cpu_points,
            free_ram_penalty,
        },
    }
}

fn detect_simd_support() -> String {
    #[cfg(any(target_arch = "x86", target_arch = "x86_64"))]
    {
        if std::is_x86_feature_detected!("avx512f") {
            return "AVX-512".to_string();
        }
        if std::is_x86_feature_detected!("avx2") {
            return "AVX2".to_string();
        }
        if std::is_x86_feature_detected!("sse4.2") {
            return "SSE4.2".to_string();
        }
        "Baseline".to_string()
    }
    #[cfg(target_arch = "aarch64")]
    {
        "NEON".to_string()
    }
    #[cfg(not(any(target_arch = "x86", target_arch = "x86_64", target_arch = "aarch64")))]
    {
        "Baseline".to_string()
    }
}

fn parse_nvidia_smi_csv(output: &str) -> Option<(String, u64)> {
    let mut best: Option<(String, u64)> = None;
    for line in output.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let mut parts = trimmed.rsplitn(2, ',');
        let mem_raw = parts.next()?.trim();
        let name_raw = parts.next()?.trim();
        if name_raw.is_empty() {
            continue;
        }
        let mem_mib = mem_raw.parse::<u64>().ok()?;
        let mem_bytes = mem_mib.saturating_mul(MIB);
        if best.as_ref().is_none_or(|(_, prev)| mem_bytes > *prev) {
            best = Some((name_raw.to_string(), mem_bytes));
        }
    }
    best
}

fn probe_nvidia_smi() -> Option<(String, String, u64, bool)> {
    let mut cmd = std::process::Command::new("nvidia-smi");
    cmd.args([
        "--query-gpu=name,memory.total",
        "--format=csv,noheader,nounits",
    ]);
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    let output = cmd.output().ok()?;
    if !output.status.success() {
        return None;
    }
    let stdout = String::from_utf8_lossy(&output.stdout);
    let (name, vram_bytes) = parse_nvidia_smi_csv(&stdout)?;
    Some((name, "NVIDIA".to_string(), vram_bytes, false))
}

fn detect_gpu() -> (Option<String>, String, Option<u64>, bool, bool) {
    if let Some((name, vendor, vram, estimated)) = probe_nvidia_smi() {
        return (Some(name), vendor, Some(vram), estimated, false);
    }

    #[cfg(target_os = "linux")]
    if let Some(gpu) = linux::probe() {
        return (
            Some(gpu.name),
            gpu.vendor.to_string(),
            gpu.vram_bytes,
            false,
            gpu.shared,
        );
    }

    #[cfg(target_os = "windows")]
    if let Some(gpu) = windows::probe() {
        return (
            Some(gpu.name),
            gpu.vendor.to_string(),
            gpu.vram_bytes,
            gpu.estimated,
            gpu.shared,
        );
    }

    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    {
        return (
            Some("Apple Silicon GPU".to_string()),
            APPLE_SILICON.to_string(),
            None,
            true,
            true,
        );
    }

    #[allow(unreachable_code)]
    (None, "CPU-Only / Unknown".to_string(), None, false, false)
}

pub fn probe_local_ai_readiness() -> LocalAiReadinessReport {
    let mut sys = System::new();
    sys.refresh_memory();
    sys.refresh_cpu_all();

    let os_name = System::name().unwrap_or_else(|| std::env::consts::OS.to_string());
    let cpu_arch = std::env::consts::ARCH.to_string();
    let logical_threads = sys.cpus().len().max(1);
    let physical_cores = sys.physical_core_count().unwrap_or(logical_threads).max(1);
    let cpu_brand = sys
        .cpus()
        .first()
        .map(|c| c.brand().trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| format!("{} ({} logical cores)", cpu_arch, logical_threads));
    let simd_support = detect_simd_support();
    let total_ram_bytes = sys.total_memory();
    let available_ram_bytes = sys.available_memory();

    let (gpu_name, gpu_vendor, vram_bytes, vram_estimated, unified_memory) = detect_gpu();

    evaluate_local_ai_readiness(LocalAiHardwareSnapshot {
        os_name,
        cpu_brand,
        cpu_arch,
        physical_cores,
        logical_threads,
        simd_support,
        total_ram_bytes,
        available_ram_bytes,
        gpu_name,
        gpu_vendor,
        vram_bytes,
        vram_estimated,
        unified_memory,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn snapshot(
        total_ram_gib: u64,
        available_ram_gib: u64,
        logical_threads: usize,
        simd: &str,
        gpu_vendor: &str,
        vram_gib: Option<u64>,
    ) -> LocalAiHardwareSnapshot {
        LocalAiHardwareSnapshot {
            os_name: "Linux".to_string(),
            cpu_brand: "Test CPU".to_string(),
            cpu_arch: "x86_64".to_string(),
            physical_cores: (logical_threads / 2).max(1),
            logical_threads,
            simd_support: simd.to_string(),
            total_ram_bytes: total_ram_gib * GIB,
            available_ram_bytes: available_ram_gib * GIB,
            gpu_name: vram_gib.map(|_| "Test GPU".to_string()),
            gpu_vendor: gpu_vendor.to_string(),
            vram_bytes: vram_gib.map(|v| v * GIB),
            vram_estimated: false,
            unified_memory: false,
        }
    }

    #[test]
    fn low_end_4gb_dual_core_scores_not_recommended() {
        let report =
            evaluate_local_ai_readiness(snapshot(4, 2, 2, "Baseline", "CPU-Only / Unknown", None));
        assert!(report.score <= 24, "got {}", report.score);
        assert_eq!(report.tier, "not_recommended");
        assert_eq!(report.breakdown.free_ram_penalty, 8);
    }

    #[test]
    fn cpu_only_16gb_avx2_laptop_scores_limited_with_advisory() {
        let report =
            evaluate_local_ai_readiness(snapshot(16, 10, 8, "AVX2", "CPU-Only / Unknown", None));
        assert!((25..=44).contains(&report.score), "got {}", report.score);
        assert_eq!(report.tier, "limited");
        assert!(report
            .advisories
            .iter()
            .any(|a| a.to_ascii_lowercase().contains("cpu only")));
    }

    #[test]
    fn integrated_graphics_do_not_double_count_system_ram_or_claim_cpu_only() {
        let mut hw = snapshot(16, 10, 4, "AVX2", "Intel", None);
        hw.gpu_name = Some("Intel HD Graphics 630".to_string());
        hw.unified_memory = true;
        let report = evaluate_local_ai_readiness(hw);
        assert_eq!(report.breakdown.gpu_points, 0);
        assert_eq!(report.tier_label, "Limited");
        assert!(report
            .advisories
            .iter()
            .any(|a| a.contains("shares system RAM")));
        assert!(!report
            .advisories
            .iter()
            .any(|a| a.contains("CPU only") || a.contains("-ngl")));
    }

    #[test]
    fn unknown_vram_is_distinct_from_missing_gpu() {
        let mut hw = snapshot(16, 10, 4, "AVX2", "Intel", None);
        hw.gpu_name = Some("Intel Arc".to_string());
        let report = evaluate_local_ai_readiness(hw);
        assert!(report
            .advisories
            .iter()
            .any(|a| a.contains("could not measure")));
    }

    #[test]
    fn apple_silicon_keeps_unified_memory_estimate_without_windows_advice() {
        let mut hw = snapshot(16, 10, 8, "NEON", APPLE_SILICON, None);
        hw.unified_memory = true;
        hw.vram_estimated = true;
        let report = evaluate_local_ai_readiness(hw);
        assert_eq!(report.breakdown.gpu_points, 29);
        assert!(!report.advisories.iter().any(|a| a.contains("Windows")));
    }

    #[test]
    fn mid_range_16gb_with_8gb_gpu_scores_strong_with_ngl_tip() {
        let report = evaluate_local_ai_readiness(snapshot(16, 11, 12, "AVX2", "NVIDIA", Some(8)));
        assert!((65..=84).contains(&report.score), "got {}", report.score);
        assert_eq!(report.tier, "strong");
        assert!(report.advisories.iter().any(|a| a.contains("-ngl 99")));
    }

    #[test]
    fn workstation_64gb_with_24gb_gpu_scores_enthusiast() {
        let report =
            evaluate_local_ai_readiness(snapshot(64, 48, 24, "AVX-512", "NVIDIA", Some(24)));
        assert!(report.score >= 85, "got {}", report.score);
        assert_eq!(report.tier, "enthusiast");
    }

    #[test]
    fn low_free_ram_applies_penalty_and_warning() {
        let healthy = evaluate_local_ai_readiness(snapshot(16, 10, 8, "AVX2", "NVIDIA", Some(8)));
        let constrained = evaluate_local_ai_readiness(LocalAiHardwareSnapshot {
            available_ram_bytes: (3 * GIB) / 2,
            ..snapshot(16, 10, 8, "AVX2", "NVIDIA", Some(8))
        });
        assert_eq!(constrained.breakdown.free_ram_penalty, 8);
        assert_eq!(constrained.score + 8, healthy.score);
        assert!(constrained
            .advisories
            .iter()
            .any(|a| a.contains("Less than 3 GB")));
    }

    #[test]
    fn parse_nvidia_smi_csv_picks_largest_vram_and_ignores_garbage() {
        assert_eq!(
            parse_nvidia_smi_csv("NVIDIA GeForce RTX 3060, 12288\n"),
            Some(("NVIDIA GeForce RTX 3060".to_string(), 12288 * MIB))
        );
        assert_eq!(
            parse_nvidia_smi_csv("NVIDIA GeForce GTX 1650, 4096\nNVIDIA GeForce RTX 4090, 24564\n"),
            Some(("NVIDIA GeForce RTX 4090".to_string(), 24564 * MIB))
        );
        assert_eq!(parse_nvidia_smi_csv("not-a-csv-line\n\n"), None);
    }
}
