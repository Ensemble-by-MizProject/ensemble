#![forbid(unsafe_code)]

use std::env;
use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

const DEFAULT_SCAN_PATHS: [&str; 2] = [
    "resources/agent-kit/skills",
    "resources/agent-kit/agy-plugin/rules",
];

fn sanitize_annotation_text(text: &str) -> String {
    text.replace(['\r', '\n'], " ")
}

fn collect_files_recursive(path: &Path, out: &mut Vec<PathBuf>) -> Result<(), String> {
    let meta = fs::metadata(path)
        .map_err(|err| format!("Failed to access '{}': {}", path.display(), err))?;
    if meta.is_file() {
        out.push(path.to_path_buf());
        return Ok(());
    }
    if !meta.is_dir() {
        return Err(format!(
            "Path '{}' is neither a regular file nor a directory.",
            path.display()
        ));
    }

    let entries = fs::read_dir(path)
        .map_err(|err| format!("Failed to read directory '{}': {}", path.display(), err))?;
    let mut child_paths = Vec::new();
    for entry_res in entries {
        let entry = entry_res
            .map_err(|err| format!("Failed iterating directory '{}': {}", path.display(), err))?;
        child_paths.push(entry.path());
    }
    child_paths.sort();

    for child in child_paths {
        collect_files_recursive(&child, out)?;
    }
    Ok(())
}

fn collect_scan_targets(args: Vec<OsString>) -> Result<Vec<PathBuf>, String> {
    let roots: Vec<PathBuf> = if args.is_empty() {
        DEFAULT_SCAN_PATHS.iter().map(PathBuf::from).collect()
    } else {
        args.into_iter().map(PathBuf::from).collect()
    };

    let mut files = Vec::new();
    for root in roots {
        collect_files_recursive(&root, &mut files)?;
    }
    files.sort();
    if files.is_empty() {
        return Err("No skill files were found under the specified target path(s).".to_string());
    }
    Ok(files)
}

fn main() -> ExitCode {
    let github_actions = env::var_os("GITHUB_ACTIONS").is_some();
    let args: Vec<OsString> = env::args_os().skip(1).collect();

    let files = match collect_scan_targets(args) {
        Ok(files) => files,
        Err(err) => {
            eprintln!("ERROR: {}", err);
            if github_actions {
                println!("::error::{}", sanitize_annotation_text(&err));
            }
            return ExitCode::FAILURE;
        }
    };

    let mut passed = 0usize;
    let mut failed = 0usize;

    for path in &files {
        let path_display = path.display().to_string();
        let report = match ensemble_mcp::inspect_skill_file(path) {
            Ok(report) => report,
            Err(err) => {
                failed += 1;
                eprintln!("FAIL {} -> {}", path_display, err);
                if github_actions {
                    println!(
                        "::error file={}::INSPECT_ERROR: {}",
                        sanitize_annotation_text(&path_display),
                        sanitize_annotation_text(&err)
                    );
                }
                continue;
            }
        };

        let prompt_warnings = match fs::read_to_string(path) {
            Ok(content) => ensemble_core::prompt_guard::detect_suspicious_directives(&content),
            Err(_) => Vec::new(),
        };

        if report.allowed && report.findings.is_empty() && prompt_warnings.is_empty() {
            passed += 1;
            let short_sha: String = report.sha256_hex.chars().take(12).collect();
            println!("PASS {} (sha256: {})", path_display, short_sha);
        } else {
            failed += 1;
            eprintln!("FAIL {}", path_display);
            for finding in &report.findings {
                match finding.line {
                    Some(line) => {
                        eprintln!("  [{}] line {}: {}", finding.code, line, finding.message);
                        if github_actions {
                            println!(
                                "::error file={},line={}::{}: {}",
                                sanitize_annotation_text(&path_display),
                                line,
                                sanitize_annotation_text(&finding.code),
                                sanitize_annotation_text(&finding.message)
                            );
                        }
                    }
                    None => {
                        eprintln!("  [{}] {}", finding.code, finding.message);
                        if github_actions {
                            println!(
                                "::error file={}::{}: {}",
                                sanitize_annotation_text(&path_display),
                                sanitize_annotation_text(&finding.code),
                                sanitize_annotation_text(&finding.message)
                            );
                        }
                    }
                }
            }
            for warning in &prompt_warnings {
                eprintln!("  [PROMPT_GUARD] {}", warning);
                if github_actions {
                    println!(
                        "::error file={}::PROMPT_GUARD: {}",
                        sanitize_annotation_text(&path_display),
                        sanitize_annotation_text(warning)
                    );
                }
            }
            if report.findings.is_empty() && prompt_warnings.is_empty() {
                eprintln!("  [BLOCKED] {}", report.summary);
                if github_actions {
                    println!(
                        "::error file={}::BLOCKED: {}",
                        sanitize_annotation_text(&path_display),
                        sanitize_annotation_text(&report.summary)
                    );
                }
            }
        }
    }

    println!(
        "Scanned {} skill file(s): {} passed, {} failed",
        files.len(),
        passed,
        failed
    );

    if failed == 0 {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}
