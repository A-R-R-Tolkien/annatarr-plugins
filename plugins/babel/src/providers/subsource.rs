use annatarr_plugin_sdk::sidecar::*;
use serde_json::Value;

use super::{Candidate, ProviderId, USER_AGENT, release_token_score, simple_req};
use crate::archive::infer_extension;

const API_BASE: &str = "https://api.subsource.net/api";

pub fn build_search_request(id: u32, target: &SidecarTarget) -> SidecarHttpRequest {
    let body = serde_json::json!({ "query": target.item.title })
        .to_string()
        .into_bytes();
    simple_req(
        id,
        "POST",
        format!("{API_BASE}/searchMovie"),
        vec![
            ("Accept".into(), "application/json".into()),
            ("Content-Type".into(), "application/json".into()),
            ("User-Agent".into(), USER_AGENT.into()),
        ],
        Some(body),
        vec!["subsource".into()],
    )
}

pub fn parse_search_movie(body: &[u8]) -> Option<String> {
    let data: Value = serde_json::from_slice(body).ok()?;
    data["found"]
        .as_array()?
        .first()?
        .get("linkName")
        .and_then(|v| v.as_str())
        .map(str::to_owned)
}

pub fn build_get_movie_request(
    id: u32,
    link_name: &str,
    languages: &[String],
) -> SidecarHttpRequest {
    let langs: Vec<String> = languages.iter().map(|l| full_lang_name(l).to_owned()).collect();
    let body = serde_json::json!({
        "movieName": link_name,
        "langs": langs,
    })
    .to_string()
    .into_bytes();
    simple_req(
        id,
        "POST",
        format!("{API_BASE}/getMovie"),
        vec![
            ("Accept".into(), "application/json".into()),
            ("Content-Type".into(), "application/json".into()),
            ("User-Agent".into(), USER_AGENT.into()),
        ],
        Some(body),
        vec!["subsource".into()],
    )
}

pub fn parse_get_movie(
    body: &[u8],
    video_name: &str,
    languages: &[String],
) -> Vec<(String, String, u32, Vec<String>)> {
    // Returns (lang, sub_link_name, release_score, flags)
    let Ok(data) = serde_json::from_slice::<Value>(body) else {
        return Vec::new();
    };
    let Some(subs) = data["subs"].as_array() else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for s in subs {
        let Some(raw_lang) = s["lang"].as_str() else {
            continue;
        };
        let norm_lang = lang_name_to_iso(raw_lang);
        let Some(lang) = languages.iter().find(|l| l.eq_ignore_ascii_case(norm_lang)) else {
            continue;
        };
        let Some(sub_id) = s["subId"]
            .as_str()
            .or_else(|| s["linkName"].as_str())
            .filter(|v| !v.is_empty())
        else {
            continue;
        };
        let rel = s["releaseName"].as_str().unwrap_or("");
        let mut flags = Vec::new();
        if s["hi"].as_u64().unwrap_or(0) != 0 || s["hi"].as_bool().unwrap_or(false) {
            flags.push("hi".to_owned());
        }
        out.push((
            lang.clone(),
            sub_id.to_owned(),
            release_token_score(video_name, rel),
            flags,
        ));
    }
    out.sort_by(|a, b| b.2.cmp(&a.2));
    out
}

pub fn build_get_sub_request(id: u32, movie: &str, lang: &str, sub_id: &str) -> SidecarHttpRequest {
    let body = serde_json::json!({
        "movie": movie,
        "lang": full_lang_name(lang),
        "id": sub_id,
    })
    .to_string()
    .into_bytes();
    simple_req(
        id,
        "POST",
        format!("{API_BASE}/getSub"),
        vec![
            ("Accept".into(), "application/json".into()),
            ("Content-Type".into(), "application/json".into()),
            ("User-Agent".into(), USER_AGENT.into()),
        ],
        Some(body),
        vec!["subsource".into()],
    )
}

pub fn parse_get_sub_candidate(
    body: &[u8],
    lang: &str,
    release_score: u32,
    flags: Vec<String>,
) -> Option<Candidate> {
    let data: Value = serde_json::from_slice(body).ok()?;
    let dl = data["sub"]["downloadToken"]
        .as_str()
        .map(|tok| format!("{API_BASE}/downloadSub/{tok}"))
        .or_else(|| {
            data["sub"]["downloadUrl"]
                .as_str()
                .filter(|u| u.starts_with("https://"))
                .map(str::to_owned)
        })?;
    let name = data["sub"]["releaseName"].as_str();
    Some(Candidate {
        provider: ProviderId::Subsource,
        language: lang.to_owned(),
        hash_match: false,
        release_score,
        downloads: data["sub"]["downloads"].as_u64().unwrap_or(0),
        extension: infer_extension(name),
        flags,
        download_url: Some(dl),
        file_id: None,
        direct_content: None,
        session_bearer: None,
        needs_auth_header: false,
    })
}

fn full_lang_name(iso: &str) -> &'static str {
    match iso.to_ascii_lowercase().as_str() {
        "en" => "english",
        "es" => "spanish",
        "fr" => "french",
        "de" => "german",
        "it" => "italian",
        "pt" | "pt-pt" => "portuguese",
        "pt-br" => "brazillian_portuguese",
        "nl" => "dutch",
        "pl" => "polish",
        "ru" => "russian",
        "ja" => "japanese",
        "ko" => "korean",
        "zh" | "zh-cn" => "chinese",
        "he" => "hebrew",
        "ar" => "arabic",
        _ => "english",
    }
}

fn lang_name_to_iso(name: &str) -> &'static str {
    match name.trim().to_ascii_lowercase().as_str() {
        "english" => "en",
        "spanish" => "es",
        "french" => "fr",
        "german" => "de",
        "italian" => "it",
        "portuguese" => "pt",
        "brazillian_portuguese" | "brazilian_portuguese" => "pt-br",
        "dutch" => "nl",
        "polish" => "pl",
        "russian" => "ru",
        "japanese" => "ja",
        "korean" => "ko",
        "chinese" => "zh-cn",
        "hebrew" => "he",
        "arabic" => "ar",
        _ => "",
    }
}
