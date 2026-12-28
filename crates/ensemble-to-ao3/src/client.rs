use crate::cloudflare::classify_http_response;
use crate::cookie_store::Ao3CookieStore;
use crate::error::Ao3UploadError;
use crate::parser::{
    parse_chapter_form, parse_logged_in_user, parse_submission_outcome, parse_work_snapshot,
    Ao3RemoteWorkSnapshot, Ao3SubmissionOutcome,
};
use crate::url::{is_ao3_https_url, AO3_ORIGIN};
use reqwest::header::{ACCEPT, ACCEPT_LANGUAGE, COOKIE, ORIGIN, REFERER};
use reqwest::redirect::Policy;
use reqwest::Client;
use std::time::Duration;
use url::Url;

const USER_AGENT: &str =
    "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/128.0.0.0 Safari/537.36 Ensemble/1.3.0";

pub struct Ao3DirectClient {
    http: Client,
}

impl Ao3DirectClient {
    pub fn new() -> Result<Self, Ao3UploadError> {
        let redirect_policy = Policy::custom(|attempt| {
            if attempt.previous().len() >= 5 {
                return attempt.error("Too many redirects from AO3.");
            }
            if is_ao3_https_url(attempt.url()) {
                attempt.follow()
            } else {
                attempt.stop()
            }
        });

        let http = Client::builder()
            .https_only(true)
            .redirect(redirect_policy)
            .timeout(Duration::from_secs(45))
            .user_agent(USER_AGENT)
            .build()
            .map_err(|e| {
                Ao3UploadError::Network(format!("Could not initialize AO3 HTTPS client: {}", e))
            })?;

        Ok(Self { http })
    }

    async fn get_html(
        &self,
        cookie_header: &str,
        url_str: &str,
    ) -> Result<(u16, String, String), Ao3UploadError> {
        let parsed = Url::parse(url_str)
            .map_err(|_| Ao3UploadError::InvalidWorkUrl(format!("Invalid URL: {}", url_str)))?;
        if !is_ao3_https_url(&parsed) {
            return Err(Ao3UploadError::InvalidWorkUrl(
                "Refused request outside https://archiveofourown.org.".to_string(),
            ));
        }

        let resp = self
            .http
            .get(parsed)
            .header(COOKIE, cookie_header)
            .header(
                ACCEPT,
                "text/html,application/xhtml+xml,application/xml;q=0.9,*/*;q=0.8",
            )
            .header(ACCEPT_LANGUAGE, "en-US,en;q=0.9")
            .header(REFERER, format!("{}/", AO3_ORIGIN))
            .send()
            .await
            .map_err(|e| Ao3UploadError::Network(format!("Failed to reach AO3: {}", e)))?;

        let status = resp.status().as_u16();
        let headers = resp.headers().clone();
        let final_url = resp.url().to_string();
        let body = resp
            .text()
            .await
            .map_err(|e| Ao3UploadError::Network(format!("Failed reading AO3 response: {}", e)))?;

        classify_http_response(status, &headers, &final_url, &body)?;
        Ok((status, final_url, body))
    }

    pub async fn verify_session_with_cookie_header(
        &self,
        cookie_header: &str,
    ) -> Result<String, Ao3UploadError> {
        let (_status, _final_url, body) = self
            .get_html(cookie_header, &format!("{}/", AO3_ORIGIN))
            .await?;
        parse_logged_in_user(&body).ok_or_else(|| {
            Ao3UploadError::SessionExpired(
                "AO3 returned a signed-out page. Open the AO3 Sign-In Browser, sign in, and capture your session again.".to_string(),
            )
        })
    }

    pub async fn verify_session(&self, store: &Ao3CookieStore) -> Result<String, Ao3UploadError> {
        let cookie_header = store.cookie_header_for_ao3()?;
        let username = self.verify_session_with_cookie_header(&cookie_header).await?;
        store.update_verified_identity(username.clone(), Vec::new())?;
        Ok(username)
    }

    pub async fn inspect_work_with_cookie_header(
        &self,
        cookie_header: &str,
        work_id: u64,
    ) -> Result<(String, Ao3RemoteWorkSnapshot), Ao3UploadError> {
        let work_url = format!("{}/works/{}", AO3_ORIGIN, work_id);
        let nav_url = format!("{}/works/{}/navigate", AO3_ORIGIN, work_id);
        let edit_url = format!("{}/works/{}/edit", AO3_ORIGIN, work_id);

        let (_w_status, _w_url, work_html) = self.get_html(cookie_header, &work_url).await?;
        let username = parse_logged_in_user(&work_html).ok_or_else(|| {
            Ao3UploadError::SessionExpired(
                "Session is no longer signed in on AO3. Please sign in again via the built-in browser.".to_string(),
            )
        })?;

        let (_n_status, _n_url, nav_html) = self.get_html(cookie_header, &nav_url).await?;
        let edit_html = match self.get_html(cookie_header, &edit_url).await {
            Ok((200, _, body)) => Some(body),
            Ok(_) => None,
            Err(err) if err.is_cloudflare() => return Err(err),
            Err(Ao3UploadError::RateLimited { retry_after_secs, .. }) => {
                return Err(Ao3UploadError::RateLimited {
                    retry_after_secs,
                    message: "AO3 rate-limited the work edit inspection request. Wait briefly and retry.".to_string(),
                })
            }
            Err(_) => None,
        };

        let snapshot = parse_work_snapshot(work_id, &work_html, &nav_html, edit_html.as_deref());
        Ok((username, snapshot))
    }

    pub async fn inspect_work(
        &self,
        store: &Ao3CookieStore,
        work_id: u64,
    ) -> Result<(String, Ao3RemoteWorkSnapshot), Ao3UploadError> {
        let cookie_header = store.cookie_header_for_ao3()?;
        let (username, snapshot) = self
            .inspect_work_with_cookie_header(&cookie_header, work_id)
            .await?;
        let _ = store.update_verified_identity(
            username.clone(),
            snapshot
                .authors
                .iter()
                .filter(|a| a.username.eq_ignore_ascii_case(&username))
                .map(|a| a.pseud.clone())
                .collect(),
        );
        Ok((username, snapshot))
    }

    pub async fn upload_new_chapter_with_cookie_header(
        &self,
        cookie_header: &str,
        work_id: u64,
        chapter_title: &str,
        chapter_html: &str,
        position: usize,
        as_draft: bool,
    ) -> Result<Ao3SubmissionOutcome, Ao3UploadError> {
        let new_ch_url = format!("{}/works/{}/chapters/new", AO3_ORIGIN, work_id);
        let (_s, _u, form_html) = self.get_html(cookie_header, &new_ch_url).await?;

        if parse_logged_in_user(&form_html).is_none() {
            return Err(Ao3UploadError::SessionExpired(
                "AO3 session expired before opening the Add Chapter form.".to_string(),
            ));
        }

        let form = parse_chapter_form(&form_html).ok_or_else(|| {
            Ao3UploadError::SubmissionRejected {
                errors: Vec::new(),
                message: "Could not locate AO3's Add Chapter form or CSRF authenticity_token.".to_string(),
            }
        })?;

        if as_draft && !form.has_save_draft_button {
            return Err(Ao3UploadError::SubmissionRejected {
                errors: Vec::new(),
                message: "AO3 did not expose a Save Draft button on this chapter form.".to_string(),
            });
        }
        if !as_draft && !form.has_post_button {
            return Err(Ao3UploadError::SubmissionRejected {
                errors: Vec::new(),
                message: "AO3 did not expose a Post button on this chapter form.".to_string(),
            });
        }

        let action_url = if form.action.starts_with('/') {
            format!("{}{}", AO3_ORIGIN, form.action)
        } else {
            form.action.clone()
        };
        let parsed_action = Url::parse(&action_url).map_err(|_| {
            Ao3UploadError::InvalidWorkUrl("AO3 form action URL was invalid.".to_string())
        })?;
        if !is_ao3_https_url(&parsed_action) {
            return Err(Ao3UploadError::InvalidWorkUrl(
                "Refused form submission outside https://archiveofourown.org.".to_string(),
            ));
        }

        let mut fields: Vec<(String, String)> = vec![
            ("authenticity_token".into(), form.authenticity_token),
            ("chapter[title]".into(), chapter_title.trim().to_string()),
            ("chapter[position]".into(), position.to_string()),
            ("chapter[wip_length]".into(), form.wip_length),
            ("chapter[published_at(3i)]".into(), form.published_day),
            ("chapter[published_at(2i)]".into(), form.published_month),
            ("chapter[published_at(1i)]".into(), form.published_year),
            ("chapter[summary]".into(), form.summary),
            ("chapter[notes]".into(), form.notes),
            ("chapter[endnotes]".into(), form.endnotes),
            ("chapter[content]".into(), chapter_html.to_string()),
        ];
        if form.author_ids.is_empty() {
            fields.push(("chapter[author_attributes][ids][]".into(), String::new()));
        } else {
            for aid in &form.author_ids {
                fields.push(("chapter[author_attributes][ids][]".into(), aid.clone()));
            }
        }
        if as_draft {
            fields.push(("save_button".into(), "Save Draft".into()));
        } else {
            fields.push(("post_without_preview_button".into(), "Post".into()));
        }

        let resp = self
            .http
            .post(parsed_action)
            .header(COOKIE, cookie_header)
            .header(ORIGIN, AO3_ORIGIN)
            .header(REFERER, &new_ch_url)
            .header(
                ACCEPT,
                "text/html,application/xhtml+xml,application/xml;q=0.9,*/*;q=0.8",
            )
            .form(&fields)
            .send()
            .await
            .map_err(|e| Ao3UploadError::Network(format!("Failed uploading chapter to AO3: {}", e)))?;

        let status = resp.status().as_u16();
        let headers = resp.headers().clone();
        let final_url = resp.url().to_string();
        let body = resp
            .text()
            .await
            .map_err(|e| Ao3UploadError::Network(format!("Failed reading AO3 upload response: {}", e)))?;

        classify_http_response(status, &headers, &final_url, &body)?;
        let outcome = parse_submission_outcome(status, &final_url, &body, as_draft);
        if !outcome.success {
            return Err(Ao3UploadError::SubmissionRejected {
                errors: outcome.errors.clone(),
                message: if outcome.errors.is_empty() {
                    format!("AO3 did not confirm chapter upload (HTTP {}).", status)
                } else {
                    format!("AO3 rejected chapter upload: {}", outcome.errors.join("; "))
                },
            });
        }
        Ok(outcome)
    }

    pub async fn upload_new_chapter(
        &self,
        store: &Ao3CookieStore,
        work_id: u64,
        chapter_title: &str,
        chapter_html: &str,
        position: usize,
        as_draft: bool,
    ) -> Result<Ao3SubmissionOutcome, Ao3UploadError> {
        let cookie_header = store.cookie_header_for_ao3()?;
        self.upload_new_chapter_with_cookie_header(
            &cookie_header,
            work_id,
            chapter_title,
            chapter_html,
            position,
            as_draft,
        )
        .await
    }

    pub async fn update_existing_chapter_with_cookie_header(
        &self,
        cookie_header: &str,
        work_id: u64,
        chapter_id: u64,
        chapter_title: &str,
        chapter_html: &str,
    ) -> Result<Ao3SubmissionOutcome, Ao3UploadError> {
        let edit_ch_url = format!(
            "{}/works/{}/chapters/{}/edit",
            AO3_ORIGIN, work_id, chapter_id
        );
        let (_s, _u, form_html) = self.get_html(cookie_header, &edit_ch_url).await?;

        if parse_logged_in_user(&form_html).is_none() {
            return Err(Ao3UploadError::SessionExpired(
                "AO3 session expired before opening the Edit Chapter form.".to_string(),
            ));
        }

        let form = parse_chapter_form(&form_html).ok_or_else(|| {
            Ao3UploadError::SubmissionRejected {
                errors: Vec::new(),
                message: "Could not locate AO3's Edit Chapter form or CSRF authenticity_token.".to_string(),
            }
        })?;
        if !form.has_update_button {
            return Err(Ao3UploadError::SubmissionRejected {
                errors: Vec::new(),
                message: "AO3 did not expose an Update button on this chapter edit form.".to_string(),
            });
        }

        let action_url = if form.action.starts_with('/') {
            format!("{}{}", AO3_ORIGIN, form.action)
        } else {
            form.action.clone()
        };
        let parsed_action = Url::parse(&action_url).map_err(|_| {
            Ao3UploadError::InvalidWorkUrl("AO3 edit form action URL was invalid.".to_string())
        })?;
        if !is_ao3_https_url(&parsed_action) {
            return Err(Ao3UploadError::InvalidWorkUrl(
                "Refused edit submission outside https://archiveofourown.org.".to_string(),
            ));
        }

        let mut fields: Vec<(String, String)> = vec![
            (
                "_method".into(),
                form.method_override.unwrap_or_else(|| "patch".into()),
            ),
            ("authenticity_token".into(), form.authenticity_token),
            ("chapter[title]".into(), chapter_title.trim().to_string()),
            ("chapter[position]".into(), form.position),
            ("chapter[wip_length]".into(), form.wip_length),
            ("chapter[published_at(3i)]".into(), form.published_day),
            ("chapter[published_at(2i)]".into(), form.published_month),
            ("chapter[published_at(1i)]".into(), form.published_year),
            ("chapter[summary]".into(), form.summary),
            ("chapter[notes]".into(), form.notes),
            ("chapter[endnotes]".into(), form.endnotes),
            ("chapter[content]".into(), chapter_html.to_string()),
            ("update_button".into(), "Update".into()),
        ];
        if form.author_ids.is_empty() {
            fields.push(("chapter[author_attributes][ids][]".into(), String::new()));
        } else {
            for aid in &form.author_ids {
                fields.push(("chapter[author_attributes][ids][]".into(), aid.clone()));
            }
        }

        let resp = self
            .http
            .post(parsed_action)
            .header(COOKIE, cookie_header)
            .header(ORIGIN, AO3_ORIGIN)
            .header(REFERER, &edit_ch_url)
            .header(
                ACCEPT,
                "text/html,application/xhtml+xml,application/xml;q=0.9,*/*;q=0.8",
            )
            .form(&fields)
            .send()
            .await
            .map_err(|e| Ao3UploadError::Network(format!("Failed updating chapter on AO3: {}", e)))?;

        let status = resp.status().as_u16();
        let headers = resp.headers().clone();
        let final_url = resp.url().to_string();
        let body = resp
            .text()
            .await
            .map_err(|e| Ao3UploadError::Network(format!("Failed reading AO3 update response: {}", e)))?;

        classify_http_response(status, &headers, &final_url, &body)?;
        let outcome = parse_submission_outcome(status, &final_url, &body, false);
        if !outcome.success {
            return Err(Ao3UploadError::SubmissionRejected {
                errors: outcome.errors.clone(),
                message: if outcome.errors.is_empty() {
                    format!("AO3 did not confirm chapter update (HTTP {}).", status)
                } else {
                    format!("AO3 rejected chapter update: {}", outcome.errors.join("; "))
                },
            });
        }
        Ok(outcome)
    }

    pub async fn update_existing_chapter(
        &self,
        store: &Ao3CookieStore,
        work_id: u64,
        chapter_id: u64,
        chapter_title: &str,
        chapter_html: &str,
    ) -> Result<Ao3SubmissionOutcome, Ao3UploadError> {
        let cookie_header = store.cookie_header_for_ao3()?;
        self.update_existing_chapter_with_cookie_header(
            &cookie_header,
            work_id,
            chapter_id,
            chapter_title,
            chapter_html,
        )
        .await
    }
}
