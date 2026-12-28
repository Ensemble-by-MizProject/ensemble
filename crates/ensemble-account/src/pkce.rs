use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use rand::RngCore;
use sha2::{Digest, Sha256};
use std::time::Duration;
use subtle::ConstantTimeEq;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use url::Url;

use crate::AccountError;

#[derive(Debug, Clone)]
pub struct PkceBundle {
    pub code_verifier: String,
    pub code_challenge: String,
    pub state: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OAuthCallbackResult {
    pub code: String,
    pub state: String,
}

pub fn compute_s256_challenge(code_verifier: &str) -> String {
    let digest = Sha256::digest(code_verifier.as_bytes());
    URL_SAFE_NO_PAD.encode(digest)
}

pub fn generate_pkce_bundle() -> PkceBundle {
    let mut verifier_bytes = [0u8; 64];
    let mut state_bytes = [0u8; 16];
    rand::thread_rng().fill_bytes(&mut verifier_bytes);
    rand::thread_rng().fill_bytes(&mut state_bytes);

    let code_verifier = URL_SAFE_NO_PAD.encode(verifier_bytes);
    let code_challenge = compute_s256_challenge(&code_verifier);
    let mut state = String::with_capacity(state_bytes.len() * 2);
    for b in state_bytes {
        use std::fmt::Write;
        let _ = write!(state, "{:02x}", b);
    }

    PkceBundle {
        code_verifier,
        code_challenge,
        state,
    }
}

pub fn parse_oauth_callback_request(
    http_request_head: &str,
    expected_state: &str,
) -> Result<OAuthCallbackResult, AccountError> {
    let first_line = http_request_head
        .lines()
        .next()
        .ok_or_else(|| AccountError::OAuth("Empty loopback callback request.".to_string()))?;
    let mut parts = first_line.split_whitespace();
    let method = parts.next().unwrap_or_default();
    let target = parts.next().unwrap_or_default();
    if method != "GET" {
        return Err(AccountError::OAuth(
            "Unexpected HTTP method on OAuth callback.".to_string(),
        ));
    }

    let parsed = Url::parse(&format!("http://127.0.0.1{}", target))
        .map_err(|e| AccountError::OAuth(format!("Invalid callback request URL: {}", e)))?;
    if parsed.path() != "/auth/callback" {
        return Err(AccountError::OAuth(
            "Unexpected callback path received.".to_string(),
        ));
    }

    let mut code: Option<String> = None;
    let mut state: Option<String> = None;
    let mut error: Option<String> = None;
    for (k, v) in parsed.query_pairs() {
        match k.as_ref() {
            "code" => code = Some(v.into_owned()),
            "state" => state = Some(v.into_owned()),
            "error" => error = Some(v.into_owned()),
            _ => {}
        }
    }

    if let Some(err_code) = error {
        return Err(AccountError::OAuth(format!(
            "Authorization was canceled or denied ({}).",
            err_code
        )));
    }

    let received_state = state
        .ok_or_else(|| AccountError::OAuth("Callback missing OAuth state parameter.".to_string()))?;
    let state_matches: bool = received_state
        .as_bytes()
        .ct_eq(expected_state.as_bytes())
        .into();
    if !state_matches {
        return Err(AccountError::OAuth(
            "OAuth state mismatch. Please retry sign-in.".to_string(),
        ));
    }

    let raw_code = code
        .filter(|c| !c.trim().is_empty())
        .ok_or_else(|| AccountError::OAuth("Callback missing authorization code.".to_string()))?;

    Ok(OAuthCallbackResult {
        code: raw_code,
        state: received_state,
    })
}

pub struct LoopbackOAuthListener {
    listener: TcpListener,
    redirect_uri: String,
}

impl LoopbackOAuthListener {
    pub async fn bind() -> Result<Self, AccountError> {
        let listener = TcpListener::bind("127.0.0.1:0")
            .await
            .map_err(|e| AccountError::OAuth(format!("Could not bind loopback listener: {}", e)))?;
        let port = listener
            .local_addr()
            .map_err(|e| AccountError::OAuth(format!("Could not read loopback port: {}", e)))?
            .port();
        Ok(Self {
            listener,
            redirect_uri: format!("http://127.0.0.1:{}/auth/callback", port),
        })
    }

    pub fn redirect_uri(&self) -> &str {
        &self.redirect_uri
    }

    pub async fn wait_for_callback(
        self,
        expected_state: &str,
        timeout: Duration,
    ) -> Result<OAuthCallbackResult, AccountError> {
        let deadline = tokio::time::Instant::now() + timeout;

        loop {
            let remaining = deadline.saturating_duration_since(tokio::time::Instant::now());
            if remaining.is_zero() {
                return Err(AccountError::OAuth(
                    "Timed out waiting for MizProject Account sign-in in browser.".to_string(),
                ));
            }

            let accept_res = tokio::time::timeout(remaining, self.listener.accept())
                .await
                .map_err(|_| {
                    AccountError::OAuth(
                        "Timed out waiting for MizProject Account sign-in in browser.".to_string(),
                    )
                })?
                .map_err(|e| AccountError::OAuth(format!("Loopback accept failed: {}", e)))?;

            let (mut stream, _) = accept_res;
            let mut buf = [0u8; 4096];
            let read_res = tokio::time::timeout(Duration::from_secs(5), stream.read(&mut buf)).await;
            let Ok(Ok(n)) = read_res else {
                continue;
            };
            if n == 0 {
                continue;
            }
            let head = String::from_utf8_lossy(&buf[..n]);
            // Ignore browser favicon requests so they do not abort the real callback.
            if head.starts_with("GET /favicon") {
                let _ = stream
                    .write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
                    .await;
                continue;
            }

            match parse_oauth_callback_request(&head, expected_state) {
                Ok(result) => {
                    let body = "<!doctype html><html lang=\"en\"><head><meta charset=\"utf-8\"><title>MizProject Account Connected</title><style>body{font-family:system-ui,sans-serif;background:#141213;color:#efeae6;display:flex;align-items:center;justify-content:center;min-height:100vh;margin:0}main{max-width:460px;padding:28px;border:1px solid #363032;border-radius:12px;background:#1e1b1c}h1{font-size:20px;margin:0 0 8px}p{font-size:14px;line-height:1.5;color:#b5aca7;margin:0}</style></head><body><main><h1>MizProject Account connected</h1><p>You can close this browser tab and return to Ensemble Desktop.</p></main></body></html>";
                    let resp = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                        body.len(),
                        body
                    );
                    let _ = stream.write_all(resp.as_bytes()).await;
                    let _ = stream.shutdown().await;
                    return Ok(result);
                }
                Err(err) => {
                    let body = "<!doctype html><html lang=\"en\"><head><meta charset=\"utf-8\"><title>Authorization Stopped</title><style>body{font-family:system-ui,sans-serif;background:#141213;color:#efeae6;display:flex;align-items:center;justify-content:center;min-height:100vh;margin:0}main{max-width:460px;padding:28px;border:1px solid #363032;border-radius:12px;background:#1e1b1c}h1{font-size:20px;margin:0 0 8px}p{font-size:14px;line-height:1.5;color:#b5aca7;margin:0}</style></head><body><main><h1>Authorization not completed</h1><p>Return to Ensemble Desktop and try signing in again.</p></main></body></html>";
                    let resp = format!(
                        "HTTP/1.1 400 Bad Request\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                        body.len(),
                        body
                    );
                    let _ = stream.write_all(resp.as_bytes()).await;
                    let _ = stream.shutdown().await;
                    return Err(err);
                }
            }
        }
    }
}
