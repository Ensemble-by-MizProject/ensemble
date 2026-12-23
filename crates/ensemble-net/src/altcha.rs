use base64::engine::general_purpose::STANDARD as BASE64_STANDARD;
use base64::Engine;
use reqwest::Client;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use url::Url;

pub const MAX_ALTCHA_NUMBER: u64 = 500_000;

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct AltchaChallenge {
    pub algorithm: String,
    pub challenge: String,
    pub maxnumber: u64,
    pub salt: String,
    pub signature: String,
}

#[derive(Debug, Clone, Serialize)]
struct AltchaSolution<'a> {
    algorithm: &'a str,
    challenge: &'a str,
    number: u64,
    salt: &'a str,
    signature: &'a str,
}

fn sha256_hex(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    let digest = hasher.finalize();
    let mut out = String::with_capacity(digest.len() * 2);
    for b in digest {
        use std::fmt::Write;
        let _ = write!(&mut out, "{:02x}", b);
    }
    out
}

pub fn solve_altcha_challenge(challenge: &AltchaChallenge) -> Result<String, String> {
    if challenge.algorithm != "SHA-256" {
        return Err(format!(
            "Unsupported ALTCHA algorithm: {}",
            challenge.algorithm
        ));
    }
    if challenge.maxnumber > MAX_ALTCHA_NUMBER {
        return Err("ALTCHA challenge difficulty exceeds safe limit.".to_string());
    }

    let target = challenge.challenge.trim().to_ascii_lowercase();
    for number in 0..=challenge.maxnumber {
        let candidate = format!("{}{}", challenge.salt, number);
        if sha256_hex(candidate.as_bytes()) == target {
            let solution = AltchaSolution {
                algorithm: &challenge.algorithm,
                challenge: &target,
                number,
                salt: &challenge.salt,
                signature: &challenge.signature,
            };
            let json = serde_json::to_vec(&solution)
                .map_err(|e| format!("Failed serializing ALTCHA solution: {}", e))?;
            return Ok(BASE64_STANDARD.encode(json));
        }
    }

    Err("Could not solve ALTCHA proof-of-work challenge.".to_string())
}

pub async fn fetch_and_solve_altcha(
    client: &Client,
    base_url: &Url,
    mode: &str,
) -> Result<String, String> {
    let clean_mode = if mode == "interactive" {
        "interactive"
    } else {
        "silent"
    };
    let mut endpoint = base_url
        .join("/api/altcha/challenge")
        .map_err(|e| format!("Invalid ALTCHA endpoint URL: {}", e))?;
    endpoint.query_pairs_mut().append_pair("mode", clean_mode);

    let resp = client
        .get(endpoint)
        .send()
        .await
        .map_err(|e| format!("Failed requesting ALTCHA challenge: {}", e))?;

    if !resp.status().is_success() {
        return Err(format!(
            "Portal ALTCHA challenge endpoint returned HTTP {}.",
            resp.status().as_u16()
        ));
    }

    let challenge = resp
        .json::<AltchaChallenge>()
        .await
        .map_err(|e| format!("Invalid ALTCHA challenge JSON: {}", e))?;

    tokio::task::spawn_blocking(move || solve_altcha_challenge(&challenge))
        .await
        .map_err(|e| format!("ALTCHA solver task failed: {}", e))?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn solves_valid_sha256_challenge() {
        let salt = "abcdef123456?expires=9999999999";
        let secret_number = 42u64;
        let challenge_hex = sha256_hex(format!("{}{}", salt, secret_number).as_bytes());
        let challenge = AltchaChallenge {
            algorithm: "SHA-256".to_string(),
            challenge: challenge_hex.clone(),
            maxnumber: 100,
            salt: salt.to_string(),
            signature: "sig".to_string(),
        };

        let encoded = solve_altcha_challenge(&challenge).expect("should solve challenge");
        let decoded = BASE64_STANDARD.decode(encoded).expect("valid base64");
        let val: serde_json::Value = serde_json::from_slice(&decoded).expect("valid json");
        assert_eq!(val["number"], 42);
        assert_eq!(val["challenge"], challenge_hex);
    }

    #[test]
    fn rejects_excessive_maxnumber() {
        let challenge = AltchaChallenge {
            algorithm: "SHA-256".to_string(),
            challenge: "00".repeat(32),
            maxnumber: MAX_ALTCHA_NUMBER + 1,
            salt: "salt".to_string(),
            signature: "sig".to_string(),
        };
        assert!(solve_altcha_challenge(&challenge).is_err());
    }
}
