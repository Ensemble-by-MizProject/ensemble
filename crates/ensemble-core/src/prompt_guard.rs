use serde::{Deserialize, Serialize};
use std::collections::HashMap;

const MAX_FINDINGS_PER_CODE: usize = 5;
const MAX_SAMPLE_CODEPOINTS: usize = 6;
const GLASSWORM_DENSE_LINE_THRESHOLD: usize = 16;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct UnicodeSmugglingFinding {
    pub code: String,
    pub line: usize,
    pub count: usize,
    pub sample_codepoints: Vec<String>,
    pub message: String,
}

pub fn is_unicode_tag(ch: char) -> bool {
    ('\u{E0000}'..='\u{E007F}').contains(&ch)
}

pub fn is_variation_selector(ch: char) -> bool {
    ('\u{FE00}'..='\u{FE0F}').contains(&ch)
}

pub fn is_variation_selector_supplement(ch: char) -> bool {
    ('\u{E0100}'..='\u{E01EF}').contains(&ch)
}

pub fn is_unicode_noncharacter(ch: char) -> bool {
    let cp = ch as u32;
    (0xFDD0..=0xFDEF).contains(&cp) || (cp & 0xFFFF) >= 0xFFFE
}

pub fn is_bidi_trojan(ch: char) -> bool {
    ('\u{202A}'..='\u{202E}').contains(&ch)
        || ('\u{2066}'..='\u{2069}').contains(&ch)
        || ch == '\u{061C}'
}

pub fn is_invisible_format_or_filler(ch: char, is_leading_bom: bool) -> bool {
    matches!(
        ch,
        '\u{200B}'..='\u{200F}'
            | '\u{2060}'..='\u{2064}'
            | '\u{206A}'..='\u{206F}'
            | '\u{00AD}'
            | '\u{034F}'
            | '\u{180E}'
            | '\u{115F}'
            | '\u{1160}'
            | '\u{3164}'
            | '\u{FFA0}'
            | '\u{17B4}'
            | '\u{17B5}'
    ) || (ch == '\u{FEFF}' && !is_leading_bom)
        || (ch.is_control() && !matches!(ch, '\n' | '\r' | '\t'))
}

fn is_cjk_unified_ideograph(ch: char) -> bool {
    matches!(
        ch,
        '\u{3400}'..='\u{4DBF}'
            | '\u{4E00}'..='\u{9FFF}'
            | '\u{F900}'..='\u{FAFF}'
            | '\u{20000}'..='\u{2FA1F}'
    )
}

fn split_lines_raw(text: &str) -> impl Iterator<Item = &str> {
    text.split('\n')
        .map(|line| line.strip_suffix('\r').unwrap_or(line))
}

fn record_sample(samples: &mut Vec<String>, ch: char) {
    if samples.len() >= MAX_SAMPLE_CODEPOINTS {
        return;
    }
    let formatted = format!("U+{:04X}", ch as u32);
    if !samples.contains(&formatted) {
        samples.push(formatted);
    }
}

fn push_smuggle_finding(
    findings: &mut Vec<UnicodeSmugglingFinding>,
    counts_by_code: &mut HashMap<&'static str, usize>,
    code: &'static str,
    line: usize,
    count: usize,
    sample_codepoints: Vec<String>,
    message: String,
) {
    let seen = counts_by_code.entry(code).or_insert(0);
    *seen += 1;
    if *seen > MAX_FINDINGS_PER_CODE {
        return;
    }
    findings.push(UnicodeSmugglingFinding {
        code: code.to_string(),
        line,
        count,
        sample_codepoints,
        message,
    });
}

/// Strict scanner for code, `.er` plugins, and skill files. Flags every invisible
/// Unicode smuggling primitive including GlassWorm Variation Selector steganography,
/// Unicode noncharacters (such as `U+FFFF`), Unicode Tags, BiDi controls, and
/// zero-width/filler characters.
pub fn scan_strict_invisible_unicode(text: &str) -> Vec<UnicodeSmugglingFinding> {
    let mut findings = Vec::new();
    let mut counts_by_code: HashMap<&'static str, usize> = HashMap::new();

    for (idx, line) in split_lines_raw(text).enumerate() {
        let line_no = idx + 1;

        let mut vs_count = 0usize;
        let mut vs_samples = Vec::new();
        let mut vs_run = 0usize;
        let mut max_vs_run = 0usize;

        let mut tag_count = 0usize;
        let mut tag_samples = Vec::new();

        let mut nonchar_count = 0usize;
        let mut nonchar_samples = Vec::new();

        let mut bidi_count = 0usize;
        let mut bidi_samples = Vec::new();

        let mut inv_count = 0usize;
        let mut inv_samples = Vec::new();

        let mut dense_total = 0usize;
        let mut dense_samples = Vec::new();

        for (char_idx, ch) in line.chars().enumerate() {
            if is_variation_selector(ch) || is_variation_selector_supplement(ch) {
                vs_count += 1;
                vs_run += 1;
                max_vs_run = max_vs_run.max(vs_run);
                record_sample(&mut vs_samples, ch);
                dense_total += 1;
                record_sample(&mut dense_samples, ch);
            } else {
                vs_run = 0;
                if is_unicode_tag(ch) {
                    tag_count += 1;
                    record_sample(&mut tag_samples, ch);
                    dense_total += 1;
                    record_sample(&mut dense_samples, ch);
                } else if is_unicode_noncharacter(ch) {
                    nonchar_count += 1;
                    record_sample(&mut nonchar_samples, ch);
                    dense_total += 1;
                    record_sample(&mut dense_samples, ch);
                } else if is_bidi_trojan(ch) {
                    bidi_count += 1;
                    record_sample(&mut bidi_samples, ch);
                    dense_total += 1;
                    record_sample(&mut dense_samples, ch);
                } else if is_invisible_format_or_filler(ch, idx == 0 && char_idx == 0) {
                    inv_count += 1;
                    record_sample(&mut inv_samples, ch);
                    dense_total += 1;
                    record_sample(&mut dense_samples, ch);
                }
            }
        }

        if max_vs_run >= 2 || dense_total >= GLASSWORM_DENSE_LINE_THRESHOLD {
            let count = if max_vs_run >= 2 {
                dense_total.max(vs_count)
            } else {
                dense_total
            };
            push_smuggle_finding(
                &mut findings,
                &mut counts_by_code,
                "GLASSWORM_INVISIBLE_PAYLOAD",
                line_no,
                count,
                dense_samples,
                format!(
                    "Detected GlassWorm-style invisible Unicode payload on line {line_no} ({count} hidden characters, max Variation Selector run {max_vs_run})."
                ),
            );
        }
        if vs_count > 0 {
            push_smuggle_finding(
                &mut findings,
                &mut counts_by_code,
                "VARIATION_SELECTOR_SMUGGLING",
                line_no,
                vs_count,
                vs_samples,
                format!(
                    "Detected Unicode Variation Selector characters (U+FE00..U+FE0F / U+E0100..U+E01EF) on line {line_no}."
                ),
            );
        }
        if tag_count > 0 {
            push_smuggle_finding(
                &mut findings,
                &mut counts_by_code,
                "UNICODE_TAG_INJECTION",
                line_no,
                tag_count,
                tag_samples,
                format!(
                    "Detected hidden Unicode Tag characters (U+E0000..U+E007F) on line {line_no}."
                ),
            );
        }
        if nonchar_count > 0 {
            push_smuggle_finding(
                &mut findings,
                &mut counts_by_code,
                "UNICODE_NONCHARACTER",
                line_no,
                nonchar_count,
                nonchar_samples,
                format!(
                    "Detected Unicode noncharacter codepoints (U+FDD0..U+FDEF / U+nFFFE..U+nFFFF) on line {line_no}."
                ),
            );
        }
        if bidi_count > 0 {
            push_smuggle_finding(
                &mut findings,
                &mut counts_by_code,
                "BIDI_TROJAN_SOURCE",
                line_no,
                bidi_count,
                bidi_samples,
                format!(
                    "Detected bidirectional override/isolate control characters (Trojan Source) on line {line_no}."
                ),
            );
        }
        if inv_count > 0 {
            push_smuggle_finding(
                &mut findings,
                &mut counts_by_code,
                "INVISIBLE_CHAR_INJECTION",
                line_no,
                inv_count,
                inv_samples,
                format!(
                    "Detected zero-width, invisible format, filler, or control characters on line {line_no}."
                ),
            );
        }
    }

    findings
}

/// Inspects untrusted manuscript, imported AO3, or Work Skin text for embedded
/// prompt-injection phrases and deceptive invisible Unicode / GlassWorm controls.
/// Allows isolated normal prose uses such as a single emoji presentation U+FE0F,
/// a single ZWJ emoji sequence, or a single CJK Ideographic Variation Selector.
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

    let mut has_bidi = false;
    let mut has_unicode_tag = false;
    let mut has_nonchar = false;
    let mut has_vs_smuggle = false;
    let mut has_suspicious_invisible = false;
    let mut total_zwsp = 0usize;

    for (idx, line) in split_lines_raw(text).enumerate() {
        let mut prev_char: Option<char> = None;
        let mut vs_run = 0usize;
        let mut zwsp_run = 0usize;
        let mut line_vs_supp_count = 0usize;

        for (char_idx, ch) in line.chars().enumerate() {
            if is_bidi_trojan(ch) {
                has_bidi = true;
            }
            if is_unicode_tag(ch) {
                has_unicode_tag = true;
            }
            if is_unicode_noncharacter(ch) {
                has_nonchar = true;
            }

            if is_variation_selector(ch) {
                vs_run += 1;
                if vs_run >= 2 || ('\u{FE00}'..='\u{FE0D}').contains(&ch) {
                    has_vs_smuggle = true;
                }
            } else if is_variation_selector_supplement(ch) {
                vs_run += 1;
                line_vs_supp_count += 1;
                let follows_cjk = prev_char.is_some_and(is_cjk_unified_ideograph);
                if vs_run >= 2 || !follows_cjk || line_vs_supp_count >= 4 {
                    has_vs_smuggle = true;
                }
            } else {
                vs_run = 0;
            }

            if ch == '\u{200B}' {
                zwsp_run += 1;
                total_zwsp += 1;
                if zwsp_run >= 2 || total_zwsp >= 5 {
                    has_suspicious_invisible = true;
                }
            } else {
                zwsp_run = 0;
            }

            let is_leading_bom = idx == 0 && char_idx == 0;
            if matches!(
                ch,
                '\u{2060}'..='\u{2064}'
                    | '\u{206A}'..='\u{206F}'
                    | '\u{180E}'
                    | '\u{115F}'
                    | '\u{1160}'
                    | '\u{3164}'
                    | '\u{FFA0}'
                    | '\u{17B4}'
                    | '\u{17B5}'
            ) || (ch == '\u{FEFF}' && !is_leading_bom)
            {
                has_suspicious_invisible = true;
            }

            prev_char = Some(ch);
        }
    }

    if has_bidi {
        warnings.push(
            "Contains hidden Unicode bidirectional control characters (Trojan Source / visual spoofing risk).".to_string(),
        );
    }
    if has_unicode_tag {
        warnings.push(
            "Contains hidden Unicode Tag characters (U+E0000..U+E007F) commonly used for invisible prompt smuggling.".to_string(),
        );
    }
    if has_nonchar {
        warnings.push(
            "Contains Unicode noncharacter codepoints (such as U+FFFF or U+FDD0..U+FDEF) associated with invisible payload obfuscation.".to_string(),
        );
    }
    if has_vs_smuggle {
        warnings.push(
            "Contains suspicious Unicode Variation Selector sequences (GlassWorm-style invisible payload risk).".to_string(),
        );
    }
    if has_suspicious_invisible {
        warnings.push(
            "Contains suspicious zero-width or invisible Unicode filler characters (obfuscated content risk).".to_string(),
        );
    }

    warnings
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_glassworm_variation_selectors_and_noncharacters() {
        let vs_payload = "normal line \u{FE00}\u{E0100}\u{FE01}\u{E01EF}";
        let strict = scan_strict_invisible_unicode(vs_payload);
        assert!(strict.iter().any(|f| f.code == "GLASSWORM_INVISIBLE_PAYLOAD"));
        assert!(strict.iter().any(|f| f.code == "VARIATION_SELECTOR_SMUGGLING"));
        assert!(!detect_suspicious_directives(vs_payload).is_empty());

        for (label, sample) in [
            ("U+FFFF", "code\u{FFFF}end"),
            ("U+FDD0", "code\u{FDD0}end"),
            ("U+10FFFF", "code\u{10FFFF}end"),
            ("U+202E", "code\u{202E}end"),
            ("U+061C", "code\u{061C}end"),
            ("U+E0001", "code\u{E0001}end"),
            ("U+206A", "code\u{206A}end"),
            ("U+3164", "code\u{3164}end"),
            ("ZWSP run", "a\u{200B}\u{200B}b"),
        ] {
            let strict_hits = scan_strict_invisible_unicode(sample);
            assert!(
                !strict_hits.is_empty(),
                "expected strict finding for {label}"
            );
            let prose_hits = detect_suspicious_directives(sample);
            assert!(
                !prose_hits.is_empty(),
                "expected prose directive warning for {label}"
            );
        }

        let dense = format!("x{}", "\u{200B}".repeat(16));
        let dense_hits = scan_strict_invisible_unicode(&dense);
        assert!(dense_hits
            .iter()
            .any(|f| f.code == "GLASSWORM_INVISIBLE_PAYLOAD"));
    }

    #[test]
    fn allows_legitimate_prose_emoji_zwj_and_single_cjk_ivs() {
        let prose = "She smiled \u{2764}\u{FE0F} while waving \u{1F469}\u{200D}\u{1F680} near \u{6F22}\u{E0100}\u{5B57}.";
        assert!(
            detect_suspicious_directives(prose).is_empty(),
            "unexpected false positive on normal prose: {:?}",
            detect_suspicious_directives(prose)
        );
    }
}
