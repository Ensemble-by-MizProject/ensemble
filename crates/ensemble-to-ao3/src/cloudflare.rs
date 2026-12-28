use crate::error::Ao3UploadError;
use reqwest::header::HeaderMap;

fn header_str<'a>(headers: &'a HeaderMap, name: &str) -> Option<&'a str> {
    headers
        .get(name)
        .and_then(|v| v.to_str().ok())
        .map(str::trim)
        .filter(|s| !s.is_empty())
}

fn parse_retry_after(headers: &HeaderMap) -> Option<u64> {
    header_str(headers, "retry-after").and_then(|v| v.parse::<u64>().ok())
}

/// Distinguishes Cloudflare challenges/blocks, AO3 rate limits, maintenance, and expired
/// sessions from normal AO3 pages. Note that live AO3 always sends `server: cloudflare`
/// and `cf-ray` on healthy responses, so those headers alone never indicate a block.
pub fn classify_http_response(
    status: u16,
    headers: &HeaderMap,
    final_url: &str,
    body: &str,
) -> Result<(), Ao3UploadError> {
    let cf_ray = header_str(headers, "cf-ray").map(ToOwned::to_owned);
    let cf_mitigated = header_str(headers, "cf-mitigated")
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default();
    let lower = body.to_ascii_lowercase();
    let url_lower = final_url.to_ascii_lowercase();

    // 1. Explicit Cloudflare challenge header or Turnstile/JS challenge interstitial.
    let has_challenge_marker = cf_mitigated.contains("challenge")
        || lower.contains("__cf_chl_opt")
        || lower.contains("/cdn-cgi/challenge-platform/")
        || (lower.contains("just a moment...") && lower.contains("cloudflare"))
        || lower.contains("checking your browser before accessing")
        || (lower.contains("cf-turnstile") && lower.contains("verify you are human"))
        || lower.contains("enable javascript and cookies to continue");

    if has_challenge_marker {
        let ray_note = cf_ray
            .as_deref()
            .map(|r| format!(" (Ray ID: {})", r))
            .unwrap_or_default();
        return Err(Ao3UploadError::CloudflareChallenge {
            cf_ray,
            status,
            message: format!(
                "Cloudflare requested a browser verification check instead of returning AO3{}. This is not a broken upload or wrong password. Open the built-in AO3 Sign-In Browser, finish the check, capture your session again, and retry.",
                ray_note
            ),
        });
    }

    // 2. Hard Cloudflare WAF / Error 1020 / Attention Required block.
    let has_block_marker = lower.contains("error code: 1020")
        || lower.contains("sorry, you have been blocked")
        || (lower.contains("attention required!") && lower.contains("cloudflare"))
        || lower.contains("you are unable to access archiveofourown.org")
        || lower.contains("cf-error-details");

    if has_block_marker {
        let ray_note = cf_ray
            .as_deref()
            .map(|r| format!(" (Ray ID: {})", r))
            .unwrap_or_default();
        return Err(Ao3UploadError::CloudflareBlocked {
            cf_ray,
            status,
            message: format!(
                "Cloudflare blocked this automated request before it reached AO3{}. This is a Cloudflare network block rather than an AO3 rejection. Try again later or from the built-in AO3 browser.",
                ray_note
            ),
        });
    }

    // 3. AO3 HTTP 429 rate limiting ("Retry later").
    if status == 429 || (lower.contains("retry later") && lower.contains("archive")) {
        let retry_after_secs = parse_retry_after(headers);
        let wait_note = retry_after_secs
            .map(|s| format!(" Wait about {} seconds before retrying.", s))
            .unwrap_or_else(|| " Wait a few minutes before retrying.".to_string());
        return Err(Ao3UploadError::RateLimited {
            retry_after_secs,
            message: format!(
                "AO3 rate-limited this request (Retry later / HTTP {}).{}",
                status, wait_note
            ),
        });
    }

    // 4. AO3 scheduled maintenance / upstream outage.
    if status == 503
        || (status >= 500
            && (lower.contains("down for maintenance")
                || lower.contains("archive of our own")
                || lower.contains("error 502")
                || lower.contains("bad gateway")))
    {
        return Err(Ao3UploadError::Ao3Maintenance {
            status,
            message: format!(
                "AO3 appears temporarily unavailable or under maintenance (HTTP {}). Your local manuscript was not modified.",
                status
            ),
        });
    }

    // 5. Redirected to login or rejected cookie jar.
    if url_lower.contains("/users/login")
        || body.contains("Lost Cookie Home")
        || (lower.contains("sorry, you don't have permission to access")
            && lower.contains("please log in"))
    {
        return Err(Ao3UploadError::SessionExpired(
            "Your AO3 direct-upload session expired or was signed out. Open the AO3 Sign-In Browser, sign in again, and re-capture your session.".to_string(),
        ));
    }

    if status == 403 {
        return Err(Ao3UploadError::CloudflareBlocked {
            cf_ray,
            status,
            message: "Access was forbidden (HTTP 403). If Cloudflare is filtering requests, refresh your session in the built-in AO3 browser; otherwise verify this account owns the work.".to_string(),
        });
    }

    if status >= 500 {
        return Err(Ao3UploadError::Ao3Maintenance {
            status,
            message: format!(
                "AO3 returned a server error (HTTP {}). Wait briefly and try again.",
                status
            ),
        });
    }

    Ok(())
}
