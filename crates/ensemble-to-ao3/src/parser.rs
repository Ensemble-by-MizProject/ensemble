use once_cell::sync::Lazy;
use regex::Regex;
use scraper::{Html, Selector};
use serde::{Deserialize, Serialize};

static CHAPTER_POS_PREFIX_RE: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"^(\d+)\.\s*(.*)$").unwrap_or_else(|_| unreachable!()));
static CHAPTER_HREF_ID_RE: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"/chapters/(\d+)").unwrap_or_else(|_| unreachable!()));
static AUTHOR_HREF_RE: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"/users/([^/]+)(?:/pseuds/([^/?#]+))?").unwrap_or_else(|_| unreachable!()));
static DATE_PAREN_RE: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"\((\d{4}-\d{2}-\d{2})\)").unwrap_or_else(|_| unreachable!()));

fn sel(css: &str) -> Option<Selector> {
    Selector::parse(css).ok()
}

fn text_of(el: scraper::ElementRef<'_>) -> String {
    el.text()
        .collect::<Vec<_>>()
        .join(" ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Ao3AuthorIdentity {
    pub username: String,
    pub pseud: String,
    pub display: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Ao3RemoteChapter {
    pub chapter_id: u64,
    pub position: usize,
    pub title: String,
    pub published_date: Option<String>,
    pub is_draft: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Ao3RemoteWorkSnapshot {
    pub work_id: u64,
    pub title: String,
    pub authors: Vec<Ao3AuthorIdentity>,
    pub fandoms: Vec<String>,
    pub can_edit: bool,
    pub chapters: Vec<Ao3RemoteChapter>,
    pub unposted_draft_chapter_ids: Vec<u64>,
    pub wip_length: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Ao3ChapterFormFields {
    pub action: String,
    pub method_override: Option<String>,
    pub authenticity_token: String,
    pub title: String,
    pub position: String,
    pub wip_length: String,
    pub published_day: String,
    pub published_month: String,
    pub published_year: String,
    pub author_ids: Vec<String>,
    pub summary: String,
    pub notes: String,
    pub endnotes: String,
    pub has_save_draft_button: bool,
    pub has_post_button: bool,
    pub has_update_button: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Ao3SubmissionOutcome {
    pub success: bool,
    pub chapter_id: Option<u64>,
    pub result_url: String,
    pub is_draft: bool,
    pub errors: Vec<String>,
}

/// Parses the logged-in AO3 username from `#greeting a.dropdown-toggle[href^="/users/"]`.
/// Requires the logout link to be present as well to avoid false positives on cached pages.
pub fn parse_logged_in_user(html: &str) -> Option<String> {
    let doc = Html::parse_document(html);
    let logout_sel = sel("#greeting a[href^='/users/logout']")?;
    doc.select(&logout_sel).next()?;

    let greeting_sel = sel("#greeting a.dropdown-toggle[href^='/users/']")?;
    let link = doc.select(&greeting_sel).next()?;
    let href = link.value().attr("href")?;
    let caps = AUTHOR_HREF_RE.captures(href)?;
    let username = caps.get(1)?.as_str().trim();
    if username.is_empty() || username.eq_ignore_ascii_case("login") {
        None
    } else {
        Some(username.to_string())
    }
}

fn parse_authors_from_doc(doc: &Html, selector_css: &str) -> Vec<Ao3AuthorIdentity> {
    let Some(author_sel) = sel(selector_css) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for el in doc.select(&author_sel) {
        let display = text_of(el);
        let Some(href) = el.value().attr("href") else {
            continue;
        };
        if let Some(caps) = AUTHOR_HREF_RE.captures(href) {
            let username = caps
                .get(1)
                .map(|m| m.as_str().trim().to_string())
                .unwrap_or_default();
            let pseud = caps
                .get(2)
                .map(|m| m.as_str().trim().to_string())
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| username.clone());
            if !username.is_empty()
                && !out
                    .iter()
                    .any(|a: &Ao3AuthorIdentity| a.username.eq_ignore_ascii_case(&username) && a.pseud.eq_ignore_ascii_case(&pseud))
            {
                out.push(Ao3AuthorIdentity {
                    username,
                    pseud,
                    display,
                });
            }
        }
    }
    out
}

pub fn parse_work_snapshot(
    work_id: u64,
    work_html: &str,
    navigate_html: &str,
    edit_html: Option<&str>,
) -> Ao3RemoteWorkSnapshot {
    let work_doc = Html::parse_document(work_html);
    let nav_doc = Html::parse_document(navigate_html);

    let title = sel("#workskin h2.title.heading")
        .and_then(|s| work_doc.select(&s).next())
        .map(text_of)
        .filter(|t| !t.is_empty())
        .or_else(|| {
            sel("#main h2.heading a[href^='/works/']")
                .and_then(|s| nav_doc.select(&s).next())
                .map(text_of)
        })
        .unwrap_or_default();

    let mut authors = parse_authors_from_doc(&work_doc, "#workskin h3.byline.heading a[rel='author']");
    if authors.is_empty() {
        authors = parse_authors_from_doc(&nav_doc, "#main h2.heading a[rel='author']");
    }

    let fandoms = sel("dd.fandom.tags a.tag")
        .map(|s| work_doc.select(&s).map(text_of).filter(|t| !t.is_empty()).collect())
        .unwrap_or_default();

    let add_chapter_href = format!("/works/{}/chapters/new", work_id);
    let edit_work_href = format!("/works/{}/edit", work_id);
    let can_edit = sel("ul.work.navigation.actions a")
        .map(|s| {
            work_doc.select(&s).any(|a| {
                a.value()
                    .attr("href")
                    .is_some_and(|h| h == add_chapter_href || h == edit_work_href)
            })
        })
        .unwrap_or(false)
        || edit_html.is_some();

    let wip_length = sel("dl.work.meta.group dd.chapters")
        .and_then(|s| work_doc.select(&s).next())
        .map(text_of)
        .and_then(|txt| txt.split_once('/').map(|(_, total)| total.trim().to_string()));

    let mut chapters = Vec::new();
    if let (Some(li_sel), Some(a_sel), Some(dt_sel)) = (
        sel("ol.chapter.index.group li"),
        sel("a[href*='/chapters/']"),
        sel("span.datetime"),
    ) {
        for (idx, li) in nav_doc.select(&li_sel).enumerate() {
            let Some(a) = li.select(&a_sel).next() else {
                continue;
            };
            let Some(href) = a.value().attr("href") else {
                continue;
            };
            let Some(id_caps) = CHAPTER_HREF_ID_RE.captures(href) else {
                continue;
            };
            let Ok(chapter_id) = id_caps[1].parse::<u64>() else {
                continue;
            };
            let raw_text = text_of(a);
            let (position, ch_title) = match CHAPTER_POS_PREFIX_RE.captures(&raw_text) {
                Some(caps) => (
                    caps[1].parse::<usize>().unwrap_or(idx + 1),
                    caps[2].trim().to_string(),
                ),
                None => (idx + 1, raw_text),
            };
            let published_date = li
                .select(&dt_sel)
                .next()
                .map(text_of)
                .and_then(|txt| DATE_PAREN_RE.captures(&txt).map(|c| c[1].to_string()));

            chapters.push(Ao3RemoteChapter {
                chapter_id,
                position,
                title: ch_title,
                published_date,
                is_draft: false,
            });
        }
    }

    // Detect unposted draft chapters listed on `/works/<id>/edit` (they appear as edit links
    // with `(DRAFT)` or IDs absent from the public `/navigate` chapter index).
    let mut unposted_draft_chapter_ids = Vec::new();
    if let Some(eh) = edit_html {
        let edit_doc = Html::parse_document(eh);
        let edit_prefix = format!("/works/{}/chapters/", work_id);
        if let Some(a_sel) = sel("a[href*='/chapters/']") {
            for a in edit_doc.select(&a_sel) {
                let Some(href) = a.value().attr("href") else {
                    continue;
                };
                if !href.starts_with(&edit_prefix) || !href.ends_with("/edit") {
                    continue;
                }
                if let Some(id_caps) = CHAPTER_HREF_ID_RE.captures(href) {
                    if let Ok(cid) = id_caps[1].parse::<u64>() {
                        let posted = chapters.iter().any(|c| c.chapter_id == cid);
                        if !posted && !unposted_draft_chapter_ids.contains(&cid) {
                            unposted_draft_chapter_ids.push(cid);
                        }
                    }
                }
            }
        }
    }

    Ao3RemoteWorkSnapshot {
        work_id,
        title,
        authors,
        fandoms,
        can_edit,
        chapters,
        unposted_draft_chapter_ids,
        wip_length,
    }
}

fn input_value(doc: &Html, selector_css: &str) -> String {
    sel(selector_css)
        .and_then(|s| doc.select(&s).next())
        .and_then(|el| el.value().attr("value"))
        .unwrap_or_default()
        .to_string()
}

fn textarea_value(doc: &Html, selector_css: &str) -> String {
    sel(selector_css)
        .and_then(|s| doc.select(&s).next())
        .map(|el| el.text().collect::<String>())
        .unwrap_or_default()
}

fn selected_option_value(doc: &Html, selector_css: &str) -> String {
    let opt_css = format!("{} option[selected]", selector_css);
    sel(&opt_css)
        .and_then(|s| doc.select(&s).next())
        .and_then(|el| el.value().attr("value"))
        .unwrap_or_default()
        .to_string()
}

/// Parses either `#new_chapter` (`/chapters/new`) or `form.edit_chapter` (`/chapters/<id>/edit`).
pub fn parse_chapter_form(html: &str) -> Option<Ao3ChapterFormFields> {
    let doc = Html::parse_document(html);
    let form_sel = sel("form#new_chapter, form.edit_chapter, form.new_chapter")?;
    let form = doc.select(&form_sel).next()?;
    let action = form.value().attr("action")?.to_string();

    let authenticity_token = input_value(&doc, "form#new_chapter input[name='authenticity_token'], form.edit_chapter input[name='authenticity_token'], form.new_chapter input[name='authenticity_token']");
    if authenticity_token.is_empty() {
        return None;
    }

    let method_override = sel("form.edit_chapter input[name='_method']")
        .and_then(|s| doc.select(&s).next())
        .and_then(|el| el.value().attr("value"))
        .map(ToOwned::to_owned);

    let author_ids: Vec<String> = sel("#chapter_author_attributes_ids option[selected]")
        .map(|s| {
            doc.select(&s)
                .filter_map(|el| el.value().attr("value").map(ToOwned::to_owned))
                .filter(|v| !v.is_empty())
                .collect()
        })
        .unwrap_or_default();

    let has_save_draft_button = sel("input[type='submit'][name='save_button']")
        .is_some_and(|s| doc.select(&s).next().is_some());
    let has_post_button = sel("input[type='submit'][name='post_without_preview_button']")
        .is_some_and(|s| doc.select(&s).next().is_some());
    let has_update_button = sel("input[type='submit'][name='update_button']")
        .is_some_and(|s| doc.select(&s).next().is_some());

    Some(Ao3ChapterFormFields {
        action,
        method_override,
        authenticity_token,
        title: input_value(&doc, "input[name='chapter[title]']"),
        position: input_value(&doc, "input[name='chapter[position]']"),
        wip_length: input_value(&doc, "input[name='chapter[wip_length]']"),
        published_day: selected_option_value(&doc, "select[name='chapter[published_at(3i)]']"),
        published_month: selected_option_value(&doc, "select[name='chapter[published_at(2i)]']"),
        published_year: selected_option_value(&doc, "select[name='chapter[published_at(1i)]']"),
        author_ids,
        summary: textarea_value(&doc, "textarea[name='chapter[summary]']"),
        notes: textarea_value(&doc, "textarea[name='chapter[notes]']"),
        endnotes: textarea_value(&doc, "textarea[name='chapter[endnotes]']"),
        has_save_draft_button,
        has_post_button,
        has_update_button,
    })
}

pub fn parse_submission_outcome(
    status: u16,
    final_url: &str,
    body: &str,
    requested_draft: bool,
) -> Ao3SubmissionOutcome {
    let doc = Html::parse_document(body);
    let errors: Vec<String> = sel("#error ul li, div.error ul li, #error_explanation ul li")
        .map(|s| doc.select(&s).map(text_of).filter(|t| !t.is_empty()).collect())
        .unwrap_or_default();

    let flash_text = sel("div.flash.notice, p.notice")
        .and_then(|s| doc.select(&s).next())
        .map(text_of)
        .unwrap_or_default();

    let chapter_id = CHAPTER_HREF_ID_RE
        .captures(final_url)
        .and_then(|c| c[1].parse::<u64>().ok());

    let draft_detected = requested_draft
        || flash_text.to_ascii_lowercase().contains("draft")
        || body.to_ascii_lowercase().contains("this chapter is a draft");

    if !errors.is_empty() {
        return Ao3SubmissionOutcome {
            success: false,
            chapter_id,
            result_url: final_url.to_string(),
            is_draft: draft_detected,
            errors,
        };
    }

    let ok_status = (200..400).contains(&status);
    let has_success_signal = flash_text.to_ascii_lowercase().contains("posted")
        || flash_text.to_ascii_lowercase().contains("updated")
        || flash_text.to_ascii_lowercase().contains("saved")
        || flash_text.to_ascii_lowercase().contains("draft")
        || chapter_id.is_some();

    Ao3SubmissionOutcome {
        success: ok_status && has_success_signal,
        chapter_id,
        result_url: final_url.to_string(),
        is_draft: draft_detected,
        errors,
    }
}
