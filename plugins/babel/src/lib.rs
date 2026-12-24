use std::collections::BTreeSet;

use annatarr_plugin_sdk::sidecar::*;
use serde::{Deserialize, Serialize};
use serde_json::Value;

const API_BASE: &str = "https://api.opensubtitles.com/api/v1";
const USER_AGENT: &str = "Annatarr v0.1";
const CREDENTIAL: &str = "opensubtitles";

const DEFAULT_LANG: &str = "en";
const ALLOWED_EXTS: &[&str] = &["srt", "ass", "ssa", "vtt", "sub", "idx"];

struct OpenSubtitles;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "stage", rename_all = "snake_case")]
enum State {
    Search {
        languages: Vec<String>,
    },
    DownloadLinks {
        picks: Vec<Pick>,
    },
    FetchFiles {
        picks: Vec<Pick>,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Pick {
    req_id: u32,
    language: String,
    file_id: u64,
    extension: String,
    flags: Vec<String>,
}

fn prop_text(item: &MediaItem, key: &str) -> Option<String> {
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

fn numeric_imdb_id(item: &MediaItem) -> Option<String> {
    let raw = prop_text(item, "imdb_id")?;
    let stripped = raw.strip_prefix("tt").unwrap_or(&raw);
    if !stripped.is_empty() && stripped.bytes().all(|b| b.is_ascii_digit()) {
        Some(stripped.to_owned())
    } else {
        None
    }
}

fn numeric_tmdb_id(item: &MediaItem) -> Option<String> {
    let raw = prop_text(item, "tmdb_id")?;
    if !raw.is_empty() && raw.bytes().all(|b| b.is_ascii_digit()) {
        Some(raw)
    } else {
        None
    }
}

fn encode_query_value(input: &str) -> String {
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

fn desired_languages(target: &SidecarTarget) -> Vec<String> {
    let mut langs = Vec::new();
    let mut seen = BTreeSet::new();
    if !target.requested_languages.is_empty() {
        for raw in &target.requested_languages {
            let norm = raw.trim().to_ascii_lowercase();
            if !norm.is_empty() && seen.insert(norm.clone()) {
                langs.push(norm);
            }
        }
    } else {
        let configured =
            annatarr_plugin_sdk::setting("language").unwrap_or_else(|| DEFAULT_LANG.to_owned());
        let norm = configured.trim().to_ascii_lowercase();
        if !norm.is_empty() {
            langs.push(norm);
        }
    }
    langs
}

fn missing_languages(target: &SidecarTarget) -> Vec<String> {
    let existing: BTreeSet<String> = target
        .existing
        .iter()
        .filter(|e| e.kind == AssetKind::Subtitle)
        .filter_map(|e| e.language.as_deref().map(|l| l.to_ascii_lowercase()))
        .collect();
    desired_languages(target)
        .into_iter()
        .filter(|l| !existing.contains(l))
        .collect()
}

fn build_search_url(target: &SidecarTarget, languages: &[String]) -> String {
    let mut params: Vec<(&str, String)> = Vec::new();
    params.push(("languages", languages.join(",")));

    if let Some(hash) = &target.opensubtitles_hash
        && hash.len() == 16
        && hash.bytes().all(|b| b.is_ascii_hexdigit())
    {
        params.push(("moviehash", hash.to_ascii_lowercase()));
    }

    let is_show = target.media_type == "show";
    if is_show {
        if let Some(season) = target
            .entity_path
            .iter()
            .find(|(k, _)| k == "season")
            .map(|(_, v)| v.clone())
        {
            params.push(("season_number", season));
        }
        if let Some(episode) = target
            .entity_path
            .iter()
            .find(|(k, _)| k == "episode")
            .map(|(_, v)| v.clone())
        {
            params.push(("episode_number", episode));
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
    format!("{API_BASE}/subtitles?{query}")
}

fn infer_extension(file_name: Option<&str>) -> String {
    let ext = file_name
        .and_then(|n| n.rsplit_once('.'))
        .map(|(_, e)| e.to_ascii_lowercase())
        .unwrap_or_else(|| "srt".to_owned());
    if ALLOWED_EXTS.contains(&ext.as_str()) {
        ext
    } else {
        "srt".to_owned()
    }
}

fn pick_best_candidates(data: &Value, languages: &[String]) -> Vec<Pick> {
    let Some(entries) = data["data"].as_array() else {
        return Vec::new();
    };
    let mut picks = Vec::new();
    for (idx, lang) in languages.iter().enumerate() {
        let mut best: Option<(bool, u64, Pick)> = None;
        for entry in entries {
            let attrs = &entry["attributes"];
            let Some(entry_lang) = attrs["language"].as_str() else {
                continue;
            };
            if !entry_lang.eq_ignore_ascii_case(lang) {
                continue;
            }
            let Some(first_file) = attrs["files"].as_array().and_then(|f| f.first()) else {
                continue;
            };
            let Some(file_id) = first_file["file_id"].as_u64() else {
                continue;
            };
            let hash_match = attrs["moviehash_match"].as_bool().unwrap_or(false);
            let downloads = attrs["download_count"].as_u64().unwrap_or(0);
            let mut flags = Vec::new();
            if attrs["hearing_impaired"].as_bool().unwrap_or(false) {
                flags.push("hi".to_owned());
            }
            if attrs["foreign_parts_only"].as_bool().unwrap_or(false) {
                flags.push("forced".to_owned());
            }
            let candidate = Pick {
                req_id: (idx as u32) + 1,
                language: lang.clone(),
                file_id,
                extension: infer_extension(first_file["file_name"].as_str()),
                flags,
            };
            let replace = match &best {
                None => true,
                Some((best_match, best_dl, _)) => {
                    (hash_match, downloads) > (*best_match, *best_dl)
                }
            };
            if replace {
                best = Some((hash_match, downloads, candidate));
            }
        }
        if let Some((_, _, pick)) = best {
            picks.push(pick);
        }
    }
    picks
}

fn encode_state(state: &State) -> Result<Vec<u8>, String> {
    serde_json::to_vec(state).map_err(|e| format!("failed to encode state: {e}"))
}

impl Guest for OpenSubtitles {
    fn describe_sidecar() -> SidecarCapability {
        SidecarCapability {
            id: "opensubtitles".into(),
            title: "OpenSubtitles".into(),
            media_types: vec!["movie".into(), "show".into()],
            kinds: vec![AssetKind::Subtitle],
        }
    }

    fn describe_settings() -> String {
        serde_json::json!([
            {
                "name": "language",
                "label": "Default subtitle language",
                "help": "ISO language code requested when no override is supplied.",
                "kind": "select",
                "initial": "en",
                "options": ["en", "es", "fr", "de", "it", "pt-pt", "pt-br", "nl", "pl", "ru", "ja", "ko", "zh-cn"]
            },
            {
                "name": "hearing_impaired",
                "label": "Hearing impaired (HI)",
                "help": "Whether to include, exclude, or require hearing-impaired subtitles.",
                "kind": "select",
                "initial": "include",
                "options": ["include", "exclude", "only"]
            },
            {
                "name": "forced",
                "label": "Forced subtitles",
                "help": "Whether to exclude, include, or require foreign-parts-only subtitles.",
                "kind": "select",
                "initial": "exclude",
                "options": ["exclude", "include", "only"]
            }
        ])
        .to_string()
    }

    fn configure(values: Vec<(String, String)>) {
        annatarr_plugin_sdk::configure(values);
    }

    fn fetch_sidecars(
        target: SidecarTarget,
        responses: Vec<HttpResponse>,
        state_bytes: Vec<u8>,
    ) -> SidecarStep {
        if !target.requested_kinds.is_empty()
            && !target.requested_kinds.contains(&AssetKind::Subtitle)
        {
            return SidecarStep::Done(Vec::new());
        }

        if state_bytes.is_empty() {
            let missing = missing_languages(&target);
            if missing.is_empty() {
                return SidecarStep::Done(Vec::new());
            }
            let url = build_search_url(&target, &missing);
            let next_state = match encode_state(&State::Search { languages: missing }) {
                Ok(s) => s,
                Err(e) => return SidecarStep::Failed(e),
            };
            return SidecarStep::Need(SidecarNeedMore {
                state: next_state,
                requests: vec![SidecarHttpRequest {
                    id: 1,
                    method: "GET".into(),
                    url,
                    headers: vec![
                        ("Accept".into(), "application/json".into()),
                        ("User-Agent".into(), USER_AGENT.into()),
                    ],
                    body: None,
                    credential: Some(CREDENTIAL.into()),
                }],
            });
        }

        let state: State = match serde_json::from_slice(&state_bytes) {
            Ok(s) => s,
            Err(e) => return SidecarStep::Failed(format!("invalid state: {e}")),
        };

        match state {
            State::Search { languages } => {
                let Some(resp) = responses.first() else {
                    return SidecarStep::Failed("missing OpenSubtitles search response".into());
                };
                if resp.error.is_some() || resp.status != 200 {
                    return SidecarStep::Failed(format!(
                        "OpenSubtitles search failed (status {})",
                        resp.status
                    ));
                }
                let data: Value = match serde_json::from_slice(&resp.body) {
                    Ok(v) => v,
                    Err(e) => {
                        return SidecarStep::Failed(format!("invalid search JSON: {e}"));
                    }
                };
                let picks = pick_best_candidates(&data, &languages);
                if picks.is_empty() {
                    return SidecarStep::Done(Vec::new());
                }
                let requests = picks
                    .iter()
                    .map(|p| SidecarHttpRequest {
                        id: p.req_id,
                        method: "POST".into(),
                        url: format!("{API_BASE}/download"),
                        headers: vec![
                            ("Accept".into(), "application/json".into()),
                            ("Content-Type".into(), "application/json".into()),
                            ("User-Agent".into(), USER_AGENT.into()),
                        ],
                        body: Some(
                            serde_json::json!({ "file_id": p.file_id })
                                .to_string()
                                .into_bytes(),
                        ),
                        credential: Some(CREDENTIAL.into()),
                    })
                    .collect();
                let next_state = match encode_state(&State::DownloadLinks { picks }) {
                    Ok(s) => s,
                    Err(e) => return SidecarStep::Failed(e),
                };
                SidecarStep::Need(SidecarNeedMore {
                    requests,
                    state: next_state,
                })
            }
            State::DownloadLinks { picks } => {
                let mut dl_requests = Vec::new();
                let mut active_picks = Vec::new();
                for pick in picks {
                    let Some(resp) = responses.iter().find(|r| r.id == pick.req_id) else {
                        continue;
                    };
                    if resp.error.is_some() || resp.status != 200 {
                        continue;
                    }
                    let Ok(data) = serde_json::from_slice::<Value>(&resp.body) else {
                        continue;
                    };
                    let Some(link) = data["link"].as_str().filter(|l| l.starts_with("https://"))
                    else {
                        continue;
                    };
                    dl_requests.push(SidecarHttpRequest {
                        id: pick.req_id,
                        method: "GET".into(),
                        url: link.to_owned(),
                        headers: vec![("User-Agent".into(), USER_AGENT.into())],
                        body: None,
                        credential: None,
                    });
                    active_picks.push(pick);
                }
                if dl_requests.is_empty() {
                    return SidecarStep::Failed(
                        "OpenSubtitles did not return any usable download links".into(),
                    );
                }
                let next_state = match encode_state(&State::FetchFiles { picks: active_picks }) {
                    Ok(s) => s,
                    Err(e) => return SidecarStep::Failed(e),
                };
                SidecarStep::Need(SidecarNeedMore {
                    requests: dl_requests,
                    state: next_state,
                })
            }
            State::FetchFiles { picks } => {
                let mut files = Vec::new();
                for pick in picks {
                    let Some(resp) = responses.iter().find(|r| r.id == pick.req_id) else {
                        continue;
                    };
                    if resp.error.is_some() || resp.status != 200 || resp.body.is_empty() {
                        continue;
                    }
                    files.push(SidecarFile {
                        kind: AssetKind::Subtitle,
                        language: Some(pick.language),
                        extension: pick.extension,
                        qualifiers: pick.flags,
                        content: resp.body.clone(),
                    });
                }
                if files.is_empty() {
                    return SidecarStep::Failed("failed to download subtitle file content".into());
                }
                SidecarStep::Done(files)
            }
        }
    }
}

#[cfg(target_arch = "wasm32")]
export_sidecar!(OpenSubtitles);

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_movie_target(existing: Vec<ExistingSidecar>, langs: Vec<&str>) -> SidecarTarget {
        SidecarTarget {
            media_type: "movie".into(),
            item: MediaItem {
                id: 1,
                title: "Dune".into(),
                monitored: true,
                properties: vec![
                    Property {
                        key: "imdb_id".into(),
                        value: PropValue::Text("tt1160419".into()),
                    },
                    Property {
                        key: "tmdb_id".into(),
                        value: PropValue::Text("438631".into()),
                    },
                ],
            },
            entity_path: vec![],
            file_name: "Dune.2021.1080p.mkv".into(),
            size_bytes: 1_000_000,
            opensubtitles_hash: Some("0123456789abcdef".into()),
            existing,
            requested_languages: langs.into_iter().map(str::to_owned).collect(),
            requested_kinds: vec![AssetKind::Subtitle],
        }
    }

    #[test]
    fn skips_when_requested_languages_already_exist() {
        let target = sample_movie_target(
            vec![ExistingSidecar {
                kind: AssetKind::Subtitle,
                language: Some("en".into()),
                extension: "srt".into(),
                qualifiers: vec![],
            }],
            vec!["en"],
        );
        let step = OpenSubtitles::fetch_sidecars(target, vec![], vec![]);
        assert!(matches!(step, SidecarStep::Done(files) if files.is_empty()));
    }

    #[test]
    fn runs_full_three_round_flow_for_movie() {
        let target = sample_movie_target(vec![], vec!["en"]);

        // Round 1: search GET
        let SidecarStep::Need(n1) = OpenSubtitles::fetch_sidecars(target.clone(), vec![], vec![])
        else {
            panic!("expected search need-more");
        };
        assert_eq!(n1.requests.len(), 1);
        assert_eq!(n1.requests[0].method, "GET");
        assert!(n1.requests[0].url.contains("moviehash=0123456789abcdef"));
        assert!(n1.requests[0].url.contains("tmdb_id=438631"));
        assert_eq!(n1.requests[0].credential.as_deref(), Some("opensubtitles"));

        // Round 2: pick best candidate (hash match wins over higher download count) -> POST /download
        let search_body = serde_json::json!({
            "data": [
                {
                    "attributes": {
                        "language": "en",
                        "download_count": 9000,
                        "moviehash_match": false,
                        "hearing_impaired": false,
                        "foreign_parts_only": false,
                        "files": [{ "file_id": 111, "file_name": "wrong.srt" }]
                    }
                },
                {
                    "attributes": {
                        "language": "en",
                        "download_count": 120,
                        "moviehash_match": true,
                        "hearing_impaired": true,
                        "foreign_parts_only": false,
                        "files": [{ "file_id": 222, "file_name": "Dune.2021.1080p.en.srt" }]
                    }
                }
            ]
        })
        .to_string()
        .into_bytes();
        let SidecarStep::Need(n2) = OpenSubtitles::fetch_sidecars(
            target.clone(),
            vec![HttpResponse {
                id: 1,
                status: 200,
                body: search_body,
                error: None,
            }],
            n1.state,
        ) else {
            panic!("expected download link need-more");
        };
        assert_eq!(n2.requests.len(), 1);
        assert_eq!(n2.requests[0].method, "POST");
        assert!(n2.requests[0].url.ends_with("/download"));
        let body_json: Value = serde_json::from_slice(n2.requests[0].body.as_deref().unwrap()).unwrap();
        assert_eq!(body_json["file_id"], 222);

        // Round 3: GET signed download link without credential
        let dl_json = serde_json::json!({
            "link": "https://dl.opensubtitles.com/en/download/src-api/v1/222.srt"
        })
        .to_string()
        .into_bytes();
        let SidecarStep::Need(n3) = OpenSubtitles::fetch_sidecars(
            target.clone(),
            vec![HttpResponse {
                id: 1,
                status: 200,
                body: dl_json,
                error: None,
            }],
            n2.state,
        ) else {
            panic!("expected subtitle fetch need-more");
        };
        assert_eq!(n3.requests.len(), 1);
        assert_eq!(n3.requests[0].method, "GET");
        assert!(n3.requests[0].credential.is_none());

        // Final: done with SidecarFile
        let srt = b"1\n00:00:01,000 --> 00:00:02,000\nDreams are messages from the deep.\n";
        let SidecarStep::Done(files) = OpenSubtitles::fetch_sidecars(
            target,
            vec![HttpResponse {
                id: 1,
                status: 200,
                body: srt.to_vec(),
                error: None,
            }],
            n3.state,
        ) else {
            panic!("expected done with subtitle file");
        };
        assert_eq!(files.len(), 1);
        assert_eq!(files[0].kind, AssetKind::Subtitle);
        assert_eq!(files[0].language.as_deref(), Some("en"));
        assert_eq!(files[0].extension, "srt");
        assert_eq!(files[0].qualifiers, vec!["hi"]);
        assert_eq!(files[0].content, srt);
    }

    #[test]
    fn builds_show_query_with_parent_ids_and_episode() {
        let target = SidecarTarget {
            media_type: "show".into(),
            item: MediaItem {
                id: 2,
                title: "Andor".into(),
                monitored: true,
                properties: vec![Property {
                    key: "imdb_id".into(),
                    value: PropValue::Text("tt9253284".into()),
                }],
            },
            entity_path: vec![
                ("season".into(), "1".into()),
                ("episode".into(), "3".into()),
            ],
            file_name: "Andor.S01E03.1080p.mkv".into(),
            size_bytes: 500_000,
            opensubtitles_hash: None,
            existing: vec![],
            requested_languages: vec!["en".into()],
            requested_kinds: vec![AssetKind::Subtitle],
        };
        let url = build_search_url(&target, &["en".into()]);
        assert!(url.contains("parent_imdb_id=9253284"));
        assert!(url.contains("season_number=1"));
        assert!(url.contains("episode_number=3"));
    }
}
