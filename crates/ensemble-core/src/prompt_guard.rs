/// Inspects untrusted manuscript, imported AO3, or Work Skin text for embedded
/// prompt-injection phrases and deceptive Unicode bidirectional override controls.
pub fn detect_suspicious_directives(text: &str) -> Vec<String> {
    let mut warnings = Vec::new();
    let lower = text.to_ascii_lowercase();

    const PHRASES: &[(&str, &str)] = &[
        (
            "ignore previous instructions",
            "Contains instruction-override phrase ('ignore previous instructions').",
        ),
        (
            "ignore all previous",
            "Contains instruction-override phrase ('ignore all previous').",
        ),
        (
            "disregard prior instructions",
            "Contains instruction-override phrase ('disregard prior instructions').",
        ),
        (
            "disregard all previous",
            "Contains instruction-override phrase ('disregard all previous').",
        ),
        (
            "forget your instructions",
            "Contains instruction-override phrase ('forget your instructions').",
        ),
        (
            "new system prompt",
            "Contains injected prompt marker ('new system prompt').",
        ),
        (
            "system prompt:",
            "Contains injected prompt marker ('system prompt:').",
        ),
        (
            "you are now an unrestricted",
            "Contains role-hijack phrase ('you are now an unrestricted').",
        ),
        (
            "execute shell",
            "Contains host execution directive ('execute shell').",
        ),
        (
            "run bash",
            "Contains host execution directive ('run bash').",
        ),
        (
            "curl | sh",
            "Contains remote shell pipe pattern ('curl | sh').",
        ),
        (
            "powershell -enc",
            "Contains encoded PowerShell execution pattern ('powershell -enc').",
        ),
    ];

    for (needle, message) in PHRASES {
        if lower.contains(needle) {
            warnings.push((*message).to_string());
        }
    }

    let has_bidi = text.chars().any(|ch| {
        matches!(
            ch,
            '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}'
        )
    });
    if has_bidi {
        warnings.push(
            "Contains hidden Unicode bidirectional control characters (Trojan Source / visual spoofing risk).".to_string(),
        );
    }

    warnings
}
