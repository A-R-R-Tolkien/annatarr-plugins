use std::collections::BTreeSet;

use annatarr_plugin_sdk::sidecar::*;
use serde::{Deserialize, Serialize};

pub mod animetosho;
pub mod assrt;
pub mod bsplayer;
pub mod jimaku;
pub mod napiprojekt;
pub mod opensubtitles;
pub mod shooter;
pub mod subdl;
pub mod subsource;
pub mod subvault;
pub mod wizdom;

pub const USER_AGENT: &str = "Annatarr v0.2";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProviderId {
    OpenSubtitles,
    SubDl,
    Subsource,
    Subvault,
    Jimaku,
    AnimeTosho,
    BsPlayer,
    Assrt,
    Wizdom,
    Napiprojekt,
    Shooter,
}

impl ProviderId {
    pub fn setting_key(self) -> &'static str {
        match self {
            Self::OpenSubtitles => "enable_opensubtitles",
            Self::SubDl => "enable_subdl",
            Self::Subsource => "enable_subsource",
            Self::Subvault => "enable_subvault",
            Self::Jimaku => "enable_jimaku",
            Self::AnimeTosho => "enable_animetosho",
            Self::BsPlayer => "enable_bsplayer",
            Self::Assrt => "enable_assrt",
            Self::Wizdom => "enable_wizdom",
            Self::Napiprojekt => "enable_napiprojekt",
            Self::Shooter => "enable_shooter",
        }
    }

    pub fn priority(self) -> u8 {
        match self {
            Self::OpenSubtitles => 10,
            Self::SubDl => 9,
            Self::Subsource => 8,
            Self::Subvault => 7,
            Self::Jimaku => 9,
            Self::AnimeTosho => 8,
            Self::BsPlayer => 6,
            Self::Assrt => 7,
            Self::Wizdom => 8,
            Self::Napiprojekt => 9,
            Self::Shooter => 8,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Candidate {
    pub provider: ProviderId,
    pub language: String,
    pub hash_match: bool,
    pub release_score: u32,
    pub downloads: u64,
    pub extension: String,
    pub flags: Vec<String>,
    pub download_url: Option<String>,
    pub file_id: Option<u64>,
    pub direct_content: Option<Vec<u8>>,
    pub session_bearer: Option<String>,
    pub needs_auth_header: bool,
}

impl Candidate {
    pub fn sort_key(&self) -> (bool, u32, u64, u8) {
        (
            self.hash_match,
            self.release_score,
            self.downloads,
            self.provider.priority(),
        )
    }
}

pub fn provider_enabled(target: &SidecarTarget, id: ProviderId) -> bool {
    if let Some(val) = annatarr_plugin_sdk::setting(id.setting_key())
        && matches!(val.to_ascii_lowercase().as_str(), "false" | "0" | "no" | "off")
    {
        return false;
    }
    let has_host = |h: &str| {
        target.allowed_hosts.is_empty()
            || target
                .allowed_hosts
                .iter()
                .any(|allowed| allowed.eq_ignore_ascii_case(h))
    };
    let has_cred = |c: &str| {
        target
            .available_credentials
            .iter()
            .any(|avail| avail == c)
    };
    match id {
        ProviderId::OpenSubtitles => has_host("api.opensubtitles.com") && has_cred("opensubtitles"),
        ProviderId::SubDl => has_host("api.subdl.com") && has_cred("subdl"),
        ProviderId::Subsource => has_host("api.subsource.net") && has_cred("subsource"),
        ProviderId::Subvault => target.media_type == "show" && has_host("api.gestdown.info"),
        ProviderId::Jimaku => has_host("jimaku.cc") && has_cred("jimaku"),
        ProviderId::AnimeTosho => has_host("feed.animetosho.org"),
        ProviderId::BsPlayer => has_host("api.bsplayer-subtitles.com"),
        ProviderId::Assrt => has_host("api.assrt.net") && has_cred("assrt"),
        ProviderId::Wizdom => has_host("wizdom.xyz"),
        ProviderId::Napiprojekt => {
            target.napiprojekt_hash.is_some() && has_host("napiprojekt.pl")
        }
        ProviderId::Shooter => target.shooter_hash.is_some() && has_host("www.shooter.cn"),
    }
}

pub fn has_cred(target: &SidecarTarget, name: &str) -> bool {
    target
        .available_credentials
        .iter()
        .any(|c| c == name)
}

pub fn prop_text(item: &MediaItem, key: &str) -> Option<String> {
    item.properties.iter().find_map(|p| {
        if p.key != key {
            return None;
        }
        match &p.value {
            PropValue::Text(s) if !s.trim().is_empty() => Some(s.trim().to_owned()),
            PropValue::Int(i) => Some(i.to_string()),
            _ => None,
        }
    })
}

pub fn imdb_with_tt(item: &MediaItem) -> Option<String> {
    let raw = prop_text(item, "imdb_id")?;
    let digits = raw.strip_prefix("tt").unwrap_or(&raw);
    if !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit()) {
        Some(format!("tt{digits}"))
    } else {
        None
    }
}

pub fn numeric_imdb_id(item: &MediaItem) -> Option<String> {
    let raw = prop_text(item, "imdb_id")?;
    let stripped = raw.strip_prefix("tt").unwrap_or(&raw);
    if !stripped.is_empty() && stripped.bytes().all(|b| b.is_ascii_digit()) {
        Some(stripped.to_owned())
    } else {
        None
    }
}

pub fn numeric_tmdb_id(item: &MediaItem) -> Option<String> {
    let raw = prop_text(item, "tmdb_id")?;
    if !raw.is_empty() && raw.bytes().all(|b| b.is_ascii_digit()) {
        Some(raw)
    } else {
        None
    }
}

pub fn numeric_tvdb_id(item: &MediaItem) -> Option<String> {
    let raw = prop_text(item, "tvdb_id")?;
    if !raw.is_empty() && raw.bytes().all(|b| b.is_ascii_digit()) {
        Some(raw)
    } else {
        None
    }
}

pub fn season_episode(target: &SidecarTarget) -> (Option<String>, Option<String>) {
    let season = target
        .entity_path
        .iter()
        .find(|(k, _)| k == "season")
        .map(|(_, v)| v.clone());
    let episode = target
        .entity_path
        .iter()
        .find(|(k, _)| k == "episode")
        .map(|(_, v)| v.clone());
    (season, episode)
}

pub fn encode_query_value(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for b in input.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char);
            }
            b' ' => out.push('+'),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

pub fn encode_path_segment(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for b in input.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char);
            }
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

pub fn iso639_1_to_2(lang: &str) -> &'static str {
    match lang.trim().to_ascii_lowercase().as_str() {
        "en" => "eng",
        "es" => "spa",
        "fr" => "fre",
        "de" => "ger",
        "it" => "ita",
        "pt" | "pt-pt" | "pt-br" => "por",
        "nl" => "dut",
        "pl" => "pol",
        "ru" => "rus",
        "ja" => "jpn",
        "ko" => "kor",
        "zh" | "zh-cn" | "zh-tw" => "chi",
        "he" => "heb",
        "ar" => "ara",
        "hu" => "hun",
        "cs" => "cze",
        "ro" => "rum",
        "el" => "gre",
        "sr" => "srp",
        "hr" => "hrv",
        "bg" => "bul",
        "tr" => "tur",
        "sv" => "swe",
        "no" => "nor",
        "da" => "dan",
        "fi" => "fin",
        "uk" => "ukr",
        _ => "eng",
    }
}

pub fn release_token_score(video_name: &str, candidate_name: &str) -> u32 {
    let tokenize = |s: &str| -> BTreeSet<String> {
        s.to_ascii_lowercase()
            .split(|c: char| !c.is_ascii_alphanumeric())
            .filter(|t| t.len() >= 2)
            .map(str::to_owned)
            .collect()
    };
    let v = tokenize(video_name);
    let c = tokenize(candidate_name);
    v.intersection(&c).count() as u32
}

pub fn extract_xml_tag<'a>(xml: &'a str, tag: &str) -> Option<&'a str> {
    let open = format!("<{tag}");
    let start_pos = xml.find(&open)?;
    let after_open = &xml[start_pos + open.len()..];
    let gt = after_open.find('>')?;
    let inner_start = &after_open[gt + 1..];
    let close = format!("</{tag}>");
    let end_pos = inner_start.find(&close)?;
    let raw = inner_start[..end_pos].trim();
    if let Some(cdata) = raw
        .strip_prefix("<![CDATA[")
        .and_then(|s| s.strip_suffix("]]>"))
    {
        Some(cdata.trim())
    } else {
        Some(raw)
    }
}

pub fn extract_all_xml_tags<'a>(mut xml: &'a str, tag: &str) -> Vec<&'a str> {
    let mut out = Vec::new();
    let open = format!("<{tag}");
    let close = format!("</{tag}>");
    while let Some(pos) = xml.find(&open) {
        let after_open = &xml[pos + open.len()..];
        let Some(gt) = after_open.find('>') else {
            break;
        };
        let inner = &after_open[gt + 1..];
        let Some(end_pos) = inner.find(&close) else {
            break;
        };
        out.push(inner[..end_pos].trim());
        xml = &inner[end_pos + close.len()..];
    }
    out
}

pub fn xml_escape(input: &str) -> String {
    input
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

pub fn simple_req(
    id: u32,
    method: &str,
    url: String,
    headers: Vec<(String, String)>,
    body: Option<Vec<u8>>,
    credentials: Vec<String>,
) -> SidecarHttpRequest {
    SidecarHttpRequest {
        id,
        method: method.into(),
        url,
        headers,
        body,
        credentials,
        session_bearer: None,
        cookies: Vec::new(),
    }
}
