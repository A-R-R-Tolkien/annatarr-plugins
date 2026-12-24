use annatarr_plugin_sdk::sidecar::*;
use serde_json::Value;

use super::{
    Candidate, ProviderId, USER_AGENT, encode_query_value, imdb_with_tt, release_token_score,
    season_episode, simple_req,
};

pub fn build_search_request(id: u32, target: &SidecarTarget) -> Option<SidecarHttpRequest> {
    let imdb = imdb_with_tt(&target.item)?;
    let mut url = format!(
        "https://wizdom.xyz/api/search?action=by_id&imdb={}",
        encode_query_value(&imdb)
    );
    if target.media_type == "show" {
        let (season, episode) = season_episode(target);
        if let Some(s) = season {
            url.push_str(&format!("&season={}", encode_query_value(&s)));
        }
        if let Some(e) = episode {
            url.push_str(&format!("&episode={}", encode_query_value(&e)));
        }
    }
    Some(simple_req(
        id,
        "GET",
        url,
        vec![
            ("Accept".into(), "application/json".into()),
            ("User-Agent".into(), USER_AGENT.into()),
        ],
        None,
        Vec::new(),
    ))
}

pub fn parse_search_response(body: &[u8], video_name: &str) -> Vec<Candidate> {
    let Ok(arr) = serde_json::from_slice::<Value>(body) else {
        return Vec::new();
    };
    let Some(items) = arr.as_array() else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for item in items {
        let sub_id = item["id"]
            .as_u64()
            .map(|n| n.to_string())
            .or_else(|| item["id"].as_str().map(str::to_owned));
        let Some(sid) = sub_id.filter(|s| !s.is_empty()) else {
            continue;
        };
        let version = item["versioname"].as_str().unwrap_or("");
        out.push(Candidate {
            provider: ProviderId::Wizdom,
            language: "he".to_owned(),
            hash_match: false,
            release_score: release_token_score(video_name, version),
            downloads: item["score"].as_u64().unwrap_or(0),
            extension: "srt".to_owned(),
            flags: Vec::new(),
            download_url: Some(format!("https://wizdom.xyz/api/files/sub/{sid}")),
            file_id: None,
            direct_content: None,
            session_bearer: None,
            needs_auth_header: false,
        });
    }
    out
}
