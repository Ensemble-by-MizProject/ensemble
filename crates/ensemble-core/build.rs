fn sanitize_version(raw: &str) -> String {
    let trimmed = raw.trim();
    let without_v = if let Some(rest) = trimmed.strip_prefix('v').or_else(|| trimmed.strip_prefix('V')) {
        if rest.starts_with(|c: char| c.is_ascii_digit()) {
            rest
        } else {
            trimmed
        }
    } else {
        trimmed
    };

    without_v
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '+' | '_'))
        .take(64)
        .collect()
}

fn main() {
    println!("cargo:rerun-if-env-changed=ENSEMBLE_APP_VERSION");

    let resolved = std::env::var("ENSEMBLE_APP_VERSION")
        .ok()
        .map(|raw| sanitize_version(&raw))
        .filter(|ver| !ver.is_empty())
        .unwrap_or_else(|| {
            std::env::var("CARGO_PKG_VERSION").unwrap_or_else(|_| "0.0.0".to_string())
        });

    println!("cargo:rustc-env=ENSEMBLE_BUILD_VERSION={resolved}");
}
