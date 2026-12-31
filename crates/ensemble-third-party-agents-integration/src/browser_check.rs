use crate::types::ChromiumBrowserStatus;
use std::fs;
use std::path::{Path, PathBuf};

const CHROMIUM_CANDIDATES: &[&str] = &[
    "chromium",
    "chromium-browser",
    "google-chrome",
    "google-chrome-stable",
    "brave",
    "brave-browser",
    "microsoft-edge",
    "vivaldi",
    "chrome-headless-shell",
    "chromium-headless-shell",
];

const GUIDANCE_MISSING: &str = "Full Power browser access needs a Chromium-based browser configured. Install Chromium or Chrome, or enter its executable path in Ensemble Settings > AI & MCP Server (or configure browser settings with 'agy /config' / chrome-devtools MCP).";
const GUIDANCE_READY: &str = "A Chromium-based browser is available for Full Power mode web research.";

fn is_valid_binary(path: &Path) -> bool {
    path.is_file()
}

fn find_in_path(name: &str) -> Option<PathBuf> {
    let path_var = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&path_var) {
        let candidate = dir.join(name);
        if is_valid_binary(&candidate) {
            return Some(candidate);
        }
        #[cfg(target_os = "windows")]
        {
            let exe = dir.join(format!("{}.exe", name));
            if is_valid_binary(&exe) {
                return Some(exe);
            }
        }
    }
    None
}

fn find_standard_install_paths() -> Option<PathBuf> {
    #[cfg(target_os = "linux")]
    let paths = [
        "/usr/bin/chromium",
        "/usr/bin/chromium-browser",
        "/usr/bin/google-chrome",
        "/usr/bin/google-chrome-stable",
        "/usr/bin/brave",
        "/usr/bin/microsoft-edge",
        "/snap/bin/chromium",
    ];
    #[cfg(target_os = "macos")]
    let paths = [
        "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
        "/Applications/Chromium.app/Contents/MacOS/Chromium",
        "/Applications/Brave Browser.app/Contents/MacOS/Brave Browser",
        "/Applications/Microsoft Edge.app/Contents/MacOS/Microsoft Edge",
    ];
    #[cfg(target_os = "windows")]
    let paths = [
        r"C:\Program Files\Google\Chrome\Application\chrome.exe",
        r"C:\Program Files (x86)\Google\Chrome\Application\chrome.exe",
        r"C:\Program Files\BraveSoftware\Brave-Browser\Application\brave.exe",
        r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe",
    ];

    for raw in paths {
        let p = Path::new(raw);
        if is_valid_binary(p) {
            return Some(p.to_path_buf());
        }
    }
    None
}

fn check_agy_browser_config(home: &Path) -> Option<String> {
    let settings_path = home.join(".gemini/antigravity-cli/settings.json");
    if let Ok(raw) = fs::read_to_string(&settings_path) {
        if let Ok(val) = serde_json::from_str::<serde_json::Value>(&raw) {
            for key in ["browserPath", "chromePath", "chromiumPath", "browserSubagentPolicy"] {
                if val.get(key).is_some() {
                    return Some(format!("agy settings ({})", key));
                }
            }
        }
    }
    let mcp_path = home.join(".gemini/config/mcp_config.json");
    if let Ok(raw) = fs::read_to_string(&mcp_path) {
        let lower = raw.to_ascii_lowercase();
        if lower.contains("chrome-devtools") || lower.contains("playwright") {
            return Some("MCP browser server".to_string());
        }
    }
    None
}

/// Detects whether a Chromium-based browser is configured or installed for Full Power mode.
pub fn detect_chromium_browser(
    override_path: Option<&str>,
    home_dir: Option<&Path>,
) -> ChromiumBrowserStatus {
    if let Some(raw) = override_path.map(str::trim).filter(|s| !s.is_empty()) {
        let p = Path::new(raw);
        if is_valid_binary(p) {
            return ChromiumBrowserStatus {
                configured: true,
                detected_binary: Some(p.to_string_lossy().to_string()),
                configured_source: Some("Ensemble Settings override".to_string()),
                setup_guidance: GUIDANCE_READY.to_string(),
            };
        }
    }

    if let Some(home) = home_dir {
        if let Some(source) = check_agy_browser_config(home) {
            return ChromiumBrowserStatus {
                configured: true,
                detected_binary: None,
                configured_source: Some(source),
                setup_guidance: GUIDANCE_READY.to_string(),
            };
        }
    }

    for env_key in ["CHROME_PATH", "CHROMIUM_PATH"] {
        if let Ok(val) = std::env::var(env_key) {
            let trimmed = val.trim();
            if !trimmed.is_empty() && is_valid_binary(Path::new(trimmed)) {
                return ChromiumBrowserStatus {
                    configured: true,
                    detected_binary: Some(trimmed.to_string()),
                    configured_source: Some(format!("env:{}", env_key)),
                    setup_guidance: GUIDANCE_READY.to_string(),
                };
            }
        }
    }

    for bin in CHROMIUM_CANDIDATES {
        if let Some(found) = find_in_path(bin) {
            return ChromiumBrowserStatus {
                configured: true,
                detected_binary: Some(found.to_string_lossy().to_string()),
                configured_source: Some("PATH".to_string()),
                setup_guidance: GUIDANCE_READY.to_string(),
            };
        }
    }

    if let Some(found) = find_standard_install_paths() {
        return ChromiumBrowserStatus {
            configured: true,
            detected_binary: Some(found.to_string_lossy().to_string()),
            configured_source: Some("system install".to_string()),
            setup_guidance: GUIDANCE_READY.to_string(),
        };
    }

    ChromiumBrowserStatus {
        configured: false,
        detected_binary: None,
        configured_source: None,
        setup_guidance: GUIDANCE_MISSING.to_string(),
    }
}
