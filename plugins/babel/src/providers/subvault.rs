use annatarr_plugin_sdk::sidecar::*;
use serde_json::Value;

use super::{
    Candidate, ProviderId, USER_AGENT, encode_path_segment, numeric_tvdb_id, release_token_score,
    season_episode, simple_req,
};

const API_BASE: &str = "https://api.gestdown.info";

pub fn build_show_lookup_request(id: u32, target: &SidecarTarget) -> SidecarHttpRequest {
    let url = if let Some(tvdb) = numeric_tvdb_id(&target.item) {
        format!("{API_BASE}/shows/external/tvdb/{tvdb}")
    } else {
        format!(
            "{API_BASE}/shows/search/{}",
            encode_path_segment(&target.item.title)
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

pub fn parse_show_unique_id(body: &[u8]) -> Option<String> {
    let data: Value = serde_json::from_slice(body).ok()?;
    data["shows"]
        .as_array()
        .and_then(|arr| arr.first())
        .and_then(|s| s["id"].as_str())
        .or_else(|| data["id"].as_str())
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
}

pub fn build_subtitles_request(
    id: u32,
    unique_id: &str,
    target: &SidecarTarget,
    lang: &str,
) -> Option<SidecarHttpRequest> {
    let (Some(season), Some(episode)) = season_episode(target) else {
        return None;
    };
    Some(simple_req(
        id,
        "GET",
        format!(
            "{API_BASE}/subtitles/get/{}/{season}/{episode}/{}",
            encode_path_segment(unique_id),
            encode_path_segment(lang)
        ),
        vec![
            ("Accept".into(), "application/json".into()),
            ("User-Agent".into(), USER_AGENT.into()),
        ],
        None,
        Vec::new(),
    ))
}

pub fn parse_subtitles_response(body: &[u8], video_name: &str, lang: &str) -> Vec<Candidate> {
    let Ok(data) = serde_json::from_slice::<Value>(body) else {
        return Vec::new();
    };
    let Some(subs) = data["matchingSubtitles"].as_array() else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for s in subs {
        let Some(sub_id) = s["subtitleId"].as_str().filter(|v| !v.is_empty()) else {
            continue;
        };
        let version = s["version"].as_str().unwrap_or("");
        let mut flags = Vec::new();
        if s["hearingImpaired"].as_bool().unwrap_or(false) {
            flags.push("hi".to_owned());
        }
        out.push(Candidate {
            provider: ProviderId::Subvault,
            language: lang.to_owned(),
            hash_match: false,
            release_score: release_token_score(video_name, version),
            downloads: s["downloadCount"].as_u64().unwrap_or(0),
            extension: "srt".to_owned(),
            flags,
            download_url: Some(format!(
                "{API_BASE}/subtitles/download/{}",
                encode_path_segment(sub_id)
            )),
            file_id: None,
            direct_content: None,
            session_bearer: None,
            needs_auth_header: false,
        });
    }
    out
}
