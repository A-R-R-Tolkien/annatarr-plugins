use annatarr_plugin_sdk::sidecar::*;

use super::{Candidate, ProviderId, USER_AGENT, encode_query_value, extract_xml_tag, simple_req};
use crate::archive::decode_base64;

/// Standard Napiprojekt token transform `f(md5_hex)`.
pub fn napiprojekt_token(hash: &str) -> String {
    const IDX: [usize; 5] = [0xe, 0x3, 0x6, 0x8, 0x2];
    const MUL: [u32; 5] = [2, 2, 5, 4, 3];
    const ADD: [u32; 5] = [0, 0xd, 0x10, 0xb, 0x5];
    let bytes = hash.as_bytes();
    let mut out = String::with_capacity(5);
    for i in 0..5 {
        let a = ADD[i];
        let m = MUL[i];
        let idx = IDX[i];
        let Some(&ch) = bytes.get(idx) else {
            continue;
        };
        let t = a + u32::from_str_radix(&(ch as char).to_string(), 16).unwrap_or(0);
        let v_str = hash.get(t as usize..(t as usize + 2)).unwrap_or("0");
        let v = u32::from_str_radix(v_str, 16).unwrap_or(0);
        let digit = (v * m) % 0x10;
        out.push_str(&format!("{digit:x}"));
    }
    out
}

pub fn build_request(id: u32, target: &SidecarTarget) -> Option<SidecarHttpRequest> {
    let hash = target.napiprojekt_hash.as_deref()?;
    let token = napiprojekt_token(hash);
    let form = format!(
        "mode=1&client=Napiprojekt&client_ver=2.2.0.2399&downloaded_subtitles_id={}&downloaded_subtitles_txt=1&downloaded_subtitles_lang=PL&t={}",
        encode_query_value(hash),
        encode_query_value(&token),
    );
    Some(simple_req(
        id,
        "POST",
        "https://napiprojekt.pl/api/api-napiprojekt3.php".into(),
        vec![
            (
                "Content-Type".into(),
                "application/x-www-form-urlencoded".into(),
            ),
            ("User-Agent".into(), USER_AGENT.into()),
        ],
        Some(form.into_bytes()),
        Vec::new(),
    ))
}

pub fn parse_response(body: &[u8]) -> Option<Candidate> {
    let xml = std::str::from_utf8(body).ok()?;
    let status = extract_xml_tag(xml, "status").unwrap_or("");
    if !status.eq_ignore_ascii_case("success") {
        return None;
    }
    let b64 = extract_xml_tag(xml, "content")?;
    let srt = decode_base64(b64)?;
    if srt.is_empty() {
        return None;
    }
    Some(Candidate {
        provider: ProviderId::Napiprojekt,
        language: "pl".to_owned(),
        hash_match: true,
        release_score: 0,
        downloads: 0,
        extension: "srt".to_owned(),
        flags: Vec::new(),
        download_url: None,
        file_id: None,
        direct_content: Some(srt),
        session_bearer: None,
        needs_auth_header: false,
    })
}
