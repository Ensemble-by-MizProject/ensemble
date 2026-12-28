use crate::types::{
    Ao3ChapterContent, Ao3FullWork, Ao3ImageEmbed, Ao3Pseud, Ao3WorkSkin, Ao3WorkSummary,
};
use once_cell::sync::Lazy;
use regex::Regex;
use scraper::{ElementRef, Html, Selector};
use std::collections::HashSet;

pub struct Ao3Parser;

fn sel(pattern: &str) -> Option<Selector> {
    Selector::parse(pattern).ok()
}

fn decode_html_entities(input: &str) -> String {
    if !input.contains('&') {
        return input.to_string();
    }
    let mut out = String::with_capacity(input.len());
    let mut rest = input;
    while let Some(amp_idx) = rest.find('&') {
        out.push_str(&rest[..amp_idx]);
        let after_amp = &rest[amp_idx..];
        if let Some(semi_rel) = after_amp[..after_amp.len().min(12)].find(';') {
            let entity = &after_amp[1..semi_rel];
            let decoded_char = match entity {
                "amp" => Some('&'),
                "lt" => Some('<'),
                "gt" => Some('>'),
                "quot" => Some('"'),
                "apos" => Some('\''),
                "nbsp" => Some(' '),
                _ if entity.starts_with("#x") || entity.starts_with("#X") => {
                    u32::from_str_radix(&entity[2..], 16)
                        .ok()
                        .and_then(char::from_u32)
                }
                _ if entity.starts_with('#') => entity[1..]
                    .parse::<u32>()
                    .ok()
                    .and_then(char::from_u32),
                _ => None,
            };
            if let Some(ch) = decoded_char {
                out.push(ch);
                rest = &after_amp[semi_rel + 1..];
                continue;
            }
        }
        out.push('&');
        rest = &rest[amp_idx + 1..];
    }
    out.push_str(rest);
    out
}

fn sanitize_tag_text(tag: &str) -> String {
    decode_html_entities(tag).trim().to_string()
}

fn clean_chapter_inner_html(raw: &str) -> String {
    static RE_LANDMARK: Lazy<Option<Regex>> = Lazy::new(|| {
        Regex::new(r#"(?si)^\s*<h3[^>]*class=["'][^"']*landmark[^"']*["'][^>]*>.*?</h3>\s*"#)
            .ok()
    });
    static RE_COMMENTS: Lazy<Option<Regex>> = Lazy::new(|| Regex::new(r#"(?s)<!--.*?-->"#).ok());

    let step1 = match RE_LANDMARK.as_ref() {
        Some(re) => re.replace(raw.trim(), "").into_owned(),
        None => raw.trim().to_string(),
    };
    let step2 = match RE_COMMENTS.as_ref() {
        Some(re) => re.replace_all(&step1, "").into_owned(),
        None => step1,
    };
    step2.trim().to_string()
}

fn looks_like_ao3_download_boilerplate(css: &str) -> bool {
    let lower = css.to_lowercase();
    (lower.contains("p.message") && lower.contains(".meta"))
        || (lower.contains("#preface") && lower.contains("dl.tags"))
        || (lower.contains(".meta .tags") && lower.contains("font-family"))
}

fn strip_chapter_number_prefix(raw_title: &str) -> String {
    static RE_CHAP_PREFIX: Lazy<Option<Regex>> =
        Lazy::new(|| Regex::new(r#"(?i)^chapter\s+\d+\s*:\s*"#).ok());
    let cleaned = decode_html_entities(raw_title)
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    match RE_CHAP_PREFIX.as_ref() {
        Some(re) => {
            let stripped = re.replace(&cleaned, "").trim().to_string();
            if stripped.is_empty() {
                cleaned
            } else {
                stripped
            }
        }
        None => cleaned,
    }
}

fn collect_element_text(el: ElementRef<'_>) -> String {
    el.text().collect::<Vec<_>>().join(" ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn strip_html_tags(input: &str) -> String {
    static TAG_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"<[^>]+>").unwrap());
    TAG_RE.replace_all(input, "").trim().to_string()
}

fn extract_tags_from_dd(html: &str, dd_class: &str) -> Vec<String> {
    let mut result = Vec::new();
    let pattern = format!(
        r#"(?s)<dd[^>]+class=["'][^"']*{}[^"']*tags[^"']*["'][^>]*>(.*?)</dd>"#,
        regex::escape(dd_class)
    );
    let Ok(re_dd) = Regex::new(&pattern) else {
        return result;
    };
    static RE_TAG: Lazy<Regex> =
        Lazy::new(|| Regex::new(r#"<a[^>]+class=["']tag["'][^>]*>([^<]+)</a>"#).unwrap());

    if let Some(caps) = re_dd.captures(html) {
        let inner = &caps[1];
        for t_caps in RE_TAG.captures_iter(inner) {
            let tag = sanitize_tag_text(&t_caps[1]);
            if !tag.is_empty() && !result.contains(&tag) {
                result.push(tag);
            }
        }
    }
    result
}

fn extract_authors(html: &str) -> Vec<String> {
    static RE_BYLINE: Lazy<Regex> = Lazy::new(|| {
        Regex::new(r#"(?s)<h3[^>]+class=["'][^"']*byline[^"']*heading[^"']*["'][^>]*>(.*?)</h3>"#)
            .unwrap()
    });
    static RE_AUTHOR: Lazy<Regex> =
        Lazy::new(|| Regex::new(r#"<a[^>]+rel=["']author["'][^>]*>([^<]+)</a>"#).unwrap());

    let search_area = RE_BYLINE
        .captures(html)
        .map(|c| c[1].to_string())
        .unwrap_or_else(|| html.to_string());

    let mut authors = Vec::new();
    for caps in RE_AUTHOR.captures_iter(&search_area) {
        let author = sanitize_tag_text(&caps[1]);
        if !author.is_empty() && !authors.contains(&author) {
            authors.push(author);
        }
    }
    authors
}

impl Ao3Parser {
    pub fn parse_authenticity_token(html_data: &[u8]) -> String {
        let html = String::from_utf8_lossy(html_data);
        static RE1: Lazy<Regex> = Lazy::new(|| {
            Regex::new(r#"name=["']authenticity_token["']\s+value=["']([^"']+)["']"#).unwrap()
        });
        static RE2: Lazy<Regex> = Lazy::new(|| {
            Regex::new(r#"value=["']([^"']+)["']\s+name=["']authenticity_token["']"#).unwrap()
        });

        if let Some(caps) = RE1.captures(&html) {
            return caps[1].to_string();
        }
        if let Some(caps) = RE2.captures(&html) {
            return caps[1].to_string();
        }
        String::new()
    }

    pub fn parse_username(html_data: &[u8]) -> String {
        let html = String::from_utf8_lossy(html_data);
        static RE_GREETING: Lazy<Regex> = Lazy::new(|| {
            Regex::new(r#"(?s)id=["']greeting["'].*?href=["']/users/([^/"']+)["']"#).unwrap()
        });
        static RE_PROFILE: Lazy<Regex> = Lazy::new(|| {
            Regex::new(r#"href=["']/users/([^/"']+)/(?:profile|preferences|subscriptions)["']"#)
                .unwrap()
        });
        static RE_HI: Lazy<Regex> =
            Lazy::new(|| Regex::new(r"Hi,\s*([A-Za-z0-9_-]+)!").unwrap());

        if let Some(caps) = RE_GREETING.captures(&html) {
            return caps[1].to_string();
        }
        if let Some(caps) = RE_PROFILE.captures(&html) {
            return caps[1].to_string();
        }
        if let Some(caps) = RE_HI.captures(&html) {
            return caps[1].to_string();
        }
        String::new()
    }

    pub fn parse_pseuds_list(html_data: &[u8]) -> Vec<Ao3Pseud> {
        let html = String::from_utf8_lossy(html_data);
        static RE: Lazy<Regex> = Lazy::new(|| {
            Regex::new(r#"<a[^>]+href=["']/users/[^/]+/pseuds/([^"']+)["'][^>]*>([^<]+)</a>"#)
                .unwrap()
        });

        let mut pseuds = Vec::new();
        let mut seen = HashSet::new();

        for caps in RE.captures_iter(&html) {
            let slug = caps[1].trim();
            let name = caps[2].trim();
            let lower = name.to_lowercase();
            if !name.is_empty()
                && !seen.contains(name)
                && !lower.contains("edit")
                && !lower.contains("new")
                && !lower.contains("delete")
            {
                seen.insert(name.to_string());
                pseuds.push(Ao3Pseud {
                    name: name.to_string(),
                    url: format!("/users/{}/pseuds/{}", slug, slug),
                    is_default: html.contains(&format!("{} (default)", name)),
                });
            }
        }
        pseuds
    }

    pub fn parse_works_list(html_data: &[u8]) -> Vec<Ao3WorkSummary> {
        let html = String::from_utf8_lossy(html_data);
        static RE_SPLIT: Lazy<Regex> =
            Lazy::new(|| Regex::new(r#"<li[^>]+id=["']work_(\d+)["']"#).unwrap());
        static RE_AUTHOR: Lazy<Regex> =
            Lazy::new(|| Regex::new(r#"rel=["']author["'][^>]*>([^<]+)</a>"#).unwrap());
        static RE_FANDOM_BLOCK: Lazy<Regex> = Lazy::new(|| {
            Regex::new(r#"(?s)<h5[^>]+class=["'][^"']*fandoms[^"']*["'][^>]*>(.*?)</h5>"#).unwrap()
        });
        static RE_TAG_LINK: Lazy<Regex> =
            Lazy::new(|| Regex::new(r#"<a[^>]+class=["']tag["'][^>]*>([^<]+)</a>"#).unwrap());
        static RE_WORDS: Lazy<Regex> =
            Lazy::new(|| Regex::new(r#"<dd[^>]+class=["']words["'][^>]*>([0-9,]+)</dd>"#).unwrap());
        static RE_CHAP: Lazy<Regex> = Lazy::new(|| {
            Regex::new(
                r#"<dd[^>]+class=["']chapters["'][^>]*>(?:<a[^>]*>)?(\d+)(?:</a>)?/(\d+|\?)"#,
            )
            .unwrap()
        });
        static RE_TAGS_LIST: Lazy<Regex> = Lazy::new(|| {
            Regex::new(r#"<li[^>]*class=["']([^"']+)["'][^>]*>\s*<a[^>]*class=["']tag["'][^>]*>([^<]+)</a>"#).unwrap()
        });
        static RE_REQ_RATING: Lazy<Regex> = Lazy::new(|| {
            Regex::new(r#"<span[^>]+class=["'][^"']*rating-([a-z-]+)[^"']*["'][^>]*title=["']([^"']+)["']"#).unwrap()
        });
        static RE_REQ_CAT: Lazy<Regex> = Lazy::new(|| {
            Regex::new(r#"<span[^>]+class=["'][^"']*category-([a-z-]+)[^"']*["'][^>]*title=["']([^"']+)["']"#).unwrap()
        });

        let mut matches: Vec<(i32, usize)> = Vec::new();
        for caps in RE_SPLIT.captures_iter(&html) {
            if let Some(m) = caps.get(0) {
                let wid = caps[1].parse::<i32>().unwrap_or(0);
                matches.push((wid, m.start()));
            }
        }

        let mut works = Vec::new();
        for i in 0..matches.len() {
            let (work_id, start_pos) = matches[i];
            let end_pos = if i + 1 < matches.len() {
                matches[i + 1].1
            } else {
                html.len()
            };
            let block = &html[start_pos..end_pos];

            let mut w = Ao3WorkSummary {
                work_id,
                ..Default::default()
            };

            let title_pattern = format!(
                r#"<a[^>]+href=["']/works/{}["'][^>]*>([^<]+)</a>"#,
                work_id
            );
            if let Ok(re_title) = Regex::new(&title_pattern) {
                if let Some(tc) = re_title.captures(block) {
                    w.title = tc[1].trim().to_string();
                }
            }
            if w.title.is_empty() {
                w.title = format!("Work {}", work_id);
            }

            let authors: Vec<String> = RE_AUTHOR
                .captures_iter(block)
                .map(|c| c[1].trim().to_string())
                .collect();
            w.pseud = if authors.is_empty() {
                "Anonymous".to_string()
            } else {
                authors.join(", ")
            };

            let mut fandom_list = Vec::new();
            if let Some(fb) = RE_FANDOM_BLOCK.captures(block) {
                for fc in RE_TAG_LINK.captures_iter(&fb[1]) {
                    fandom_list.push(fc[1].trim().to_string());
                }
            }
            w.fandom = if fandom_list.is_empty() {
                "Unspecified".to_string()
            } else {
                fandom_list.join(", ")
            };

            if let Some(wc) = RE_WORDS.captures(block) {
                let num_str = wc[1].replace(',', "");
                w.word_count = num_str.parse::<usize>().unwrap_or(0);
            }

            if let Some(cc) = RE_CHAP.captures(block) {
                w.chapter_count = cc[1].parse::<usize>().unwrap_or(1);
                let tot_str = &cc[2];
                w.total_chapters = if tot_str == "?" {
                    -1
                } else {
                    tot_str.parse::<i32>().unwrap_or(1)
                };
            } else {
                w.chapter_count = 1;
                w.total_chapters = 1;
            }

            for tc in RE_TAGS_LIST.captures_iter(block) {
                let cls = &tc[1];
                let tag_text = sanitize_tag_text(&tc[2]);
                if cls.contains("warning") {
                    if !w.archive_warnings.contains(&tag_text) {
                        w.archive_warnings.push(tag_text);
                    }
                } else if cls.contains("relationship") {
                    if !w.relationships.contains(&tag_text) {
                        w.relationships.push(tag_text);
                    }
                } else if cls.contains("character") {
                    if !w.characters.contains(&tag_text) {
                        w.characters.push(tag_text);
                    }
                } else if cls.contains("freeform")
                    && !w.tags.contains(&tag_text) {
                        w.tags.push(tag_text);
                    }
            }

            if let Some(rc) = RE_REQ_RATING.captures(block) {
                w.rating = rc[2].trim().to_string();
            }

            if let Some(cat_c) = RE_REQ_CAT.captures(block) {
                for c in cat_c[2].split(',') {
                    let trimmed = c.trim().to_string();
                    if !trimmed.is_empty() && !w.categories.contains(&trimmed) {
                        w.categories.push(trimmed);
                    }
                }
            }

            works.push(w);
        }

        works
    }

    pub fn parse_next_page_url(html_data: &[u8]) -> String {
        let html = String::from_utf8_lossy(html_data);
        static RE: Lazy<Regex> =
            Lazy::new(|| Regex::new(r#"<a[^>]+rel=["']next["'][^>]+href=["']([^"']+)["']"#).unwrap());
        RE.captures(&html)
            .map(|c| c[1].to_string())
            .unwrap_or_default()
    }

    pub fn parse_skins_list(html_data: &[u8]) -> Vec<Ao3WorkSkin> {
        let html = String::from_utf8_lossy(html_data);
        static RE_SKIN: Lazy<Regex> = Lazy::new(|| {
            Regex::new(r#"(?s)<li[^>]+id=["']skin_(\d+)["'][^>]*>(.*?)</li>"#).unwrap()
        });
        static RE_TITLE: Lazy<Regex> =
            Lazy::new(|| Regex::new(r#"<h4[^>]*>\s*<a[^>]*>([^<]+)</a>"#).unwrap());

        let mut skins = Vec::new();
        for caps in RE_SKIN.captures_iter(&html) {
            let skin_id = caps[1].parse::<i32>().unwrap_or(0);
            let block = &caps[2];
            let name = RE_TITLE
                .captures(block)
                .map(|c| c[1].trim().to_string())
                .unwrap_or_else(|| format!("Skin {}", skin_id));
            let block_lower = block.to_lowercase();
            let is_work_skin =
                block_lower.contains("workskin") || block_lower.contains("work skin");
            skins.push(Ao3WorkSkin {
                skin_id,
                name,
                css_content: String::new(),
                is_work_skin,
            });
        }
        skins
    }

    pub fn parse_skin_css(html_data: &[u8]) -> String {
        let html = String::from_utf8_lossy(html_data);
        let doc = Html::parse_document(&html);

        for pat in [
            "textarea#skin_css",
            "#main pre",
            "pre",
            "style#workskin",
        ] {
            if let Some(s) = sel(pat) {
                if let Some(el) = doc.select(&s).next() {
                    let text = el.text().collect::<Vec<_>>().join("");
                    let decoded = decode_html_entities(&text).trim().to_string();
                    if !decoded.is_empty() {
                        return decoded;
                    }
                }
            }
        }
        String::new()
    }

    pub fn extract_work_skin_css(input: &str) -> String {
        let trimmed = input.trim();
        if trimmed.is_empty() {
            return String::new();
        }
        let lower = trimmed.to_lowercase();
        let looks_like_html = lower.contains("<textarea")
            || lower.contains("<html")
            || lower.contains("<style")
            || lower.contains("<pre")
            || lower.contains("<!doctype");

        if !looks_like_html {
            return trimmed.to_string();
        }

        let from_skin_page = Self::parse_skin_css(trimmed.as_bytes());
        if !from_skin_page.is_empty() {
            return from_skin_page;
        }

        Self::parse_full_work(trimmed.as_bytes()).work_skin_css
    }

    pub fn parse_full_work(html_data: &[u8]) -> Ao3FullWork {
        let html = String::from_utf8_lossy(html_data);
        let doc = Html::parse_document(&html);
        let mut full_work = Ao3FullWork::default();

        // 1. Title & Authors (supports both AO3 Download #preface and live work pages)
        for title_pat in [
            "#preface .meta h1",
            "#preface h1",
            "h2.title.heading",
            "h2.title",
        ] {
            if let Some(s) = sel(title_pat) {
                if let Some(el) = doc.select(&s).next() {
                    let title = decode_html_entities(&collect_element_text(el));
                    if !title.is_empty() {
                        full_work.summary.title = title;
                        break;
                    }
                }
            }
        }

        let authors = extract_authors(&html);
        if !authors.is_empty() {
            full_work.summary.pseud = authors.join(", ");
        } else if let Some(byline_sel) = sel("#preface .byline, .preface .byline") {
            if let Some(el) = doc.select(&byline_sel).next() {
                let raw = decode_html_entities(&collect_element_text(el));
                let cleaned = raw
                    .strip_prefix("by ")
                    .or_else(|| raw.strip_prefix("By "))
                    .unwrap_or(&raw)
                    .trim()
                    .to_string();
                if !cleaned.is_empty() {
                    full_work.summary.pseud = cleaned;
                }
            }
        }

        // 2. Metadata tags (live work `dl.work.meta.group` first, then Download `#preface dl.tags`)
        let ratings = extract_tags_from_dd(&html, "rating");
        if let Some(first_rating) = ratings.first() {
            full_work.summary.rating = first_rating.clone();
        } else {
            static RE_RATE: Lazy<Option<Regex>> = Lazy::new(|| {
                Regex::new(r#"(?s)<dd[^>]+class=["'][^"']*rating[^"']*tags[^"']*["'][^>]*>(.*?)</dd>"#).ok()
            });
            if let Some(re) = RE_RATE.as_ref() {
                if let Some(caps) = re.captures(&html) {
                    full_work.summary.rating = sanitize_tag_text(&strip_html_tags(&caps[1]));
                }
            }
        }

        full_work.summary.archive_warnings = extract_tags_from_dd(&html, "warning");
        full_work.summary.categories = extract_tags_from_dd(&html, "category");
        full_work.summary.fandoms = extract_tags_from_dd(&html, "fandom");
        full_work.summary.relationships = extract_tags_from_dd(&html, "relationship");
        full_work.summary.characters = extract_tags_from_dd(&html, "character");
        full_work.summary.tags = extract_tags_from_dd(&html, "freeform");

        // Parse AO3 Downloaded HTML `#preface dl.tags` (<dt>Category:</dt><dd>...</dd>)
        if let Some(dl_sel) = sel("#preface dl.tags") {
            if let Some(dl_el) = doc.select(&dl_sel).next() {
                let tag_link_sel = sel("a");
                let mut current_label = String::new();
                for child in dl_el.children() {
                    if let Some(el_ref) = ElementRef::wrap(child) {
                        let tag_name = el_ref.value().name();
                        if tag_name.eq_ignore_ascii_case("dt") {
                            current_label = collect_element_text(el_ref).to_lowercase();
                        } else if tag_name.eq_ignore_ascii_case("dd") {
                            let mut values: Vec<String> = Vec::new();
                            if let Some(ref a_sel) = tag_link_sel {
                                for a_el in el_ref.select(a_sel) {
                                    let t = sanitize_tag_text(&collect_element_text(a_el));
                                    if !t.is_empty() && !values.contains(&t) {
                                        values.push(t);
                                    }
                                }
                            }
                            if values.is_empty() {
                                for part in collect_element_text(el_ref).split(',') {
                                    let t = sanitize_tag_text(part);
                                    if !t.is_empty() && !values.contains(&t) {
                                        values.push(t);
                                    }
                                }
                            }

                            if current_label.starts_with("rating")
                                && full_work.summary.rating == "Not Rated"
                            {
                                if let Some(first) = values.first() {
                                    full_work.summary.rating = first.clone();
                                }
                            } else if current_label.contains("warning")
                                && full_work.summary.archive_warnings.is_empty()
                            {
                                full_work.summary.archive_warnings = values;
                            } else if current_label.starts_with("categor")
                                && full_work.summary.categories.is_empty()
                            {
                                full_work.summary.categories = values;
                            } else if current_label.starts_with("fandom")
                                && full_work.summary.fandoms.is_empty()
                            {
                                full_work.summary.fandoms = values;
                            } else if current_label.starts_with("relationship")
                                && full_work.summary.relationships.is_empty()
                            {
                                full_work.summary.relationships = values;
                            } else if current_label.starts_with("character")
                                && full_work.summary.characters.is_empty()
                            {
                                full_work.summary.characters = values;
                            } else if (current_label.contains("additional tag")
                                || current_label.contains("freeform"))
                                && full_work.summary.tags.is_empty()
                            {
                                full_work.summary.tags = values;
                            }
                        }
                    }
                }
            }
        }

        if full_work.summary.rating.is_empty() {
            full_work.summary.rating = "Not Rated".to_string();
        }
        if !full_work.summary.fandoms.is_empty() {
            full_work.summary.fandom = full_work.summary.fandoms.join(", ");
        }

        // 3. Summary text
        for sum_pat in [
            "div.summary.module blockquote.userstuff",
            "#preface blockquote.userstuff",
            "blockquote.userstuff",
        ] {
            if let Some(s) = sel(sum_pat) {
                if let Some(el) = doc.select(&s).next() {
                    let sum_txt = decode_html_entities(&collect_element_text(el));
                    if !sum_txt.is_empty() {
                        full_work.summary.summary_text = sum_txt;
                        break;
                    }
                }
            }
        }

        // 4. Work Skin CSS (explicit #workskin style first; skip AO3 Download print boilerplate)
        if let Some(ws_sel) = sel("style#workskin") {
            if let Some(el) = doc.select(&ws_sel).next() {
                full_work.work_skin_css =
                    decode_html_entities(&el.text().collect::<Vec<_>>().join(""))
                        .trim()
                        .to_string();
            }
        }
        if full_work.work_skin_css.is_empty() {
            if let Some(style_sel) = sel("style") {
                let mut candidates = Vec::new();
                for el in doc.select(&style_sel) {
                    let raw_css =
                        decode_html_entities(&el.text().collect::<Vec<_>>().join(""))
                            .trim()
                            .to_string();
                    if raw_css.is_empty() || looks_like_ao3_download_boilerplate(&raw_css) {
                        continue;
                    }
                    candidates.push(raw_css);
                }
                if let Some(explicit_ws) = candidates.iter().find(|c| c.contains("#workskin")) {
                    full_work.work_skin_css = explicit_ws.clone();
                } else if let Some(first_non_boilerplate) = candidates.into_iter().next() {
                    full_work.work_skin_css = first_non_boilerplate;
                }
            }
        }

        // 5. Chapters extraction (using scraper DOM inner_html so nested <div> elements stay intact)
        // 5a. Live AO3 multi-chapter page (`div#chapter-1`, `div#chapter-2`, ...)
        if let Some(chap_container_sel) = sel("div[id^=\"chapter-\"]") {
            let mut live_chapters: Vec<Ao3ChapterContent> = Vec::new();
            let title_sel = sel("h3.title");
            let article_body_sel = sel("div.userstuff[role=\"article\"]");
            let fallback_body_sel = sel("div.userstuff");

            for el in doc.select(&chap_container_sel) {
                let Some(id_attr) = el.value().id() else {
                    continue;
                };
                let Some(num_str) = id_attr.strip_prefix("chapter-") else {
                    continue;
                };
                if num_str.parse::<usize>().is_err() {
                    continue;
                }

                let idx = live_chapters.len() + 1;
                let mut chap = Ao3ChapterContent {
                    chapter_number: idx,
                    ..Default::default()
                };

                if let Some(ref ts) = title_sel {
                    if let Some(t_el) = el.select(ts).next() {
                        chap.title = strip_chapter_number_prefix(&collect_element_text(t_el));
                    }
                }
                if chap.title.is_empty() {
                    chap.title = format!("Chapter {}", idx);
                }

                let body_el = article_body_sel
                    .as_ref()
                    .and_then(|s| el.select(s).next())
                    .or_else(|| fallback_body_sel.as_ref().and_then(|s| el.select(s).next()));
                if let Some(b_el) = body_el {
                    chap.body_html = clean_chapter_inner_html(&b_el.inner_html());
                }
                live_chapters.push(chap);
            }

            if !live_chapters.is_empty() {
                full_work.chapters = live_chapters;
            }
        }

        // 5b. AO3 Official Downloaded HTML (`#chapters` containing `.meta.group` / `h2.heading` + `div.userstuff`)
        if full_work.chapters.is_empty() {
            if let Some(chapters_sel) = sel("#chapters") {
                if let Some(chapters_el) = doc.select(&chapters_sel).next() {
                    let has_meta_groups = sel(".meta.group h2.heading, .meta h2.heading")
                        .map(|s| chapters_el.select(&s).next().is_some())
                        .unwrap_or(false);
                    let userstuff_divs: Vec<ElementRef<'_>> = sel("div.userstuff")
                        .map(|s| chapters_el.select(&s).collect())
                        .unwrap_or_default();

                    if has_meta_groups || userstuff_divs.len() > 1 {
                        let heading_sel = sel("h2.heading, h2, h3.title");
                        let mut downloaded_chapters: Vec<Ao3ChapterContent> = Vec::new();
                        let mut pending_title: Option<String> = None;

                        for child in chapters_el.children() {
                            let Some(c_el) = ElementRef::wrap(child) else {
                                continue;
                            };
                            let classes: Vec<&str> = c_el.value().classes().collect();
                            let tag_name = c_el.value().name();

                            if classes.contains(&"meta") || tag_name == "h2" {
                                if tag_name == "h2" {
                                    let t = strip_chapter_number_prefix(&collect_element_text(c_el));
                                    if !t.is_empty() {
                                        pending_title = Some(t);
                                    }
                                } else if let Some(ref hs) = heading_sel {
                                    if let Some(h_el) = c_el.select(hs).next() {
                                        let t = strip_chapter_number_prefix(&collect_element_text(h_el));
                                        if !t.is_empty() {
                                            pending_title = Some(t);
                                        }
                                    }
                                }
                            } else if classes.contains(&"userstuff") {
                                let idx = downloaded_chapters.len() + 1;
                                let title = pending_title
                                    .take()
                                    .filter(|s| !s.is_empty())
                                    .unwrap_or_else(|| format!("Chapter {}", idx));
                                let body_html = clean_chapter_inner_html(&c_el.inner_html());
                                downloaded_chapters.push(Ao3ChapterContent {
                                    chapter_number: idx,
                                    title,
                                    body_html,
                                    ..Default::default()
                                });
                            }
                        }

                        if !downloaded_chapters.is_empty() {
                            full_work.chapters = downloaded_chapters;
                        }
                    }

                    // Single-chapter AO3 download or `#chapters.userstuff`
                    if full_work.chapters.is_empty() {
                        let body_html = if let Some(first_div) = userstuff_divs.into_iter().next() {
                            clean_chapter_inner_html(&first_div.inner_html())
                        } else if chapters_el.value().classes().any(|c| c == "userstuff") {
                            clean_chapter_inner_html(&chapters_el.inner_html())
                        } else {
                            String::new()
                        };

                        if !body_html.is_empty() {
                            full_work.chapters.push(Ao3ChapterContent {
                                chapter_number: 1,
                                title: if full_work.summary.title.is_empty() {
                                    "Chapter 1".to_string()
                                } else {
                                    full_work.summary.title.clone()
                                },
                                body_html,
                                ..Default::default()
                            });
                        }
                    }
                }
            }
        }

        // 5c. Generic live single-chapter or HTML fragment (`div.userstuff`)
        if full_work.chapters.is_empty() {
            let mut body_html = String::new();
            for body_pat in [
                "#chapters div.userstuff",
                "div.userstuff[role=\"article\"]",
                "div.userstuff",
            ] {
                if let Some(s) = sel(body_pat) {
                    if let Some(el) = doc.select(&s).next() {
                        body_html = clean_chapter_inner_html(&el.inner_html());
                        if !body_html.is_empty() {
                            break;
                        }
                    }
                }
            }
            full_work.chapters.push(Ao3ChapterContent {
                chapter_number: 1,
                title: if full_work.summary.title.is_empty() {
                    "Chapter 1".to_string()
                } else {
                    full_work.summary.title.clone()
                },
                body_html,
                ..Default::default()
            });
        }

        // 6. Scan all chapters for embedded <img> tags
        static RE_IMG: Lazy<Regex> =
            Lazy::new(|| Regex::new(r#"(?i)<img\b([^>]*?)/?>"#).unwrap());
        static RE_SRC: Lazy<Regex> =
            Lazy::new(|| Regex::new(r#"(?i)src\s*=\s*["']([^"']+)["']"#).unwrap());
        static RE_ALT: Lazy<Regex> =
            Lazy::new(|| Regex::new(r#"(?i)alt\s*=\s*["']([^"']*)["']"#).unwrap());
        static RE_IMG_TITLE: Lazy<Regex> =
            Lazy::new(|| Regex::new(r#"(?i)title\s*=\s*["']([^"']*)["']"#).unwrap());

        for chap in &full_work.chapters {
            for img_caps in RE_IMG.captures_iter(&chap.body_html) {
                let attrs = &img_caps[1];
                if let Some(src_caps) = RE_SRC.captures(attrs) {
                    let mut embed = Ao3ImageEmbed {
                        url: src_caps[1].trim().to_string(),
                        chapter_number: chap.chapter_number,
                        ..Default::default()
                    };
                    if let Some(alt_caps) = RE_ALT.captures(attrs) {
                        embed.alt = sanitize_tag_text(&alt_caps[1]);
                    }
                    if let Some(tit_caps) = RE_IMG_TITLE.captures(attrs) {
                        embed.title = sanitize_tag_text(&tit_caps[1]);
                    }
                    full_work.embedded_images.push(embed);
                }
            }
        }

        full_work
    }
}
