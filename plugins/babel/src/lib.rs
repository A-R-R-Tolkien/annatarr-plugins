use std::collections::BTreeSet;

use annatarr_plugin_sdk::sidecar::*;
use serde::{Deserialize, Serialize};

pub mod archive;
pub mod providers;

use providers::{Candidate, ProviderId, USER_AGENT, provider_enabled, season_episode};

const DEFAULT_LANG: &str = "en";
const MAX_REQ_PER_STEP: usize = 16;

struct Babel;

#[derive(Debug, Clone, Serialize, Deserialize)]
struct State {
    languages: Vec<String>,
    os_session_bearer: Option<String>,
    os_download_requested: bool,
    fetch_started: bool,
    next_id: u32,
    pending: Vec<(u32, PendingOp)>,
    candidates: Vec<Candidate>,
    completed: Vec<CompletedFile>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct CompletedFile {
    language: String,
    extension: String,
    flags: Vec<String>,
    content: Vec<u8>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
enum PendingOp {
    OpenSubtitlesLogin,
    OpenSubtitlesSearch,
    OpenSubtitlesDownloadLink {
        candidate: Candidate,
    },
    SubDlSearch,
    SubsourceSearchMovie,
    SubsourceGetMovie {
        link_name: String,
    },
    SubsourceGetSub {
        lang: String,
        release_score: u32,
        flags: Vec<String>,
    },
    SubvaultLookupShow,
    SubvaultList {
        lang: String,
    },
    JimakuSearchEntry,
    JimakuListFiles,
    AnimeToshoSearch,
    BsPlayerLogin,
    BsPlayerSearch,
    AssrtSearch,
    AssrtDetail,
    WizdomSearch,
    NapiprojektFetch,
    ShooterFetch,
    FetchFile {
        candidate: Candidate,
    },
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

fn alloc_id(state: &mut State) -> u32 {
    let id = state.next_id;
    state.next_id += 1;
    id
}

fn queue_req(
    state: &mut State,
    out_reqs: &mut Vec<SidecarHttpRequest>,
    out_ops: &mut Vec<(u32, PendingOp)>,
    mut req: SidecarHttpRequest,
    op: PendingOp,
) {
    if out_reqs.len() >= MAX_REQ_PER_STEP {
        return;
    }
    let id = alloc_id(state);
    req.id = id;
    out_reqs.push(req);
    out_ops.push((id, op));
}

fn encode_state(state: &State) -> Result<Vec<u8>, String> {
    serde_json::to_vec(state).map_err(|e| format!("failed to encode state: {e}"))
}

fn pick_best_per_language(candidates: &[Candidate], languages: &[String]) -> Vec<Candidate> {
    let mut winners = Vec::new();
    for lang in languages {
        let best = candidates
            .iter()
            .filter(|c| c.language.eq_ignore_ascii_case(lang))
            .max_by_key(|c| c.sort_key())
            .cloned();
        if let Some(w) = best {
            winners.push(w);
        }
    }
    winners
}

fn build_download_req(id: u32, cand: &Candidate) -> Option<SidecarHttpRequest> {
    let url = cand.download_url.as_ref()?.clone();
    if !url.starts_with("https://") {
        return None;
    }
    Some(SidecarHttpRequest {
        id,
        method: "GET".into(),
        url,
        headers: vec![("User-Agent".into(), USER_AGENT.into())],
        body: None,
        credentials: Vec::new(),
        session_bearer: None,
        cookies: Vec::new(),
    })
}

fn initial_step(target: &SidecarTarget, missing: Vec<String>) -> SidecarStep {
    let mut state = State {
        languages: missing.clone(),
        os_session_bearer: None,
        os_download_requested: false,
        fetch_started: false,
        next_id: 1,
        pending: Vec::new(),
        candidates: Vec::new(),
        completed: Vec::new(),
    };
    let mut reqs = Vec::new();
    let mut ops = Vec::new();

    if provider_enabled(target, ProviderId::OpenSubtitles) {
        if providers::opensubtitles::can_login(target) {
            let r = providers::opensubtitles::build_login_request(0);
            queue_req(&mut state, &mut reqs, &mut ops, r, PendingOp::OpenSubtitlesLogin);
        } else {
            let r = providers::opensubtitles::build_search_request(0, target, &missing);
            queue_req(&mut state, &mut reqs, &mut ops, r, PendingOp::OpenSubtitlesSearch);
        }
    }
    if provider_enabled(target, ProviderId::SubDl) {
        let r = providers::subdl::build_search_request(0, target, &missing);
        queue_req(&mut state, &mut reqs, &mut ops, r, PendingOp::SubDlSearch);
    }
    if provider_enabled(target, ProviderId::Subsource) {
        let r = providers::subsource::build_search_request(0, target);
        queue_req(&mut state, &mut reqs, &mut ops, r, PendingOp::SubsourceSearchMovie);
    }
    if provider_enabled(target, ProviderId::Subvault) {
        let r = providers::subvault::build_show_lookup_request(0, target);
        queue_req(&mut state, &mut reqs, &mut ops, r, PendingOp::SubvaultLookupShow);
    }
    if provider_enabled(target, ProviderId::Jimaku)
        && missing.iter().any(|l| l == "ja")
    {
        let r = providers::jimaku::build_entry_search_request(0, target);
        queue_req(&mut state, &mut reqs, &mut ops, r, PendingOp::JimakuSearchEntry);
    }
    if provider_enabled(target, ProviderId::AnimeTosho) {
        let r = providers::animetosho::build_search_request(0, target);
        queue_req(&mut state, &mut reqs, &mut ops, r, PendingOp::AnimeToshoSearch);
    }
    if provider_enabled(target, ProviderId::BsPlayer) && target.opensubtitles_hash.is_some() {
        let r = providers::bsplayer::build_login_request(0);
        queue_req(&mut state, &mut reqs, &mut ops, r, PendingOp::BsPlayerLogin);
    }
    if provider_enabled(target, ProviderId::Assrt)
        && missing.iter().any(|l| l.starts_with("zh") || l == "en")
    {
        let r = providers::assrt::build_search_request(0, target);
        queue_req(&mut state, &mut reqs, &mut ops, r, PendingOp::AssrtSearch);
    }
    if provider_enabled(target, ProviderId::Wizdom)
        && missing.iter().any(|l| l == "he")
        && let Some(r) = providers::wizdom::build_search_request(0, target)
    {
        queue_req(&mut state, &mut reqs, &mut ops, r, PendingOp::WizdomSearch);
    }
    if provider_enabled(target, ProviderId::Napiprojekt)
        && missing.iter().any(|l| l == "pl")
        && let Some(r) = providers::napiprojekt::build_request(0, target)
    {
        queue_req(&mut state, &mut reqs, &mut ops, r, PendingOp::NapiprojektFetch);
    }
    if provider_enabled(target, ProviderId::Shooter)
        && let Some(r) = providers::shooter::build_request(0, target, &missing)
    {
        queue_req(&mut state, &mut reqs, &mut ops, r, PendingOp::ShooterFetch);
    }

    if reqs.is_empty() {
        return SidecarStep::Done(Vec::new());
    }
    state.pending = ops;
    match encode_state(&state) {
        Ok(bytes) => SidecarStep::Need(SidecarNeedMore {
            requests: reqs,
            state: bytes,
        }),
        Err(e) => SidecarStep::Failed(e),
    }
}

fn finalize_step(state: State) -> SidecarStep {
    let files: Vec<SidecarFile> = state
        .completed
        .into_iter()
        .map(|f| SidecarFile {
            kind: AssetKind::Subtitle,
            language: Some(f.language),
            extension: f.extension,
            qualifiers: f.flags,
            content: f.content,
        })
        .collect();
    if files.is_empty() && state.fetch_started {
        SidecarStep::Failed("failed to download subtitle file content".into())
    } else {
        SidecarStep::Done(files)
    }
}

impl Guest for Babel {
    fn describe_sidecar() -> SidecarCapability {
        SidecarCapability {
            id: "babel".into(),
            title: "Babel Subtitles".into(),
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
                "options": ["en", "es", "fr", "de", "it", "pt-pt", "pt-br", "nl", "pl", "ru", "ja", "ko", "zh-cn", "he", "ar"]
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
            },
            { "name": "enable_opensubtitles", "label": "OpenSubtitles", "kind": "toggle", "initial": "true" },
            { "name": "enable_subdl", "label": "SubDL", "kind": "toggle", "initial": "true" },
            { "name": "enable_subsource", "label": "Subsource", "kind": "toggle", "initial": "true" },
            { "name": "enable_subvault", "label": "Subvault (Gestdown)", "kind": "toggle", "initial": "true" },
            { "name": "enable_jimaku", "label": "Jimaku.cc (Japanese)", "kind": "toggle", "initial": "true" },
            { "name": "enable_animetosho", "label": "AnimeTosho", "kind": "toggle", "initial": "true" },
            { "name": "enable_bsplayer", "label": "BSplayer", "kind": "toggle", "initial": "true" },
            { "name": "enable_assrt", "label": "Assrt (Chinese)", "kind": "toggle", "initial": "true" },
            { "name": "enable_wizdom", "label": "Wizdom (Hebrew)", "kind": "toggle", "initial": "true" },
            { "name": "enable_napiprojekt", "label": "Napiprojekt (Polish)", "kind": "toggle", "initial": "true" },
            { "name": "enable_shooter", "label": "Shooter (Chinese/English)", "kind": "toggle", "initial": "true" }
        ])
        .to_string()
    }

    fn configure(values: Vec<(String, String)>) {
        annatarr_plugin_sdk::configure(values);
    }

    fn fetch_sidecars(
        target: SidecarTarget,
        responses: Vec<SidecarHttpResponse>,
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
            return initial_step(&target, missing);
        }

        let mut state: State = match serde_json::from_slice(&state_bytes) {
            Ok(s) => s,
            Err(e) => return SidecarStep::Failed(format!("invalid state: {e}")),
        };

        let pending = std::mem::take(&mut state.pending);
        let mut next_reqs = Vec::new();
        let mut next_ops = Vec::new();

        for (id, op) in pending {
            let Some(resp) = responses.iter().find(|r| r.id == id) else {
                continue;
            };
            let ok = resp.error.is_none() && resp.status == 200;

            match op {
                PendingOp::OpenSubtitlesLogin => {
                    if ok {
                        state.os_session_bearer =
                            providers::opensubtitles::parse_login_token(&resp.body);
                    }
                    let r = providers::opensubtitles::build_search_request(
                        0,
                        &target,
                        &state.languages,
                    );
                    queue_req(
                        &mut state,
                        &mut next_reqs,
                        &mut next_ops,
                        r,
                        PendingOp::OpenSubtitlesSearch,
                    );
                }
                PendingOp::OpenSubtitlesSearch => {
                    if ok {
                        let found = providers::opensubtitles::parse_search_response(
                            &resp.body,
                            &target.file_name,
                            &state.languages,
                            state.os_session_bearer.as_deref(),
                        );
                        state.candidates.extend(found);
                    }
                }
                PendingOp::OpenSubtitlesDownloadLink { candidate } => {
                    if ok
                        && let Some(link) =
                            providers::opensubtitles::parse_download_link(&resp.body)
                    {
                        let mut resolved = candidate;
                        resolved.download_url = Some(link);
                        if let Some(r) = build_download_req(0, &resolved) {
                            state.fetch_started = true;
                            queue_req(
                                &mut state,
                                &mut next_reqs,
                                &mut next_ops,
                                r,
                                PendingOp::FetchFile {
                                    candidate: resolved,
                                },
                            );
                        }
                    }
                }
                PendingOp::SubDlSearch => {
                    if ok {
                        state.candidates.extend(providers::subdl::parse_search_response(
                            &resp.body,
                            &target.file_name,
                            &state.languages,
                        ));
                    }
                }
                PendingOp::SubsourceSearchMovie => {
                    if ok
                        && let Some(link_name) =
                            providers::subsource::parse_search_movie(&resp.body)
                    {
                        let r = providers::subsource::build_get_movie_request(
                            0,
                            &link_name,
                            &state.languages,
                        );
                        queue_req(
                            &mut state,
                            &mut next_reqs,
                            &mut next_ops,
                            r,
                            PendingOp::SubsourceGetMovie { link_name },
                        );
                    }
                }
                PendingOp::SubsourceGetMovie { link_name } => {
                    if ok {
                        let matches = providers::subsource::parse_get_movie(
                            &resp.body,
                            &target.file_name,
                            &state.languages,
                        );
                        for lang in state.languages.clone() {
                            if let Some((l, sub_id, score, flags)) =
                                matches.iter().find(|m| m.0 == lang).cloned()
                            {
                                let r = providers::subsource::build_get_sub_request(
                                    0, &link_name, &l, &sub_id,
                                );
                                queue_req(
                                    &mut state,
                                    &mut next_reqs,
                                    &mut next_ops,
                                    r,
                                    PendingOp::SubsourceGetSub {
                                        lang: l,
                                        release_score: score,
                                        flags,
                                    },
                                );
                            }
                        }
                    }
                }
                PendingOp::SubsourceGetSub {
                    lang,
                    release_score,
                    flags,
                } => {
                    if ok
                        && let Some(c) = providers::subsource::parse_get_sub_candidate(
                            &resp.body,
                            &lang,
                            release_score,
                            flags,
                        )
                    {
                        state.candidates.push(c);
                    }
                }
                PendingOp::SubvaultLookupShow => {
                    if ok
                        && let Some(uid) = providers::subvault::parse_show_unique_id(&resp.body)
                    {
                        for lang in state.languages.clone() {
                            if let Some(r) = providers::subvault::build_subtitles_request(
                                0, &uid, &target, &lang,
                            ) {
                                queue_req(
                                    &mut state,
                                    &mut next_reqs,
                                    &mut next_ops,
                                    r,
                                    PendingOp::SubvaultList { lang },
                                );
                            }
                        }
                    }
                }
                PendingOp::SubvaultList { lang } => {
                    if ok {
                        state.candidates.extend(
                            providers::subvault::parse_subtitles_response(
                                &resp.body,
                                &target.file_name,
                                &lang,
                            ),
                        );
                    }
                }
                PendingOp::JimakuSearchEntry => {
                    if ok && let Some(entry_id) = providers::jimaku::parse_entry_id(&resp.body) {
                        let (_, ep) = season_episode(&target);
                        let r = providers::jimaku::build_files_request(0, entry_id, ep.as_deref());
                        queue_req(
                            &mut state,
                            &mut next_reqs,
                            &mut next_ops,
                            r,
                            PendingOp::JimakuListFiles,
                        );
                    }
                }
                PendingOp::JimakuListFiles => {
                    if ok {
                        state.candidates.extend(providers::jimaku::parse_files_response(
                            &resp.body,
                            &target.file_name,
                        ));
                    }
                }
                PendingOp::AnimeToshoSearch => {
                    if ok {
                        state.candidates.extend(
                            providers::animetosho::parse_search_response(
                                &resp.body,
                                &target,
                                &state.languages,
                            ),
                        );
                    }
                }
                PendingOp::BsPlayerLogin => {
                    if ok
                        && let Some(token) = providers::bsplayer::parse_login_token(&resp.body)
                        && let Some(r) = providers::bsplayer::build_search_request(
                            0,
                            &token,
                            &target,
                            &state.languages,
                        )
                    {
                        queue_req(
                            &mut state,
                            &mut next_reqs,
                            &mut next_ops,
                            r,
                            PendingOp::BsPlayerSearch,
                        );
                    }
                }
                PendingOp::BsPlayerSearch => {
                    if ok {
                        state.candidates.extend(
                            providers::bsplayer::parse_search_response(
                                &resp.body,
                                &target.file_name,
                                &state.languages,
                            ),
                        );
                    }
                }
                PendingOp::AssrtSearch => {
                    if ok {
                        for sub_id in providers::assrt::parse_search_sub_ids(&resp.body) {
                            let r = providers::assrt::build_detail_request(0, sub_id);
                            queue_req(
                                &mut state,
                                &mut next_reqs,
                                &mut next_ops,
                                r,
                                PendingOp::AssrtDetail,
                            );
                        }
                    }
                }
                PendingOp::AssrtDetail => {
                    if ok {
                        state.candidates.extend(providers::assrt::parse_detail_response(
                            &resp.body,
                            &target.file_name,
                            &state.languages,
                        ));
                    }
                }
                PendingOp::WizdomSearch => {
                    if ok {
                        state.candidates.extend(providers::wizdom::parse_search_response(
                            &resp.body,
                            &target.file_name,
                        ));
                    }
                }
                PendingOp::NapiprojektFetch => {
                    if ok && let Some(c) = providers::napiprojekt::parse_response(&resp.body) {
                        state.candidates.push(c);
                    }
                }
                PendingOp::ShooterFetch => {
                    if ok {
                        state.candidates.extend(providers::shooter::parse_response(
                            &resp.body,
                            &state.languages,
                        ));
                    }
                }
                PendingOp::FetchFile { candidate } => {
                    if ok
                        && !resp.body.is_empty()
                        && let Some((ext, bytes)) =
                            archive::extract_subtitle_payload(&resp.body, &candidate.extension)
                    {
                        state.completed.push(CompletedFile {
                            language: candidate.language,
                            extension: ext,
                            flags: candidate.flags,
                            content: bytes,
                        });
                    }
                }
            }
        }

        // If all search/login/detail phases finished and we haven't started fetching winners yet:
        if next_reqs.is_empty() && !state.fetch_started && !state.os_download_requested {
            let winners = pick_best_per_language(&state.candidates, &state.languages);
            for winner in winners {
                if let Some(content) = winner.direct_content.clone() {
                    state.completed.push(CompletedFile {
                        language: winner.language,
                        extension: winner.extension,
                        flags: winner.flags,
                        content,
                    });
                } else if let Some(file_id) = winner.file_id
                    && winner.download_url.is_none()
                {
                    state.os_download_requested = true;
                    let r = providers::opensubtitles::build_download_link_request(
                        0,
                        file_id,
                        winner.session_bearer.clone(),
                    );
                    queue_req(
                        &mut state,
                        &mut next_reqs,
                        &mut next_ops,
                        r,
                        PendingOp::OpenSubtitlesDownloadLink { candidate: winner },
                    );
                } else if let Some(r) = build_download_req(0, &winner) {
                    state.fetch_started = true;
                    queue_req(
                        &mut state,
                        &mut next_reqs,
                        &mut next_ops,
                        r,
                        PendingOp::FetchFile { candidate: winner },
                    );
                }
            }
        }

        if next_reqs.is_empty() {
            return finalize_step(state);
        }

        state.pending = next_ops;
        match encode_state(&state) {
            Ok(bytes) => SidecarStep::Need(SidecarNeedMore {
                requests: next_reqs,
                state: bytes,
            }),
            Err(e) => SidecarStep::Failed(e),
        }
    }
}

#[cfg(target_arch = "wasm32")]
export_sidecar!(Babel);

#[cfg(test)]
mod tests {
    use super::*;

    fn base_target(hosts: Vec<&str>, creds: Vec<&str>, langs: Vec<&str>) -> SidecarTarget {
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
            napiprojekt_hash: Some("0123456789abcdef0123456789abcdef".into()),
            shooter_hash: Some("aa;bb;cc;dd".into()),
            ed2k_hash: Some("deadbeef".into()),
            allowed_hosts: hosts.into_iter().map(str::to_owned).collect(),
            available_credentials: creds.into_iter().map(str::to_owned).collect(),
            existing: vec![],
            requested_languages: langs.into_iter().map(str::to_owned).collect(),
            requested_kinds: vec![AssetKind::Subtitle],
        }
    }

    fn resp(id: u32, status: u16, body: Vec<u8>) -> SidecarHttpResponse {
        SidecarHttpResponse {
            id,
            status,
            headers: vec![],
            body,
            error: None,
        }
    }

    #[test]
    fn opensubtitles_vip_login_flow_attaches_session_bearer() {
        let target = base_target(
            vec!["api.opensubtitles.com", "dl.opensubtitles.com"],
            vec![
                "opensubtitles",
                "opensubtitles_username",
                "opensubtitles_password",
            ],
            vec!["en"],
        );
        let SidecarStep::Need(n1) = Babel::fetch_sidecars(target.clone(), vec![], vec![]) else {
            panic!("expected login request");
        };
        assert_eq!(n1.requests.len(), 1);
        assert!(n1.requests[0].url.ends_with("/login"));
        assert_eq!(n1.requests[0].credentials.len(), 3);

        let SidecarStep::Need(n2) = Babel::fetch_sidecars(
            target.clone(),
            vec![resp(n1.requests[0].id, 200, br#"{"token":"jwt-123"}"#.to_vec())],
            n1.state,
        ) else {
            panic!("expected search request");
        };
        assert!(n2.requests[0].url.contains("/subtitles?"));

        let search = serde_json::json!({
            "data": [{
                "attributes": {
                    "language": "en",
                    "download_count": 50,
                    "moviehash_match": true,
                    "files": [{ "file_id": 99, "file_name": "Dune.2021.1080p.en.srt" }]
                }
            }]
        })
        .to_string()
        .into_bytes();
        let SidecarStep::Need(n3) = Babel::fetch_sidecars(
            target.clone(),
            vec![resp(n2.requests[0].id, 200, search)],
            n2.state,
        ) else {
            panic!("expected download link request");
        };
        assert!(n3.requests[0].url.ends_with("/download"));
        assert_eq!(n3.requests[0].session_bearer.as_deref(), Some("jwt-123"));

        let dl = serde_json::json!({ "link": "https://dl.opensubtitles.com/99.srt" })
            .to_string()
            .into_bytes();
        let SidecarStep::Need(n4) = Babel::fetch_sidecars(
            target.clone(),
            vec![resp(n3.requests[0].id, 200, dl)],
            n3.state,
        ) else {
            panic!("expected file download");
        };
        assert_eq!(n4.requests[0].url, "https://dl.opensubtitles.com/99.srt");

        let srt = b"1\n00:00:01,000 --> 00:00:02,000\nVIP sub\n";
        let SidecarStep::Done(files) = Babel::fetch_sidecars(
            target,
            vec![resp(n4.requests[0].id, 200, srt.to_vec())],
            n4.state,
        ) else {
            panic!("expected done");
        };
        assert_eq!(files.len(), 1);
        assert_eq!(files[0].content, srt);
    }

    #[test]
    fn napiprojekt_returns_direct_base64_srt() {
        let target = base_target(vec!["napiprojekt.pl"], vec![], vec!["pl"]);
        let SidecarStep::Need(n1) = Babel::fetch_sidecars(target.clone(), vec![], vec![]) else {
            panic!("expected napiprojekt POST");
        };
        assert_eq!(n1.requests.len(), 1);
        assert_eq!(n1.requests[0].url, "https://napiprojekt.pl/api/api-napiprojekt3.php");
        let xml = b"<result><status>success</status><subtitles><content>SGVsbG8gUEw=</content></subtitles></result>";
        let SidecarStep::Done(files) = Babel::fetch_sidecars(
            target,
            vec![resp(n1.requests[0].id, 200, xml.to_vec())],
            n1.state,
        ) else {
            panic!("expected direct done");
        };
        assert_eq!(files.len(), 1);
        assert_eq!(files[0].language.as_deref(), Some("pl"));
        assert_eq!(files[0].content, b"Hello PL");
    }

    #[test]
    fn skips_when_requested_languages_already_exist() {
        let mut target = base_target(vec!["api.opensubtitles.com"], vec!["opensubtitles"], vec!["en"]);
        target.existing.push(ExistingSidecar {
            kind: AssetKind::Subtitle,
            language: Some("en".into()),
            extension: "srt".into(),
            qualifiers: vec![],
        });
        assert!(matches!(
            Babel::fetch_sidecars(target, vec![], vec![]),
            SidecarStep::Done(files) if files.is_empty()
        ));
    }

    #[test]
    fn parses_all_provider_formats() {
        let target = base_target(vec![], vec![], vec!["en", "ja", "he", "zh-cn"]);

        // SubDL
        let subdl_body = br#"{"subtitles":[{"lang":"english","release_name":"Dune.2021.1080p","url":"/123.zip","hi":true,"download_count":42}]}"#;
        let subdl = providers::subdl::parse_search_response(subdl_body, &target.file_name, &target.languages_or_default());
        assert_eq!(subdl.len(), 1);
        assert_eq!(subdl[0].download_url.as_deref(), Some("https://dl.subdl.com/subtitle/123.zip"));

        // Subvault
        let sv_body = br#"{"matchingSubtitles":[{"subtitleId":"abc-1","version":"Dune.2021.1080p","hearingImpaired":false,"downloadCount":10}]}"#;
        let sv = providers::subvault::parse_subtitles_response(sv_body, &target.file_name, "en");
        assert_eq!(sv.len(), 1);
        assert!(sv[0].download_url.as_deref().unwrap().contains("abc-1"));

        // Jimaku
        let jk_body = br#"[{"name":"ep01.ass","url":"https://jimaku.cc/files/ep01.ass"}]"#;
        let jk = providers::jimaku::parse_files_response(jk_body, &target.file_name);
        assert_eq!(jk.len(), 1);
        assert_eq!(jk[0].extension, "ass");

        // AnimeTosho
        let at_body = br#"{"title":"Show 01","files":[{"filename":"Show.01.1080p.mkv","attachments":[{"type":"subtitle","lang":"eng","filename":"en.ass","url":"https://storage.animetosho.org/s/1"}]}]}"#;
        let at = providers::animetosho::parse_search_response(at_body, &target, &["en".into()]);
        assert_eq!(at.len(), 1);
        assert!(at[0].hash_match);

        // BSplayer SOAP
        let bs_xml = br#"<response><item><subDownloadLink>https://api.bsplayer-subtitles.com/dl/1.gz</subDownloadLink><subLang>eng</subLang><subName>Dune.2021.1080p</subName><subFormat>srt</subFormat><subRating>5</subRating></item></response>"#;
        let bs = providers::bsplayer::parse_search_response(bs_xml, &target.file_name, &["en".into()]);
        assert_eq!(bs.len(), 1);

        // Assrt
        let assrt_body = br#"{"sub":{"subs":[{"id":1,"filename":"Dune.ass","native_name":"Dune","url":"https://api.assrt.net/dl/1.zip","vote_score":9}]}}"#;
        let assrt = providers::assrt::parse_detail_response(assrt_body, &target.file_name, &["zh-cn".into()]);
        assert_eq!(assrt.len(), 1);

        // Wizdom
        let wz_body = br#"[{"id":555,"versioname":"Dune.2021.1080p","score":8}]"#;
        let wz = providers::wizdom::parse_search_response(wz_body, &target.file_name);
        assert_eq!(wz.len(), 1);
        assert_eq!(wz[0].language, "he");

        // Shooter
        let sh_body = br#"[{"Files":[{"Ext":"srt","Link":"https://www.shooter.cn/dl/1.srt"}]}]"#;
        let sh = providers::shooter::parse_response(sh_body, &["zh-cn".into()]);
        assert_eq!(sh.len(), 1);
        assert_eq!(sh[0].language, "zh-cn");
    }

    trait LangsExt {
        fn languages_or_default(&self) -> Vec<String>;
    }
    impl LangsExt for SidecarTarget {
        fn languages_or_default(&self) -> Vec<String> {
            desired_languages(self)
        }
    }
}
