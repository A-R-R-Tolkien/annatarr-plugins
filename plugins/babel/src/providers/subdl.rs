use annatarr_plugin_sdk::sidecar::*;
use serde_json::Value;

use super::{
    Candidate, ProviderId, USER_AGENT, encode_query_value, imdb_with_tt, numeric_tmdb_id,
    release_token_score, season_episode, simple_req,
};
use crate::archive::infer_extension;

pub fn build_search_request(
    id: u32,
    target: &SidecarTarget,
    languages: &[String],
) -> SidecarHttpRequest {
    let mut params = vec![(
        "languages",
        languages
            .iter()
            .map(|l| l.to_ascii_uppercase())
            .collect::<Vec<_>>()
            .join(","),
    )];
    let is_show = target.media_type == "show";
    params.push(("type", if is_show { "tv" } else { "movie" }.into()));
    if let Some(imdb) = imdb_with_tt(&target.item) {
        params.push(("imdb_id", imdb));
    } else if let Some(tmdb) = numeric_tmdb_id(&target.item) {
        params.push(("tmdb_id", tmdb));
    } else {
        params.push(("film_name", target.item.title.clone()));
    }
    if is_show {
        let (season, episode) = season_episode(target);
        if let Some(s) = season {
            params.push(("season_number", s));
        }
        if let Some(e) = episode {
            params.push(("episode_number", e));
        }
    }
    let query = params
        .into_iter()
        .map(|(k, v)| format!("{k}={}", encode_query_value(&v)))
        .collect::<Vec<_>>()
        .join("&");
    simple_req(
        id,
        "GET",
        format!("https://api.subdl.com/api/v1/subtitles?{query}"),
        vec![
            ("Accept".into(), "application/json".into()),
            ("User-Agent".into(), USER_AGENT.into()),
        ],
        None,
        vec!["subdl".into()],
    )
}

pub fn parse_search_response(
    body: &[u8],
    video_name: &str,
    languages: &[String],
) -> Vec<Candidate> {
    let Ok(data) = serde_json::from_slice::<Value>(body) else {
        return Vec::new();
    };
    let Some(subs) = data["subtitles"].as_array() else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for s in subs {
        let Some(raw_lang) = s["lang"].as_str().or_else(|| s["language"].as_str()) else {
            continue;
        };
        let norm = raw_lang.trim().to_ascii_lowercase();
        let Some(lang) = languages
            .iter()
            .find(|l| l.eq_ignore_ascii_case(&norm) || norm.starts_with(l.as_str()))
        else {
            continue;
        };
        let Some(rel_url) = s["url"].as_str().filter(|u| !u.is_empty()) else {
            continue;
        };
        let download_url = if rel_url.starts_with("https://") {
            rel_url.to_owned()
        } else {
            let trimmed = rel_url.trim_start_matches('/');
            format!("https://dl.subdl.com/subtitle/{trimmed}")
        };
        let release_name = s["release_name"].as_str().unwrap_or("");
        let mut flags = Vec::new();
        if s["hi"].as_bool().unwrap_or(false) {
            flags.push("hi".to_owned());
        }
        out.push(Candidate {
            provider: ProviderId::SubDl,
            language: lang.clone(),
            hash_match: false,
            release_score: release_token_score(video_name, release_name),
            downloads: s["download_count"].as_u64().unwrap_or(0),
            extension: infer_extension(Some(release_name)),
            flags,
            download_url: Some(download_url),
            file_id: None,
            direct_content: None,
            session_bearer: None,
            needs_auth_header: false,
        });
    }
    out
}
