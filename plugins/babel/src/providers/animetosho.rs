use annatarr_plugin_sdk::sidecar::*;
use serde_json::Value;

use super::{Candidate, ProviderId, USER_AGENT, encode_query_value, release_token_score, simple_req};
use crate::archive::infer_extension;

pub fn build_search_request(id: u32, target: &SidecarTarget) -> SidecarHttpRequest {
    let url = if let Some(ed2k) = &target.ed2k_hash {
        format!(
            "https://feed.animetosho.org/json?show=torrent&ed2k={}",
            encode_query_value(ed2k)
        )
    } else {
        format!(
            "https://feed.animetosho.org/json?t=search&q={}",
            encode_query_value(&target.item.title)
        )
    };
    simple_req(
        id,
        "GET",
        url,
        vec![
            ("Accept".into(), "application/json".into()),
            ("User-Agent".into(), USER_AGENT.into()),
        ],
        None,
        Vec::new(),
    )
}

pub fn parse_search_response(
    body: &[u8],
    target: &SidecarTarget,
    languages: &[String],
) -> Vec<Candidate> {
    let Ok(val) = serde_json::from_slice::<Value>(body) else {
        return Vec::new();
    };
    let entries: Vec<&Value> = if let Some(arr) = val.as_array() {
        arr.iter().collect()
    } else if val.is_object() {
        vec![&val]
    } else {
        return Vec::new();
    };
    let hash_matched_req = target.ed2k_hash.is_some();
    let mut out = Vec::new();
    for entry in entries {
        let title = entry["title"].as_str().unwrap_or("");
        let Some(files) = entry["files"].as_array() else {
            continue;
        };
        for f in files {
            let fname = f["filename"].as_str().unwrap_or("");
            let Some(atts) = f["attachments"].as_array() else {
                continue;
            };
            for att in atts {
                let kind = att["type"].as_str().unwrap_or("");
                if !kind.eq_ignore_ascii_case("subtitle") && !kind.is_empty() {
                    continue;
                }
                let Some(url) = att["url"]
                    .as_str()
                    .filter(|u| u.starts_with("https://storage.animetosho.org/"))
                else {
                    continue;
                };
                let lang_hint = att["lang"]
                    .as_str()
                    .unwrap_or("en")
                    .to_ascii_lowercase();
                let Some(lang) = languages.iter().find(|l| {
                    l.eq_ignore_ascii_case(&lang_hint)
                        || (lang_hint == "eng" && l.as_str() == "en")
                        || (lang_hint == "jpn" && l.as_str() == "ja")
                }) else {
                    continue;
                };
                out.push(Candidate {
                    provider: ProviderId::AnimeTosho,
                    language: lang.clone(),
                    hash_match: hash_matched_req,
                    release_score: release_token_score(&target.file_name, fname)
                        + release_token_score(&target.file_name, title),
                    downloads: 0,
                    extension: infer_extension(att["filename"].as_str().or(Some(url))),
                    flags: Vec::new(),
                    download_url: Some(url.to_owned()),
                    file_id: None,
                    direct_content: None,
                    session_bearer: None,
                    needs_auth_header: false,
                });
            }
        }
    }
    out
}
