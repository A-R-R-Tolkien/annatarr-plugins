use annatarr_plugin_sdk::sidecar::*;
use serde_json::Value;

use super::{Candidate, ProviderId, USER_AGENT, encode_query_value, simple_req};
use crate::archive::infer_extension;

pub fn build_request(
    id: u32,
    target: &SidecarTarget,
    languages: &[String],
) -> Option<SidecarHttpRequest> {
    let hash = target.shooter_hash.as_deref()?;
    let lang = if languages.iter().any(|l| l.starts_with("zh")) {
        "chn"
    } else if languages.iter().any(|l| l == "en") {
        "eng"
    } else {
        return None;
    };
    let form = format!(
        "filehash={}&pathinfo={}&format=json&lang={}",
        encode_query_value(hash),
        encode_query_value(&target.file_name),
        lang
    );
    Some(simple_req(
        id,
        "POST",
        "https://www.shooter.cn/api/subapi.php".into(),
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

pub fn parse_response(body: &[u8], languages: &[String]) -> Vec<Candidate> {
    let Ok(arr) = serde_json::from_slice::<Value>(body) else {
        return Vec::new();
    };
    let Some(items) = arr.as_array() else {
        return Vec::new();
    };
    let target_lang = languages
        .iter()
        .find(|l| l.starts_with("zh"))
        .or_else(|| languages.iter().find(|l| l.as_str() == "en"))
        .cloned();
    let Some(lang) = target_lang else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for item in items {
        let Some(files) = item["Files"].as_array() else {
            continue;
        };
        for f in files {
            let Some(link) = f["Link"]
                .as_str()
                .filter(|u| u.starts_with("https://"))
            else {
                continue;
            };
            let ext = f["Ext"]
                .as_str()
                .map(|s| s.to_ascii_lowercase())
                .unwrap_or_else(|| infer_extension(Some(link)));
            out.push(Candidate {
                provider: ProviderId::Shooter,
                language: lang.clone(),
                hash_match: true,
                release_score: 0,
                downloads: 0,
                extension: ext,
                flags: Vec::new(),
                download_url: Some(link.to_owned()),
                file_id: None,
                direct_content: None,
                session_bearer: None,
                needs_auth_header: false,
            });
        }
    }
    out
}
