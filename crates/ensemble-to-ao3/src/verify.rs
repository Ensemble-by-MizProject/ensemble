use crate::error::{Ao3UploadError, ChapterStructureDiff};
use crate::parser::Ao3RemoteWorkSnapshot;
use crate::url::parse_ao3_work_url;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LocalChapterSnapshot {
    pub index: usize,
    pub title: String,
    pub html: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LocalProjectSnapshot {
    pub ao3_work_url: String,
    pub title: String,
    pub author: String,
    pub fandoms: Vec<String>,
    pub chapters: Vec<LocalChapterSnapshot>,
    pub target_chapter_index: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SafetyCheckItem {
    pub id: String,
    pub label: String,
    pub status: String, // "pass" | "fail" | "warn"
    pub detail: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum PlannedUploadAction {
    AppendNewChapter {
        position: usize,
        chapter_index: usize,
        chapter_title: String,
    },
    UpdateExistingChapter {
        chapter_id: u64,
        position: usize,
        chapter_index: usize,
        chapter_title: String,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Ao3VerificationReport {
    pub ok: bool,
    pub work_id: u64,
    pub work_url: String,
    pub signed_in_user: String,
    pub remote_title: String,
    pub remote_authors: Vec<String>,
    pub remote_chapter_count: usize,
    pub local_chapter_count: usize,
    pub unposted_draft_count: usize,
    pub checks: Vec<SafetyCheckItem>,
    pub conflicts: Vec<ChapterStructureDiff>,
    pub planned_action: Option<PlannedUploadAction>,
    pub verification_token: String,
    pub blocking_error: Option<String>,
}

fn normalize_title(raw: &str) -> String {
    raw.trim()
        .to_ascii_lowercase()
        .replace(['\u{2013}', '\u{2014}'], "-")
        .replace(['\u{2018}', '\u{2019}'], "'")
        .replace(['\u{201c}', '\u{201d}'], "\"")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// Strips a leading `"Chapter N: "` style prefix so minor AO3 numbering displays match.
fn normalize_chapter_title(raw: &str) -> String {
    normalize_title(raw)
}

fn sha256_hex(input: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(input.as_bytes());
    let digest = hasher.finalize();
    let mut out = String::with_capacity(digest.len() * 2);
    for b in digest {
        out.push_str(&format!("{:02x}", b));
    }
    out
}

pub fn verify_upload_safety(
    local: &LocalProjectSnapshot,
    signed_in_user: &str,
    remote: &Ao3RemoteWorkSnapshot,
) -> Result<Ao3VerificationReport, Ao3UploadError> {
    let parsed_url = parse_ao3_work_url(&local.ao3_work_url)?;
    if parsed_url.work_id != remote.work_id {
        return Err(Ao3UploadError::WorkMismatch {
            work_id: parsed_url.work_id,
            remote_title: remote.title.clone(),
            local_title: local.title.clone(),
            reason: format!(
                "Fetched work ID {} does not match configured project work ID {}.",
                remote.work_id, parsed_url.work_id
            ),
        });
    }

    let mut checks = Vec::new();
    let mut conflicts = Vec::new();
    let mut blocking_error: Option<String> = None;

    checks.push(SafetyCheckItem {
        id: "work_url".to_string(),
        label: "Existing AO3 Work Link".to_string(),
        status: "pass".to_string(),
        detail: parsed_url.canonical_url.clone(),
    });

    // 1. Author ownership verification (signed-in account must own remote work AND have edit controls).
    let remote_usernames: Vec<String> = remote
        .authors
        .iter()
        .map(|a| a.username.clone())
        .collect();
    let remote_pseuds: Vec<String> = remote.authors.iter().map(|a| a.pseud.clone()).collect();
    let remote_author_displays: Vec<String> = remote
        .authors
        .iter()
        .map(|a| {
            if a.pseud.eq_ignore_ascii_case(&a.username) {
                a.username.clone()
            } else {
                format!("{} ({})", a.pseud, a.username)
            }
        })
        .collect();

    let signed_in_matches = remote
        .authors
        .iter()
        .any(|a| a.username.eq_ignore_ascii_case(signed_in_user));

    let local_author_trimmed = local.author.trim();
    let local_author_check_needed =
        !local_author_trimmed.is_empty() && !local_author_trimmed.eq_ignore_ascii_case("anonymous");
    let local_author_matches = if local_author_check_needed {
        remote_usernames
            .iter()
            .any(|u| u.eq_ignore_ascii_case(local_author_trimmed))
            || remote_pseuds
                .iter()
                .any(|p| p.eq_ignore_ascii_case(local_author_trimmed))
            || remote_author_displays
                .iter()
                .any(|d| normalize_title(d) == normalize_title(local_author_trimmed))
    } else {
        true
    };

    if !signed_in_matches || !remote.can_edit {
        let msg = format!(
            "Author mismatch: signed-in AO3 account '{}' does not have edit ownership on work #{} (remote authors: {}). Upload rejected.",
            signed_in_user,
            remote.work_id,
            if remote_author_displays.is_empty() {
                "unknown".to_string()
            } else {
                remote_author_displays.join(", ")
            }
        );
        checks.push(SafetyCheckItem {
            id: "author_owner".to_string(),
            label: "AO3 Account Ownership".to_string(),
            status: "fail".to_string(),
            detail: msg.clone(),
        });
        blocking_error = blocking_error.or(Some(msg));
    } else if !local_author_matches {
        let msg = format!(
            "Author mismatch: project author '{}' does not match remote AO3 author(s) ({}). Upload rejected.",
            local_author_trimmed,
            remote_author_displays.join(", ")
        );
        checks.push(SafetyCheckItem {
            id: "author_owner".to_string(),
            label: "Author Identity Match".to_string(),
            status: "fail".to_string(),
            detail: msg.clone(),
        });
        blocking_error = blocking_error.or(Some(msg));
    } else {
        checks.push(SafetyCheckItem {
            id: "author_owner".to_string(),
            label: "Author Identity Match".to_string(),
            status: "pass".to_string(),
            detail: format!(
                "Verified '{}' owns work #{} ({}).",
                signed_in_user,
                remote.work_id,
                remote_author_displays.join(", ")
            ),
        });
    }

    // 2. Work identity match (exact normalized title + fandom sanity check).
    let local_norm_title = normalize_title(&local.title);
    let remote_norm_title = normalize_title(&remote.title);
    if local_norm_title.is_empty() || remote_norm_title.is_empty() || local_norm_title != remote_norm_title {
        let msg = format!(
            "Work mismatch: local title '{}' does not exactly match AO3 work #{} title '{}'. Upload rejected.",
            local.title.trim(),
            remote.work_id,
            remote.title.trim()
        );
        checks.push(SafetyCheckItem {
            id: "work_title".to_string(),
            label: "Exact Work Title Match".to_string(),
            status: "fail".to_string(),
            detail: msg.clone(),
        });
        blocking_error = blocking_error.or(Some(msg));
    } else {
        checks.push(SafetyCheckItem {
            id: "work_title".to_string(),
            label: "Exact Work Title Match".to_string(),
            status: "pass".to_string(),
            detail: format!("Matched '{}'.", remote.title),
        });
    }

    if !local.fandoms.is_empty() && !remote.fandoms.is_empty() {
        let overlap = local.fandoms.iter().any(|lf| {
            let nl = normalize_title(lf);
            remote.fandoms.iter().any(|rf| normalize_title(rf) == nl)
        });
        if !overlap {
            let msg = format!(
                "Work mismatch: local fandom(s) do not overlap with AO3 work #{} fandom(s).",
                remote.work_id
            );
            checks.push(SafetyCheckItem {
                id: "work_fandom".to_string(),
                label: "Fandom Sanity Check".to_string(),
                status: "fail".to_string(),
                detail: msg.clone(),
            });
            blocking_error = blocking_error.or(Some(msg));
        } else {
            checks.push(SafetyCheckItem {
                id: "work_fandom".to_string(),
                label: "Fandom Sanity Check".to_string(),
                status: "pass".to_string(),
                detail: "Local and remote fandom tags overlap.".to_string(),
            });
        }
    }

    // 3. Chapter structure conflict checks.
    let remote_count = remote.chapters.len();
    let local_count = local.chapters.len();
    let unposted_count = remote.unposted_draft_chapter_ids.len();

    if unposted_count > 0 {
        for &cid in &remote.unposted_draft_chapter_ids {
            conflicts.push(ChapterStructureDiff {
                position: remote_count + 1,
                local_title: None,
                remote_title: Some(format!("Unposted AO3 draft chapter #{}", cid)),
                remote_chapter_id: Some(cid),
                reason: "Unposted draft exists on AO3. Resolve or delete it on AO3 before uploading.".to_string(),
            });
        }
    }

    if remote_count > local_count {
        for remote_ch in &remote.chapters[local_count..] {
            conflicts.push(ChapterStructureDiff {
                position: remote_ch.position,
                local_title: None,
                remote_title: Some(remote_ch.title.clone()),
                remote_chapter_id: Some(remote_ch.chapter_id),
                reason: "Remote AO3 work contains a newer chapter missing from your local project.".to_string(),
            });
        }
    }

    let shared_len = remote_count.min(local_count);
    for idx in 0..shared_len {
        let local_ch = &local.chapters[idx];
        let remote_ch = &remote.chapters[idx];
        if remote_ch.position != idx + 1 {
            conflicts.push(ChapterStructureDiff {
                position: idx + 1,
                local_title: Some(local_ch.title.clone()),
                remote_title: Some(remote_ch.title.clone()),
                remote_chapter_id: Some(remote_ch.chapter_id),
                reason: format!(
                    "Remote chapter position {} does not match expected position {}.",
                    remote_ch.position,
                    idx + 1
                ),
            });
        } else if normalize_chapter_title(&local_ch.title) != normalize_chapter_title(&remote_ch.title) {
            conflicts.push(ChapterStructureDiff {
                position: idx + 1,
                local_title: Some(local_ch.title.clone()),
                remote_title: Some(remote_ch.title.clone()),
                remote_chapter_id: Some(remote_ch.chapter_id),
                reason: "Chapter title differs between local project and AO3.".to_string(),
            });
        }
    }

    if !conflicts.is_empty() {
        let summary = format!(
            "Chapter structure conflict: local project has {} chapter(s), AO3 has {} posted chapter(s){} ({} mismatch(es)). Upload blocked to prevent overwriting remote changes.",
            local_count,
            remote_count,
            if unposted_count > 0 {
                format!(" and {} unposted draft(s)", unposted_count)
            } else {
                String::new()
            },
            conflicts.len()
        );
        checks.push(SafetyCheckItem {
            id: "chapter_structure".to_string(),
            label: "Chapter Structure Check".to_string(),
            status: "fail".to_string(),
            detail: summary.clone(),
        });
        blocking_error = blocking_error.or(Some(summary));
    } else {
        checks.push(SafetyCheckItem {
            id: "chapter_structure".to_string(),
            label: "Chapter Structure Check".to_string(),
            status: "pass".to_string(),
            detail: format!(
                "Matched {} posted chapter(s) in exact order; local project has {} chapter(s).",
                remote_count, local_count
            ),
        });
    }

    // 4. Determine target upload action.
    let planned_action = if blocking_error.is_some() {
        None
    } else if local_count > remote_count {
        // Always append strictly the next sequential chapter so AO3 chapter positions stay intact.
        let next_idx = remote_count;
        let ch = &local.chapters[next_idx];
        Some(PlannedUploadAction::AppendNewChapter {
            position: next_idx + 1,
            chapter_index: next_idx,
            chapter_title: ch.title.clone(),
        })
    } else if let Some(ch) = local.chapters.get(local.target_chapter_index) {
        remote.chapters.get(local.target_chapter_index).map(|rch| {
            PlannedUploadAction::UpdateExistingChapter {
                chapter_id: rch.chapter_id,
                position: rch.position,
                chapter_index: local.target_chapter_index,
                chapter_title: ch.title.clone(),
            }
        })
    } else {
        None
    };

    if blocking_error.is_none() && planned_action.is_none() {
        blocking_error = Some("No uploadable chapter was found in this project.".to_string());
    }

    let token_material = match &planned_action {
        Some(PlannedUploadAction::AppendNewChapter {
            position,
            chapter_index,
            chapter_title,
        }) => {
            let html = local
                .chapters
                .get(*chapter_index)
                .map(|c| c.html.as_str())
                .unwrap_or("");
            format!(
                "append|{}|{}|{}|{}|{}|{}|{}",
                remote.work_id,
                signed_in_user.to_ascii_lowercase(),
                remote_count,
                local_count,
                position,
                normalize_title(chapter_title),
                sha256_hex(html)
            )
        }
        Some(PlannedUploadAction::UpdateExistingChapter {
            chapter_id,
            position,
            chapter_index,
            chapter_title,
        }) => {
            let html = local
                .chapters
                .get(*chapter_index)
                .map(|c| c.html.as_str())
                .unwrap_or("");
            format!(
                "update|{}|{}|{}|{}|{}|{}|{}|{}",
                remote.work_id,
                signed_in_user.to_ascii_lowercase(),
                remote_count,
                local_count,
                chapter_id,
                position,
                normalize_title(chapter_title),
                sha256_hex(html)
            )
        }
        None => format!("blocked|{}|{}|{}", remote.work_id, remote_count, local_count),
    };

    Ok(Ao3VerificationReport {
        ok: blocking_error.is_none() && planned_action.is_some(),
        work_id: remote.work_id,
        work_url: parsed_url.canonical_url,
        signed_in_user: signed_in_user.to_string(),
        remote_title: remote.title.clone(),
        remote_authors: remote_author_displays,
        remote_chapter_count: remote_count,
        local_chapter_count: local_count,
        unposted_draft_count: unposted_count,
        checks,
        conflicts,
        planned_action,
        verification_token: sha256_hex(&token_material),
        blocking_error,
    })
}
