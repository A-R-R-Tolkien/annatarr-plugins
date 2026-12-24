use annatarr_plugin_sdk::sidecar::*;
use serde_json::Value;

use super::{Candidate, ProviderId, USER_AGENT, encode_query_value, release_token_score, simple_req};
use crate::archive::infer_extension;

pub fn build_entry_search_request(id: u32, target: &SidecarTarget) -> SidecarHttpRequest {
    let url = format!(
        "https://jimaku.cc/api/entries/search?query={}",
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
        vec!["jimaku".into()],
    )
}

pub fn parse_entry_id(body: &[u8]) -> Option<u64> {
    let arr: Value = serde_json::from_slice(body).ok()?;
    arr.as_array()?.first()?.get("id")?.as_u64()
}

pub fn build_files_request(id: u32, entry_id: u64, episode: Option<&str>) -> SidecarHttpRequest {
    let mut url = format!("https://jimaku.cc/api/entries/{entry_id}/files");
    if let Some(ep) = episode {
        url.push_str(&format!("?episode={}", encode_query_value(ep)));
    }
    simple_req(
        id,
        "GET",
        url,
        vec![
            ("Accept".into(), "application/json".into()),
            ("User-Agent".into(), USER_AGENT.into()),
        ],
        None,
        vec!["jimaku".into()],
    )
}

pub fn parse_files_response(body: &[u8], video_name: &str) -> Vec<Candidate> {
    let Ok(arr) = serde_json::from_slice::<Value>(body) else {
        return Vec::new();
    };
    let Some(files) = arr.as_array() else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for f in files {
        let Some(url) = f["url"].as_str().filter(|u| u.starts_with("https://")) else {
            continue;
        };
        let name = f["name"].as_str().unwrap_or("");
        out.push(Candidate {
            provider: ProviderId::Jimaku,
            language: "ja".to_owned(),
            hash_match: false,
            release_score: release_token_score(video_name, name),
            downloads: 0,
            extension: infer_extension(Some(name)),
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
