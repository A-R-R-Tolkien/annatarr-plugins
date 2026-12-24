use annatarr_plugin_sdk::sidecar::*;
use serde_json::Value;

use super::{
    Candidate, ProviderId, USER_AGENT, encode_query_value, has_cred, numeric_imdb_id,
    numeric_tmdb_id, release_token_score, season_episode, simple_req,
};
use crate::archive::infer_extension;

pub const API_BASE: &str = "https://api.opensubtitles.com/api/v1";

pub fn can_login(target: &SidecarTarget) -> bool {
    has_cred(target, "opensubtitles")
        && has_cred(target, "opensubtitles_username")
        && has_cred(target, "opensubtitles_password")
}

pub fn build_login_request(id: u32) -> SidecarHttpRequest {
    simple_req(
        id,
        "POST",
        format!("{API_BASE}/login"),
        vec![
            ("Accept".into(), "application/json".into()),
            ("Content-Type".into(), "application/json".into()),
            ("User-Agent".into(), USER_AGENT.into()),
        ],
        Some(b"{}".to_vec()),
        vec![
            "opensubtitles".into(),
            "opensubtitles_username".into(),
            "opensubtitles_password".into(),
        ],
    )
}

pub fn parse_login_token(body: &[u8]) -> Option<String> {
    let val: Value = serde_json::from_slice(body).ok()?;
    val["token"].as_str().filter(|s| !s.is_empty()).map(str::to_owned)
}

pub fn build_search_request(
    id: u32,
    target: &SidecarTarget,
    languages: &[String],
) -> SidecarHttpRequest {
    let mut params: Vec<(&str, String)> = vec![("languages", languages.join(","))];

    if let Some(hash) = &target.opensubtitles_hash
        && hash.len() == 16
        && hash.bytes().all(|b| b.is_ascii_hexdigit())
    {
        params.push(("moviehash", hash.to_ascii_lowercase()));
    }

    if target.media_type == "show" {
        let (season, episode) = season_episode(target);
        if let Some(s) = season {
            params.push(("season_number", s));
        }
        if let Some(e) = episode {
            params.push(("episode_number", e));
        }
        if let Some(tmdb) = numeric_tmdb_id(&target.item) {
            params.push(("parent_tmdb_id", tmdb));
        } else if let Some(imdb) = numeric_imdb_id(&target.item) {
            params.push(("parent_imdb_id", imdb));
        } else {
            params.push(("query", target.item.title.clone()));
        }
    } else if let Some(tmdb) = numeric_tmdb_id(&target.item) {
        params.push(("tmdb_id", tmdb));
    } else if let Some(imdb) = numeric_imdb_id(&target.item) {
        params.push(("imdb_id", imdb));
    } else {
        params.push(("query", target.item.title.clone()));
    }

    let hi = annatarr_plugin_sdk::setting("hearing_impaired").unwrap_or_else(|| "include".into());
    if matches!(hi.as_str(), "include" | "exclude" | "only") {
        params.push(("hearing_impaired", hi));
    }
    let forced = annatarr_plugin_sdk::setting("forced").unwrap_or_else(|| "exclude".into());
    if matches!(forced.as_str(), "include" | "exclude" | "only") {
        params.push(("foreign_parts_only", forced));
    }

    let query = params
        .into_iter()
        .map(|(k, v)| format!("{k}={}", encode_query_value(&v)))
        .collect::<Vec<_>>()
        .join("&");

    simple_req(
        id,
        "GET",
        format!("{API_BASE}/subtitles?{query}"),
        vec![
            ("Accept".into(), "application/json".into()),
            ("User-Agent".into(), USER_AGENT.into()),
        ],
        None,
        vec!["opensubtitles".into()],
    )
}

pub fn parse_search_response(
    body: &[u8],
    video_name: &str,
    languages: &[String],
    session_bearer: Option<&str>,
) -> Vec<Candidate> {
    let Ok(data) = serde_json::from_slice::<Value>(body) else {
        return Vec::new();
    };
    let Some(entries) = data["data"].as_array() else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for entry in entries {
        let attrs = &entry["attributes"];
        let Some(entry_lang) = attrs["language"].as_str() else {
            continue;
        };
        let Some(lang) = languages.iter().find(|l| l.eq_ignore_ascii_case(entry_lang)) else {
            continue;
        };
        let Some(first_file) = attrs["files"].as_array().and_then(|f| f.first()) else {
            continue;
        };
        let Some(file_id) = first_file["file_id"].as_u64() else {
            continue;
        };
        let file_name = first_file["file_name"].as_str();
        let hash_match = attrs["moviehash_match"].as_bool().unwrap_or(false);
        let downloads = attrs["download_count"].as_u64().unwrap_or(0);
        let mut flags = Vec::new();
        if attrs["hearing_impaired"].as_bool().unwrap_or(false) {
            flags.push("hi".to_owned());
        }
        if attrs["foreign_parts_only"].as_bool().unwrap_or(false) {
            flags.push("forced".to_owned());
        }
        let release_score = release_token_score(
            video_name,
            file_name.or_else(|| attrs["release"].as_str()).unwrap_or(""),
        );
        out.push(Candidate {
            provider: ProviderId::OpenSubtitles,
            language: lang.clone(),
            hash_match,
            release_score,
            downloads,
            extension: infer_extension(file_name),
            flags,
            download_url: None,
            file_id: Some(file_id),
            direct_content: None,
            session_bearer: session_bearer.map(str::to_owned),
            needs_auth_header: true,
        });
    }
    out
}

pub fn build_download_link_request(
    id: u32,
    file_id: u64,
    session_bearer: Option<String>,
) -> SidecarHttpRequest {
    SidecarHttpRequest {
        id,
        method: "POST".into(),
        url: format!("{API_BASE}/download"),
        headers: vec![
            ("Accept".into(), "application/json".into()),
            ("Content-Type".into(), "application/json".into()),
            ("User-Agent".into(), USER_AGENT.into()),
        ],
        body: Some(
            serde_json::json!({ "file_id": file_id })
                .to_string()
                .into_bytes(),
        ),
        credentials: vec!["opensubtitles".into()],
        session_bearer,
        cookies: Vec::new(),
    }
}

pub fn parse_download_link(body: &[u8]) -> Option<String> {
    let data: Value = serde_json::from_slice(body).ok()?;
    data["link"]
        .as_str()
        .filter(|l| l.starts_with("https://"))
        .map(str::to_owned)
}
