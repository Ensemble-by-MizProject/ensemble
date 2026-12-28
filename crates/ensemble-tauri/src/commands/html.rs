use crate::error::{AppError, AppResult};
use crate::state::AppState;
use ensemble_html::{
    escape_html_preserving_entities, Ao3HtmlExporter, Ao3HtmlSanitizer, CodeDiagnosticIssue,
    CssLinter, HtmlFormatter, HtmlLinter,
};
use serde::{Deserialize, Serialize};
use tauri::State;
use url::Url;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DiagnosticItemDto {
    pub start_pos: usize,
    pub length: usize,
    pub line: usize,
    pub col: usize,
    pub severity: String,
    pub message: String,
    pub fix_hint: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HtmlLintResponseDto {
    pub issues: Vec<DiagnosticItemDto>,
    pub error_count: usize,
    pub warning_count: usize,
    pub summary_text: String,
    pub detail_lines: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CssLintResponseDto {
    pub issues: Vec<DiagnosticItemDto>,
    pub class_names: Vec<String>,
    pub duplicates: Vec<String>,
    pub orphaned_warnings: Vec<String>,
    pub summary_text: String,
}

fn byte_offset_to_line_col(text: &str, byte_offset: usize) -> (usize, usize) {
    let mut offset = byte_offset.min(text.len());
    while offset > 0 && !text.is_char_boundary(offset) {
        offset -= 1;
    }

    let prefix = &text[..offset];
    let line = prefix.bytes().filter(|&b| b == b'\n').count() + 1;
    let line_start = prefix.rfind('\n').map(|idx| idx + 1).unwrap_or(0);
    let col = prefix[line_start..].chars().count() + 1;
    (line, col)
}

fn html_fix_hint(message: &str) -> String {
    if message.contains("Inline style=") {
        "Replace inline style= with a Work Skin CSS class and define the rule in the Work Skin CSS tab."
            .to_string()
    } else if message.contains("AO3 security whitelist") {
        "Remove this disallowed HTML tag or replace it with an AO3-supported tag such as <p>, <em>, <strong>, <div>, or <span>."
            .to_string()
    } else if message.contains("HTML Syntax Error") {
        "Check for unclosed, mismatched, or improperly nested HTML tags near this line."
            .to_string()
    } else {
        "Review this markup for AO3 HTML compatibility.".to_string()
    }
}

fn css_fix_hint(message: &str) -> String {
    if message.contains("Duplicate selector") {
        "Merge or remove duplicate selector rules so each selector has a single clear definition."
            .to_string()
    } else if message.contains("Unclosed CSS comment") {
        "Add a closing '*/' to terminate the CSS comment block.".to_string()
    } else if message.contains("Unexpected closing brace") {
        "Remove the extra '}' or add the missing opening '{' rule block.".to_string()
    } else if message.contains("Unclosed block") {
        "Add a closing '}' to finish this CSS rule block.".to_string()
    } else {
        "Review this Work Skin CSS syntax near this line.".to_string()
    }
}

fn map_diagnostic(
    source: &str,
    issue: &CodeDiagnosticIssue,
    hint_fn: fn(&str) -> String,
) -> DiagnosticItemDto {
    let (line, col) = byte_offset_to_line_col(source, issue.start_pos);
    DiagnosticItemDto {
        start_pos: issue.start_pos,
        length: issue.length,
        line,
        col,
        severity: if issue.is_error {
            "error".to_string()
        } else {
            "warning".to_string()
        },
        message: issue.message.clone(),
        fix_hint: hint_fn(&issue.message),
    }
}

fn escape_html_attribute(value: &str) -> String {
    escape_html_preserving_entities(value)
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

#[tauri::command]
pub fn lint_html(html: String) -> AppResult<HtmlLintResponseDto> {
    let report = HtmlLinter::lint_html(&html, 0);
    let issues: Vec<DiagnosticItemDto> = report
        .issues
        .iter()
        .map(|issue| map_diagnostic(&html, issue, html_fix_hint))
        .collect();

    let error_count = report.error_count;
    let warning_count = report.warning_count;

    let summary_text = if error_count == 0 && warning_count == 0 {
        "0 Problems".to_string()
    } else if error_count > 0 && warning_count > 0 {
        format!(
            "{} {}, {} {}",
            error_count,
            if error_count == 1 { "Error" } else { "Errors" },
            warning_count,
            if warning_count == 1 {
                "Warning"
            } else {
                "Warnings"
            }
        )
    } else if error_count > 0 {
        format!(
            "{} {}",
            error_count,
            if error_count == 1 { "Error" } else { "Errors" }
        )
    } else {
        format!(
            "{} {}",
            warning_count,
            if warning_count == 1 {
                "Warning"
            } else {
                "Warnings"
            }
        )
    };

    let detail_lines = issues
        .iter()
        .map(|i| format!("Line {}, Col {}: {}", i.line, i.col, i.message))
        .collect();

    Ok(HtmlLintResponseDto {
        issues,
        error_count,
        warning_count,
        summary_text,
        detail_lines,
    })
}

#[tauri::command]
pub fn lint_css(css: String, state: State<'_, AppState>) -> AppResult<CssLintResponseDto> {
    let report = {
        let ws_arc = state.handler.workspace();
        let ws = ws_arc.lock();
        CssLinter::lint_css(&css, ws.project.as_ref())
    };

    let issues: Vec<DiagnosticItemDto> = report
        .issues
        .iter()
        .map(|issue| map_diagnostic(&css, issue, css_fix_hint))
        .collect();

    let orphaned_warnings: Vec<String> = report
        .orphaned_warnings
        .iter()
        .map(|w| w.trim_start_matches("• ").trim().to_string())
        .collect();

    let total_issues = issues.len() + orphaned_warnings.len();
    let summary_text = if total_issues == 0 {
        format!(
            "{} Work Skin {} detected",
            report.class_names.len(),
            if report.class_names.len() == 1 {
                "class"
            } else {
                "classes"
            }
        )
    } else {
        format!(
            "{} CSS {} detected",
            total_issues,
            if total_issues == 1 { "issue" } else { "issues" }
        )
    };

    Ok(CssLintResponseDto {
        issues,
        class_names: report.class_names,
        duplicates: report.duplicates,
        orphaned_warnings,
        summary_text,
    })
}

#[tauri::command]
pub fn sanitize_ao3_html(html: String) -> AppResult<String> {
    Ok(Ao3HtmlSanitizer::sanitize(&html))
}

#[tauri::command]
pub fn format_html(html: String) -> AppResult<String> {
    Ok(HtmlFormatter::format_html_source(&html))
}

#[tauri::command]
pub fn export_ao3_html(html: String) -> AppResult<String> {
    Ok(Ao3HtmlExporter::export_sanitized(&html))
}

#[tauri::command]
pub fn generate_image_embed_html(
    url: String,
    alt: String,
    width: Option<u32>,
    height: Option<u32>,
) -> AppResult<String> {
    let trimmed_url = url.trim();
    if trimmed_url.is_empty() {
        return Err(AppError::Validation(
            "Image URL cannot be empty".to_string(),
        ));
    }

    let parsed = Url::parse(trimmed_url)
        .map_err(|e| AppError::Validation(format!("Invalid image URL: {}", e)))?;

    if !matches!(parsed.scheme(), "http" | "https") {
        return Err(AppError::Validation(
            "Image URL must use the http:// or https:// scheme".to_string(),
        ));
    }

    if parsed.host_str().is_none() {
        return Err(AppError::Validation(
            "Image URL must include a valid hostname".to_string(),
        ));
    }

    let escaped_src = escape_html_attribute(parsed.as_str());
    let escaped_alt = escape_html_attribute(alt.trim());

    let mut attrs = vec![
        format!("src=\"{}\"", escaped_src),
        format!("alt=\"{}\"", escaped_alt),
    ];

    if let Some(w) = width {
        if w == 0 {
            return Err(AppError::Validation(
                "Image width must be greater than 0".to_string(),
            ));
        }
        attrs.push(format!("width=\"{}\"", w));
    }

    if let Some(h) = height {
        if h == 0 {
            return Err(AppError::Validation(
                "Image height must be greater than 0".to_string(),
            ));
        }
        attrs.push(format!("height=\"{}\"", h));
    }

    Ok(format!("<img {} />", attrs.join(" ")))
}
