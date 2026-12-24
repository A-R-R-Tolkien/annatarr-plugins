use annatarr_plugin_sdk::sidecar::*;
use serde_json::Value;

use super::{Candidate, ProviderId, USER_AGENT, encode_query_value, release_token_score, simple_req};
use crate::archive::infer_extension;

pub fn build_search_request(id: u32, target: &SidecarTarget) -> SidecarHttpRequest {
    let url = format!(
        "https://api.assrt.net/v1/sub/search?q={}&cnt=10&no_muxer=1",
        encode_query_value(&target.item.title)
    );
    simple_req(
        id,
        "GET",
        url,
        vec![
            ("Accept".into(), "application/json".into()),
            ("User-Agent".into(), USER_AGENT.into()),
        ],
        None,
        vec!["assrt".into()],
    )
}

pub fn parse_search_sub_ids(body: &[u8]) -> Vec<u64> {
    let Ok(data) = serde_json::from_slice::<Value>(body) else {
        return Vec::new();
    };
    let Some(subs) = data["sub"]["subs"].as_array() else {
        return Vec::new();
    };
    subs.iter()
        .filter_map(|s| s["id"].as_u64())
        .take(2)
        .collect()
}

pub fn build_detail_request(id: u32, sub_id: u64) -> SidecarHttpRequest {
    simple_req(
        id,
        "GET",
        format!("https://api.assrt.net/v1/sub/detail?id={sub_id}"),
        vec![
            ("Accept".into(), "application/json".into()),
            ("User-Agent".into(), USER_AGENT.into()),
        ],
        None,
        vec!["assrt".into()],
    )
}

pub fn parse_detail_response(
    body: &[u8],
    video_name: &str,
    languages: &[String],
) -> Vec<Candidate> {
    let Ok(data) = serde_json::from_slice::<Value>(body) else {
        return Vec::new();
    };
    let Some(subs) = data["sub"]["subs"].as_array() else {
        return Vec::new();
    };
    let Some(lang) = languages
        .iter()
        .find(|l| l.starts_with("zh") || l.as_str() == "en")
    else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for s in subs {
        let Some(url) = s["url"]
            .as_str()
            .filter(|u| u.starts_with("https://"))
        else {
            continue;
        };
        let name = s["native_name"]
            .as_str()
            .or_else(|| s["filename"].as_str())
            .unwrap_or("");
        out.push(Candidate {
            provider: ProviderId::Assrt,
            language: lang.clone(),
            hash_match: false,
            release_score: release_token_score(video_name, name),
            downloads: s["vote_score"].as_u64().unwrap_or(0),
            extension: infer_extension(s["filename"].as_str()),
            flags: Vec::new(),
            download_url: Some(url.to_owned()),
            file_id: None,
            direct_content: None,
            session_bearer: None,
            needs_auth_header: false,
        });
    }
    out
}
