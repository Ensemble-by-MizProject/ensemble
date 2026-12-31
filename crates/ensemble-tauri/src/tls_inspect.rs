use rustls::pki_types::ServerName;
use rustls::{ClientConfig, RootCertStore};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::sync::Arc;
use std::time::Duration;
use tokio::net::TcpStream;
use tokio_rustls::TlsConnector;
use url::Url;

const TLS_CONNECT_TIMEOUT: Duration = Duration::from_secs(8);

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SslCertificateInfoDto {
    pub host: String,
    pub port: u16,
    pub verified: bool,
    pub tls_version: String,
    pub cipher_suite: String,
    pub subject_cn: String,
    pub subject_org: String,
    pub issuer_cn: String,
    pub issuer_org: String,
    pub valid_from: String,
    pub valid_until: String,
    pub san_dns_names: Vec<String>,
    pub sha256_fingerprint: String,
    pub chain_length: usize,
    pub error: Option<String>,
}

impl SslCertificateInfoDto {
    fn failed(host: impl Into<String>, port: u16, error: impl Into<String>) -> Self {
        Self {
            host: host.into(),
            port,
            verified: false,
            tls_version: String::new(),
            cipher_suite: String::new(),
            subject_cn: String::new(),
            subject_org: String::new(),
            issuer_cn: String::new(),
            issuer_org: String::new(),
            valid_from: String::new(),
            valid_until: String::new(),
            san_dns_names: Vec::new(),
            sha256_fingerprint: String::new(),
            chain_length: 0,
            error: Some(error.into()),
        }
    }
}

#[derive(Debug, Default)]
struct ParsedCertFields {
    subject_cn: String,
    subject_org: String,
    issuer_cn: String,
    issuer_org: String,
    valid_from: String,
    valid_until: String,
    san_dns_names: Vec<String>,
}

#[derive(Debug, Clone, Copy)]
struct DerTlv<'a> {
    tag: u8,
    value: &'a [u8],
}

fn read_der_tlv(input: &[u8]) -> Option<(DerTlv<'_>, &[u8])> {
    let &tag = input.first()?;
    let &len_byte = input.get(1)?;
    let (len, header_len) = if (len_byte & 0x80) == 0 {
        (len_byte as usize, 2usize)
    } else {
        let count = (len_byte & 0x7f) as usize;
        if count == 0 || count > std::mem::size_of::<usize>() {
            return None;
        }
        let len_slice = input.get(2..2 + count)?;
        let mut acc = 0usize;
        for &b in len_slice {
            acc = acc.checked_shl(8)?.checked_add(b as usize)?;
        }
        (acc, 2 + count)
    };
    let end = header_len.checked_add(len)?;
    let value = input.get(header_len..end)?;
    let rest = input.get(end..)?;
    Some((DerTlv { tag, value }, rest))
}

fn parse_der_oid(bytes: &[u8]) -> Option<String> {
    let &first = bytes.first()?;
    let mut parts = Vec::with_capacity(bytes.len() + 1);
    if first < 40 {
        parts.push(0u64);
        parts.push(first as u64);
    } else if first < 80 {
        parts.push(1u64);
        parts.push((first - 40) as u64);
    } else {
        parts.push(2u64);
        parts.push((first - 80) as u64);
    }

    let mut idx = 1usize;
    while idx < bytes.len() {
        let mut val = 0u64;
        let mut found_end = false;
        while idx < bytes.len() {
            let b = bytes[idx];
            idx += 1;
            val = val.checked_shl(7)?.checked_add((b & 0x7f) as u64)?;
            if (b & 0x80) == 0 {
                found_end = true;
                break;
            }
        }
        if !found_end {
            return None;
        }
        parts.push(val);
    }

    let rendered: Vec<String> = parts.into_iter().map(|n| n.to_string()).collect();
    Some(rendered.join("."))
}

fn decode_der_string(tlv: DerTlv<'_>) -> String {
    match tlv.tag {
        0x1e => {
            // BMPString (UTF-16BE)
            let units: Vec<u16> = tlv
                .value
                .chunks_exact(2)
                .map(|c| u16::from_be_bytes([c[0], c[1]]))
                .collect();
            String::from_utf16_lossy(&units)
        }
        _ => String::from_utf8_lossy(tlv.value).into_owned(),
    }
}

fn parse_rdn_name(name_bytes: &[u8]) -> (String, String) {
    let mut cn = String::new();
    let mut org = String::new();
    let mut cursor = name_bytes;

    while !cursor.is_empty() {
        let Some((set_tlv, next_cursor)) = read_der_tlv(cursor) else {
            break;
        };
        cursor = next_cursor;
        if set_tlv.tag != 0x31 {
            continue;
        }

        let mut set_cursor = set_tlv.value;
        while !set_cursor.is_empty() {
            let Some((attr_seq, next_set)) = read_der_tlv(set_cursor) else {
                break;
            };
            set_cursor = next_set;
            if attr_seq.tag != 0x30 {
                continue;
            }
            let Some((oid_tlv, after_oid)) = read_der_tlv(attr_seq.value) else {
                continue;
            };
            if oid_tlv.tag != 0x06 {
                continue;
            }
            let Some((val_tlv, _)) = read_der_tlv(after_oid) else {
                continue;
            };
            let Some(oid) = parse_der_oid(oid_tlv.value) else {
                continue;
            };
            let text = decode_der_string(val_tlv);
            if oid == "2.5.4.3" && cn.is_empty() {
                cn = text;
            } else if oid == "2.5.4.10" && org.is_empty() {
                org = text;
            }
        }
    }

    (cn, org)
}

fn format_asn1_time(tlv: DerTlv<'_>) -> String {
    let raw = String::from_utf8_lossy(tlv.value);
    let s = raw.trim();
    match tlv.tag {
        0x17 if s.len() >= 12 => {
            // UTCTime: YYMMDDHHMMSSZ
            let yy: u32 = match s.get(0..2).and_then(|v| v.parse().ok()) {
                Some(v) => v,
                None => return s.to_string(),
            };
            let year = if yy >= 50 { 1900 + yy } else { 2000 + yy };
            format!(
                "{:04}-{}-{} {}:{}:{} UTC",
                year,
                &s[2..4],
                &s[4..6],
                &s[6..8],
                &s[8..10],
                &s[10..12]
            )
        }
        0x18 if s.len() >= 14 => {
            // GeneralizedTime: YYYYMMDDHHMMSSZ
            format!(
                "{}-{}-{} {}:{}:{} UTC",
                &s[0..4],
                &s[4..6],
                &s[6..8],
                &s[8..10],
                &s[10..12],
                &s[12..14]
            )
        }
        _ => s.to_string(),
    }
}

fn parse_san_extension(ext_value: &[u8]) -> Vec<String> {
    let mut names = Vec::new();
    let Some((gen_names_seq, _)) = read_der_tlv(ext_value) else {
        return names;
    };
    if gen_names_seq.tag != 0x30 {
        return names;
    }

    let mut cursor = gen_names_seq.value;
    while !cursor.is_empty() {
        let Some((entry, next)) = read_der_tlv(cursor) else {
            break;
        };
        cursor = next;
        // dNSName is context-specific implicit primitive tag [2] (0x82)
        if entry.tag == 0x82 {
            let dns = String::from_utf8_lossy(entry.value).into_owned();
            if !dns.is_empty() && !names.contains(&dns) {
                names.push(dns);
            }
        }
    }
    names
}

fn parse_extensions(ext_wrapper: &[u8]) -> Vec<String> {
    let Some((ext_seq, _)) = read_der_tlv(ext_wrapper) else {
        return Vec::new();
    };
    if ext_seq.tag != 0x30 {
        return Vec::new();
    }

    let mut cursor = ext_seq.value;
    while !cursor.is_empty() {
        let Some((ext_tlv, next)) = read_der_tlv(cursor) else {
            break;
        };
        cursor = next;
        if ext_tlv.tag != 0x30 {
            continue;
        }
        let Some((oid_tlv, after_oid)) = read_der_tlv(ext_tlv.value) else {
            continue;
        };
        if oid_tlv.tag != 0x06 {
            continue;
        }
        let Some(oid) = parse_der_oid(oid_tlv.value) else {
            continue;
        };
        if oid != "2.5.29.17" {
            continue;
        }
        // Optional critical boolean (0x01) followed by OCTET STRING (0x04)
        let Some((mut field_tlv, after_field)) = read_der_tlv(after_oid) else {
            continue;
        };
        if field_tlv.tag == 0x01 {
            let Some((next_tlv, _)) = read_der_tlv(after_field) else {
                continue;
            };
            field_tlv = next_tlv;
        }
        if field_tlv.tag == 0x04 {
            return parse_san_extension(field_tlv.value);
        }
    }
    Vec::new()
}

fn parse_leaf_certificate_der(der: &[u8]) -> ParsedCertFields {
    let mut out = ParsedCertFields::default();
    let Some((cert_seq, _)) = read_der_tlv(der) else {
        return out;
    };
    if cert_seq.tag != 0x30 {
        return out;
    }
    let Some((tbs_seq, _)) = read_der_tlv(cert_seq.value) else {
        return out;
    };
    if tbs_seq.tag != 0x30 {
        return out;
    }

    let mut cursor = tbs_seq.value;
    // Optional explicit [0] version tag (0xA0)
    if let Some((first, after_first)) = read_der_tlv(cursor) {
        if first.tag == 0xa0 {
            cursor = after_first;
        }
    }

    // Skip serialNumber and signature AlgorithmIdentifier
    let Some((_, after_serial)) = read_der_tlv(cursor) else {
        return out;
    };
    let Some((_, after_sig)) = read_der_tlv(after_serial) else {
        return out;
    };

    // issuer Name
    let Some((issuer_tlv, after_issuer)) = read_der_tlv(after_sig) else {
        return out;
    };
    let (issuer_cn, issuer_org) = parse_rdn_name(issuer_tlv.value);
    out.issuer_cn = issuer_cn;
    out.issuer_org = issuer_org;

    // validity SEQUENCE { notBefore, notAfter }
    let Some((validity_tlv, after_validity)) = read_der_tlv(after_issuer) else {
        return out;
    };
    if validity_tlv.tag == 0x30 {
        if let Some((not_before, rest_val)) = read_der_tlv(validity_tlv.value) {
            out.valid_from = format_asn1_time(not_before);
            if let Some((not_after, _)) = read_der_tlv(rest_val) {
                out.valid_until = format_asn1_time(not_after);
            }
        }
    }

    // subject Name
    let Some((subject_tlv, after_subject)) = read_der_tlv(after_validity) else {
        return out;
    };
    let (subject_cn, subject_org) = parse_rdn_name(subject_tlv.value);
    out.subject_cn = subject_cn;
    out.subject_org = subject_org;

    // Walk remaining TBSCertificate fields to find [3] extensions (0xA3)
    let mut ext_cursor = after_subject;
    while !ext_cursor.is_empty() {
        let Some((tlv, next)) = read_der_tlv(ext_cursor) else {
            break;
        };
        ext_cursor = next;
        if tlv.tag == 0xa3 {
            out.san_dns_names = parse_extensions(tlv.value);
            break;
        }
    }

    out
}

fn format_sha256_colon_hex(der: &[u8]) -> String {
    let digest = Sha256::digest(der);
    digest
        .iter()
        .map(|b| format!("{:02X}", b))
        .collect::<Vec<_>>()
        .join(":")
}

fn format_protocol_version(version: Option<rustls::ProtocolVersion>) -> String {
    match version {
        Some(rustls::ProtocolVersion::TLSv1_3) => "TLSv1.3".to_string(),
        Some(rustls::ProtocolVersion::TLSv1_2) => "TLSv1.2".to_string(),
        Some(other) => format!("{:?}", other),
        None => "Unknown".to_string(),
    }
}

pub async fn inspect_https_certificate(url_str: &str) -> SslCertificateInfoDto {
    let parsed = match Url::parse(url_str.trim()) {
        Ok(u) => u,
        Err(e) => {
            return SslCertificateInfoDto::failed("", 443, format!("Invalid URL: {}", e));
        }
    };

    if parsed.scheme() != "https" {
        let host = parsed.host_str().unwrap_or("").to_string();
        let port = parsed.port().unwrap_or(80);
        return SslCertificateInfoDto::failed(
            host,
            port,
            "Only HTTPS URLs support TLS certificate inspection.",
        );
    }

    let Some(host) = parsed.host_str().map(str::to_string) else {
        return SslCertificateInfoDto::failed("", 443, "URL does not include a host.");
    };
    let port = parsed.port().unwrap_or(443);

    let mut root_store = RootCertStore::empty();
    root_store.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());

    let provider = Arc::new(rustls::crypto::aws_lc_rs::default_provider());
    let config = match ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
    {
        Ok(builder) => builder
            .with_root_certificates(root_store)
            .with_no_client_auth(),
        Err(e) => {
            return SslCertificateInfoDto::failed(
                host,
                port,
                format!("Failed to initialize TLS client configuration: {}", e),
            );
        }
    };

    let server_name = match ServerName::try_from(host.clone()) {
        Ok(sn) => sn,
        Err(_) => {
            return SslCertificateInfoDto::failed(
                host,
                port,
                "Invalid DNS host name for TLS SNI.",
            );
        }
    };

    let connect_addr = format!("{}:{}", host, port);
    let tcp_stream = match tokio::time::timeout(TLS_CONNECT_TIMEOUT, TcpStream::connect(&connect_addr)).await {
        Ok(Ok(stream)) => stream,
        Ok(Err(e)) => {
            return SslCertificateInfoDto::failed(
                host,
                port,
                format!("TCP connection failed: {}", e),
            );
        }
        Err(_) => {
            return SslCertificateInfoDto::failed(host, port, "TLS connection timed out after 8s.");
        }
    };

    let connector = TlsConnector::from(Arc::new(config));
    let tls_stream = match tokio::time::timeout(
        TLS_CONNECT_TIMEOUT,
        connector.connect(server_name, tcp_stream),
    )
    .await
    {
        Ok(Ok(stream)) => stream,
        Ok(Err(e)) => {
            return SslCertificateInfoDto::failed(
                host,
                port,
                format!("TLS handshake or certificate verification failed: {}", e),
            );
        }
        Err(_) => {
            return SslCertificateInfoDto::failed(host, port, "TLS handshake timed out after 8s.");
        }
    };

    let (_, conn) = tls_stream.get_ref();
    let tls_version = format_protocol_version(conn.protocol_version());
    let cipher_suite = conn
        .negotiated_cipher_suite()
        .map(|s| format!("{:?}", s.suite()))
        .unwrap_or_else(|| "Unknown".to_string());

    let certs = conn.peer_certificates().unwrap_or(&[]);
    let chain_length = certs.len();
    let (fields, sha256_fingerprint) = match certs.first() {
        Some(leaf) => {
            let der = leaf.as_ref();
            (parse_leaf_certificate_der(der), format_sha256_colon_hex(der))
        }
        None => (ParsedCertFields::default(), String::new()),
    };

    SslCertificateInfoDto {
        host,
        port,
        verified: true,
        tls_version,
        cipher_suite,
        subject_cn: fields.subject_cn,
        subject_org: fields.subject_org,
        issuer_cn: fields.issuer_cn,
        issuer_org: fields.issuer_org,
        valid_from: fields.valid_from,
        valid_until: fields.valid_until,
        san_dns_names: fields.san_dns_names,
        sha256_fingerprint,
        chain_length,
        error: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn der_wrap(tag: u8, payload: &[u8]) -> Vec<u8> {
        let mut out = Vec::with_capacity(payload.len() + 4);
        out.push(tag);
        if payload.len() < 128 {
            out.push(payload.len() as u8);
        } else if payload.len() <= 0xff {
            out.push(0x81);
            out.push(payload.len() as u8);
        } else {
            out.push(0x82);
            out.push(((payload.len() >> 8) & 0xff) as u8);
            out.push((payload.len() & 0xff) as u8);
        }
        out.extend_from_slice(payload);
        out
    }

    fn build_rdn(oid: &[u8], value: &str) -> Vec<u8> {
        let mut attr = Vec::new();
        attr.extend_from_slice(&der_wrap(0x06, oid));
        attr.extend_from_slice(&der_wrap(0x0c, value.as_bytes()));
        let seq = der_wrap(0x30, &attr);
        der_wrap(0x31, &seq)
    }

    #[test]
    fn der_tlv_parses_short_and_long_lengths_and_rejects_truncation() {
        let short = der_wrap(0x0c, b"hello");
        let (tlv, rest) = read_der_tlv(&short).expect("short DER TLV should parse");
        assert_eq!(tlv.tag, 0x0c);
        assert_eq!(tlv.value, b"hello");
        assert!(rest.is_empty());

        let long_payload = vec![b'A'; 200];
        let long_der = der_wrap(0x04, &long_payload);
        let (tlv, rest) = read_der_tlv(&long_der).expect("long DER TLV should parse");
        assert_eq!(tlv.tag, 0x04);
        assert_eq!(tlv.value.len(), 200);
        assert!(rest.is_empty());

        assert!(read_der_tlv(&[0x30, 0x10, 0x01, 0x02]).is_none());
        assert!(read_der_tlv(&[0x30, 0x80]).is_none());
        assert!(read_der_tlv(&[]).is_none());
    }

    #[test]
    fn der_oid_and_synthetic_tbs_certificate_parse_fields() {
        // OID 2.5.4.3 (CN), 2.5.4.10 (O), 2.5.29.17 (SAN)
        let oid_cn = [0x55, 0x04, 0x03];
        let oid_org = [0x55, 0x04, 0x0a];
        let oid_san = [0x55, 0x1d, 0x11];

        assert_eq!(parse_der_oid(&oid_cn).as_deref(), Some("2.5.4.3"));
        assert_eq!(parse_der_oid(&oid_org).as_deref(), Some("2.5.4.10"));
        assert_eq!(parse_der_oid(&oid_san).as_deref(), Some("2.5.29.17"));

        let mut issuer_body = Vec::new();
        issuer_body.extend_from_slice(&build_rdn(&oid_cn, "Test Root CA"));
        issuer_body.extend_from_slice(&build_rdn(&oid_org, "Example Trust"));
        let issuer = der_wrap(0x30, &issuer_body);

        let mut validity_body = Vec::new();
        validity_body.extend_from_slice(&der_wrap(0x17, b"260101000000Z"));
        validity_body.extend_from_slice(&der_wrap(0x18, b"20270101000000Z"));
        let validity = der_wrap(0x30, &validity_body);

        let mut subject_body = Vec::new();
        subject_body.extend_from_slice(&build_rdn(&oid_cn, "archiveofourown.org"));
        subject_body.extend_from_slice(&build_rdn(&oid_org, "OTW"));
        let subject = der_wrap(0x30, &subject_body);

        let mut san_list = Vec::new();
        san_list.extend_from_slice(&der_wrap(0x82, b"archiveofourown.org"));
        san_list.extend_from_slice(&der_wrap(0x82, b"*.archiveofourown.org"));
        let san_seq = der_wrap(0x30, &san_list);

        let mut ext_entry = Vec::new();
        ext_entry.extend_from_slice(&der_wrap(0x06, &oid_san));
        ext_entry.extend_from_slice(&der_wrap(0x04, &san_seq));
        let exts_seq = der_wrap(0x30, &der_wrap(0x30, &ext_entry));
        let exts_ctx = der_wrap(0xa3, &exts_seq);

        let mut tbs_body = Vec::new();
        tbs_body.extend_from_slice(&der_wrap(0xa0, &der_wrap(0x02, &[0x02]))); // v3
        tbs_body.extend_from_slice(&der_wrap(0x02, &[0x01])); // serial
        tbs_body.extend_from_slice(&der_wrap(0x30, &der_wrap(0x06, &[0x2a, 0x03]))); // sig alg
        tbs_body.extend_from_slice(&issuer);
        tbs_body.extend_from_slice(&validity);
        tbs_body.extend_from_slice(&subject);
        tbs_body.extend_from_slice(&der_wrap(0x30, &[])); // spki
        tbs_body.extend_from_slice(&exts_ctx);

        let cert = der_wrap(0x30, &der_wrap(0x30, &tbs_body));
        let parsed = parse_leaf_certificate_der(&cert);

        assert_eq!(parsed.issuer_cn, "Test Root CA");
        assert_eq!(parsed.issuer_org, "Example Trust");
        assert_eq!(parsed.subject_cn, "archiveofourown.org");
        assert_eq!(parsed.subject_org, "OTW");
        assert_eq!(parsed.valid_from, "2026-01-01 00:00:00 UTC");
        assert_eq!(parsed.valid_until, "2027-01-01 00:00:00 UTC");
        assert_eq!(
            parsed.san_dns_names,
            vec!["archiveofourown.org", "*.archiveofourown.org"]
        );
    }

    #[tokio::test]
    async fn inspect_rejects_invalid_and_non_https_urls() {
        let invalid = inspect_https_certificate("not a url").await;
        assert!(!invalid.verified);
        assert!(invalid.error.is_some());

        let http_res = inspect_https_certificate("http://archiveofourown.org/").await;
        assert!(!http_res.verified);
        assert!(http_res
            .error
            .as_deref()
            .unwrap_or("")
            .contains("HTTPS"));

        let file_res = inspect_https_certificate("file:///etc/passwd").await;
        assert!(!file_res.verified);
    }
}
