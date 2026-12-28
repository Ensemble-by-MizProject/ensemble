use crate::parser::Ao3Parser;
use std::time::{Duration, Instant};

#[derive(Debug, Clone)]
pub struct Ao3Session {
    username: String,
    raw_cookie_header: String,
    last_request_time: Option<Instant>,
}

impl Default for Ao3Session {
    fn default() -> Self {
        Self::new()
    }
}

impl Ao3Session {
    pub const READ_COOLDOWN_SECS: u64 = 10;
    pub const WRITE_COOLDOWN_SECS: u64 = 60;

    pub fn new() -> Self {
        Self {
            username: String::new(),
            raw_cookie_header: String::new(),
            last_request_time: None,
        }
    }

    pub fn is_authenticated(&self) -> bool {
        !self.username.is_empty() && !self.raw_cookie_header.is_empty()
    }

    pub fn username(&self) -> &str {
        &self.username
    }

    pub fn raw_cookie_header(&self) -> &str {
        &self.raw_cookie_header
    }

    pub fn set_cookie_from_string(&mut self, raw_cookie: &str) {
        let trimmed = raw_cookie.trim();
        if trimmed.contains('=') {
            self.raw_cookie_header = trimmed.to_string();
        } else if !trimmed.is_empty() {
            self.raw_cookie_header = format!("_otwarchive_session={}", trimmed);
        } else {
            self.raw_cookie_header.clear();
        }
    }

    pub fn verify_and_set_cookie(
        &mut self,
        raw_input: &str,
        provided_user: &str,
    ) -> Result<String, String> {
        let cleaned = raw_input.trim();
        if cleaned.is_empty() {
            return Err("Cookie string cannot be empty.".to_string());
        }

        self.set_cookie_from_string(cleaned);

        let html = self.authenticated_get("https://archiveofourown.org/")?;
        let html_str = String::from_utf8_lossy(&html);
        if html_str.contains("Lost Cookie Home") {
            return Err(
                "AO3 rejected session cookie (Lost Cookie Home). Please log in to AO3 in your browser and copy your fresh _otwarchive_session value.".to_string(),
            );
        }

        let user = Ao3Parser::parse_username(&html);
        if !user.is_empty() {
            if !provided_user.trim().is_empty() && !provided_user.trim().eq_ignore_ascii_case(&user)
            {
                return Err(format!(
                    "Cookie belongs to '{}', but username '{}' was entered.",
                    user,
                    provided_user.trim()
                ));
            }
            self.username = user.clone();
            Ok(user)
        } else {
            Err("Connected to AO3, but could not detect logged-in username. Please check cookie validity.".to_string())
        }
    }

    pub fn remaining_cooldown_secs(&self, is_write_action: bool) -> u64 {
        let Some(last) = self.last_request_time else {
            return 0;
        };
        let cooldown = if is_write_action {
            Self::WRITE_COOLDOWN_SECS
        } else {
            Self::READ_COOLDOWN_SECS
        };
        let elapsed = last.elapsed().as_secs();
        cooldown.saturating_sub(elapsed)
    }

    pub fn authenticated_get(&mut self, url: &str) -> Result<Vec<u8>, String> {
        self.last_request_time = Some(Instant::now());

        let client = reqwest::blocking::Client::builder()
            .timeout(Duration::from_secs(90))
            .user_agent(
                "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/120.0.0.0 Safari/537.36 Ensemble/1.3.0",
            )
            .build()
            .map_err(|e| format!("Failed to initialize HTTP client: {}", e))?;

        let mut req = client
            .get(url)
            .header(
                reqwest::header::ACCEPT,
                "text/html,application/xhtml+xml,application/xml;q=0.9,*/*;q=0.8",
            )
            .header(reqwest::header::ACCEPT_LANGUAGE, "en-US,en;q=0.9")
            .header(reqwest::header::ACCEPT_ENCODING, "identity");

        if !self.raw_cookie_header.is_empty() {
            req = req.header(reqwest::header::COOKIE, &self.raw_cookie_header);
        }

        let resp = req.send().map_err(|e| {
            if e.is_timeout() {
                "AO3 did not answer within 90s. It is likely throttling automated requests; try again later.".to_string()
            } else {
                format!("Failed to connect to AO3: {}", e)
            }
        })?;
        let status = resp.status().as_u16();
        let final_url = resp.url().to_string();
        let bytes = resp
            .bytes()
            .map_err(|e| format!("Failed reading AO3 response: {}", e))?
            .to_vec();
        Self::classify_response(status, &final_url, &bytes)?;
        Ok(bytes)
    }

    /// AO3 and Cloudflare report throttling and login walls as ordinary HTML pages,
    /// which parse as "zero works". Turn them into explicit errors instead.
    fn classify_response(status: u16, final_url: &str, body: &[u8]) -> Result<(), String> {
        let text = String::from_utf8_lossy(body).to_lowercase();
        if text.contains("our systems think you may be a robot") {
            return Err("AO3 is throttling this client as a suspected bot (HTTP 429). Sign in through the in-app browser window instead of pasting cookies, or try again later.".to_string());
        }
        if status == 429 {
            return Err("AO3 rate limit hit (HTTP 429). Wait a few minutes and retry.".to_string());
        }
        if text.contains("just a moment") || text.contains("cf-chl") {
            return Err("Cloudflare challenge blocked the request. The cf_clearance cookie must come from the same browser and network as this app's User-Agent.".to_string());
        }
        if text.contains("responding too slowly") || matches!(status, 500 | 502 | 503 | 504) {
            return Err(format!(
                "AO3 is overloaded (HTTP {}). Try again later.",
                status
            ));
        }
        if final_url.contains("/users/login") {
            return Err("AO3 redirected to the login page: the session cookie is expired or rejected.".to_string());
        }
        if status == 404 {
            return Err("AO3 returned 404. Check the username spelling.".to_string());
        }
        if status >= 400 {
            return Err(format!("AO3 returned HTTP {}.", status));
        }
        Ok(())
    }

    pub fn logout(&mut self) {
        self.raw_cookie_header.clear();
        self.username.clear();
    }
}
