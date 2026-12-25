//! Reference movie plugin for `annatarr`.
//!
//! Pure WASM component with zero IO: declares the `movie` schema, parses movie
//! release names, matches monitored movies with year validation, evaluates
//! upgrades, and drives a multi-step sans-IO TMDB metadata enrichment state machine.

pub mod certifications;
mod metadata;
#[allow(dead_code)]
#[path = "../../provider.rs"]
mod provider;
mod radarr;
mod tmdb;
use annatarr_plugin_sdk::release;

use annatarr_plugin_sdk::{
    Action, FileInfo, HttpResponse, MatchDecision, MatchResult, MediaItem, MediaPlugin,
    MediaSchema, ParsedRelease, PropertyBuilder, ReleaseEntry, Step, Verdict,
    best_existing_quality, compare_quality, export_plugin, get_int, get_text, log, meets_cutoff,
    normalize_title,
};

use crate::metadata::MovieMetadataProvider;
use crate::radarr::RadarrMovie;
use crate::tmdb::TmdbMovie;

/// Movie plugin implementation.
pub struct MoviePlugin;

/// Video resolution tier ordered from lowest to highest quality.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Resolution {
    P720,
    P1080,
    P2160,
}

impl std::fmt::Display for Resolution {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::P720 => write!(f, "720p"),
            Self::P1080 => write!(f, "1080p"),
            Self::P2160 => write!(f, "2160p"),
        }
    }
}

/// Video source/file type ordered from lowest to highest quality.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum VideoFileType {
    Webdl,
    Bluray,
    Remux,
}

impl std::fmt::Display for VideoFileType {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Webdl => write!(f, "webdl"),
            Self::Bluray => write!(f, "bluray"),
            Self::Remux => write!(f, "remux"),
        }
    }
}

impl VideoFileType {
    const PRIORITY: [Self; 3] = [Self::Remux, Self::Bluray, Self::Webdl];

    const fn tokens(self) -> &'static [&'static str] {
        match self {
            Self::Remux => &["remux", "bdremux"],
            Self::Bluray => &["bluray", "blu-ray", "bdrip", "brrip"],
            Self::Webdl => &["web-dl", "webdl", "webrip", "web"],
        }
    }

    pub fn detect(title: &str) -> Self {
        Self::PRIORITY
            .into_iter()
            .find(|ft| release::token(title, ft.tokens()).is_some())
            .unwrap_or(Self::Webdl)
    }
}

/// Error returned when constructing an unsupported [`VideoQuality`] combination.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VideoQualityError {
    UnsupportedCombination {
        resolution: Resolution,
        file_type: VideoFileType,
    },
}

impl std::fmt::Display for VideoQualityError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::UnsupportedCombination {
                resolution,
                file_type,
            } => write!(
                f,
                "unsupported video quality combination: {resolution} with {file_type}"
            ),
        }
    }
}

impl std::error::Error for VideoQualityError {}

/// Validated combination of [`Resolution`] and [`VideoFileType`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct VideoQuality {
    resolution: Resolution,
    file_type: VideoFileType,
}

impl VideoQuality {
    pub fn new(
        resolution: Resolution,
        file_type: VideoFileType,
    ) -> Result<Self, VideoQualityError> {
        if matches!((resolution, file_type), (Resolution::P720, VideoFileType::Remux)) {
            return Err(VideoQualityError::UnsupportedCombination {
                resolution,
                file_type,
            });
        }
        Ok(Self {
            resolution,
            file_type,
        })
    }

    pub fn resolution(self) -> Resolution {
        self.resolution
    }

    pub fn file_type(self) -> VideoFileType {
        self.file_type
    }

    pub fn as_str(self) -> &'static str {
        match (self.resolution, self.file_type) {
            (Resolution::P2160, VideoFileType::Remux) => "2160p-remux",
            (Resolution::P2160, VideoFileType::Bluray) => "2160p-bluray",
            (Resolution::P2160, VideoFileType::Webdl) => "2160p-webdl",
            (Resolution::P1080, VideoFileType::Bluray | VideoFileType::Remux) => "1080p-bluray",
            (Resolution::P1080, VideoFileType::Webdl) => "1080p-webdl",
            (Resolution::P720, VideoFileType::Bluray) => "720p-bluray",
            (Resolution::P720, VideoFileType::Webdl) => "720p-webdl",
            (Resolution::P720, VideoFileType::Remux) => {
                unreachable!("validated in VideoQuality::new")
            }
        }
    }
}

impl std::fmt::Display for VideoQuality {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

fn resolution(title: &str) -> Option<(usize, Resolution)> {
    let (offset, token) = release::token(title, &["2160p", "4k", "1080p", "720p"])?;
    let res = match token {
        "2160p" | "4k" => Resolution::P2160,
        "1080p" => Resolution::P1080,
        "720p" => Resolution::P720,
        _ => return None,
    };
    Some((offset, res))
}

fn detect_quality(title: &str, res: Resolution) -> Result<VideoQuality, VideoQualityError> {
    VideoQuality::new(res, VideoFileType::detect(title))
}

fn clean_title(raw: &str) -> String {
    raw.replace(['.', '_'], " ")
        .trim_matches(|c: char| c.is_whitespace() || c == '-' || c == '(' || c == '[')
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

// The library disambiguates remakes with a display suffix. Providers take the year separately.
pub(crate) fn movie_title(item: &MediaItem) -> &str {
    get_int(&item.properties, "year")
        .and_then(|year| item.title.strip_suffix(&format!(" ({year})")))
        .unwrap_or(&item.title)
}

mod schema;

impl MediaPlugin for MoviePlugin {
    fn describe() -> MediaSchema {
        schema::describe()
    }
    fn describe_ui() -> String {
        schema::UI.into()
    }
    fn describe_settings() -> String {
        plugin_common::schema_common::settings(schema::PROVIDERS, schema::QUALITIES)
    }

    fn parse_release(title: &str) -> ParsedRelease {
        let mut props = PropertyBuilder::new();
        let year_match = release::movie_year(title);
        let resolution = resolution(title);
        let res_start = resolution.map(|(offset, _)| offset);
        let cut_idx = match (year_match, res_start) {
            (Some((y_idx, y)), Some(r_idx)) => {
                props = props.int("year", y);
                Some(y_idx.min(r_idx))
            }
            (Some((y_idx, y)), None) => {
                props = props.int("year", y);
                Some(y_idx)
            }
            (None, Some(r_idx)) => Some(r_idx),
            (None, None) => None,
        };

        let media_title = match cut_idx {
            Some(idx) if idx > 0 => clean_title(&title[..idx]),
            _ => clean_title(title),
        };

        ParsedRelease {
            media_title,
            quality: resolution
                .and_then(|(_, res)| detect_quality(title, res).ok())
                .map(|q| q.as_str().to_owned()),
            release_group: release::release_group(title),
            properties: props.build(),
            raw: title.to_owned(),
        }
    }

    fn match_release(release: &ReleaseEntry, library: &[MediaItem]) -> MatchResult {
        let parsed = Self::parse_release(&release.title);
        if release::find(&release.title, release::episode)
            .or_else(|| release::find(&release.title, release::cross_episode))
            .is_some()
        {
            return MatchResult {
                decision: MatchDecision::NoMatch,
                matched_item: None,
                reason: "release contains TV episode marker".to_owned(),
                parsed,
            };
        }

        let target = normalize_title(&parsed.media_title);
        if target.is_empty() {
            return MatchResult {
                decision: MatchDecision::NoMatch,
                matched_item: None,
                reason: "parsed movie title was empty".to_owned(),
                parsed,
            };
        }

        let parsed_year = get_int(&parsed.properties, "year");
        let mut matches: Vec<&MediaItem> = library
            .iter()
            .filter(|item| {
                if !item.monitored || normalize_title(movie_title(item)) != target {
                    return false;
                }
                match (parsed_year, get_int(&item.properties, "year")) {
                    (Some(py), Some(iy)) => (py - iy).abs() <= 1,
                    _ => true,
                }
            })
            .collect();

        if let Some(year) = parsed_year
            && matches
                .iter()
                .any(|item| get_int(&item.properties, "year") == Some(year))
        {
            matches.retain(|item| get_int(&item.properties, "year") == Some(year));
        }
        match matches.len() {
            0 => MatchResult {
                decision: MatchDecision::NoMatch,
                matched_item: None,
                reason: format!("no monitored movie matched '{}'", parsed.media_title),
                parsed,
            },
            1 => {
                let item = matches[0];
                log(
                    "debug",
                    &format!(
                        "matched movie release '{}' to '{}'",
                        release.title, item.title
                    ),
                );
                MatchResult {
                    decision: MatchDecision::Matched,
                    matched_item: Some(item.id),
                    reason: format!("matched monitored movie '{}'", item.title),
                    parsed,
                }
            }
            n => MatchResult {
                decision: MatchDecision::Ambiguous,
                matched_item: None,
                reason: format!("{n} monitored movies matched '{}'", parsed.media_title),
                parsed,
            },
        }
    }

    fn evaluate(
        _release: &ReleaseEntry,
        parsed: &ParsedRelease,
        item: &MediaItem,
        existing: &[FileInfo],
    ) -> Verdict {
        let schema = Self::describe();
        let Some(cand_quality) = parsed.quality.as_deref() else {
            return Verdict {
                action: Action::ManualReview,
                reason: "movie quality could not be determined".to_owned(),
            };
        };

        let default_cutoff = annatarr_plugin_sdk::setting("quality_cutoff").filter(|v| v != "none");
        let cutoff = get_text(&item.properties, "quality_cutoff")
            .filter(|v| !v.is_empty())
            .or(default_cutoff.as_deref());
        let existing_best = best_existing_quality(&schema, existing);

        match existing_best {
            None => Verdict {
                action: Action::Grab,
                reason: format!("no existing movie file; grabbing {cand_quality}"),
            },
            Some((best_label, _)) => {
                if annatarr_plugin_sdk::setting("allow_upgrades").as_deref() == Some("false") {
                    return Verdict {
                        action: Action::Skip,
                        reason: "Upgrades disabled in plugin settings".into(),
                    };
                }
                if meets_cutoff(&schema, Some(best_label), cutoff) {
                    return Verdict {
                        action: Action::Skip,
                        reason: format!(
                            "existing quality {best_label} already meets cutoff {}",
                            cutoff.unwrap_or_default()
                        ),
                    };
                }
                if compare_quality(&schema, Some(cand_quality), Some(best_label))
                    == std::cmp::Ordering::Greater
                {
                    Verdict {
                        action: Action::Upgrade,
                        reason: format!("upgrading movie from {best_label} to {cand_quality}"),
                    }
                } else {
                    Verdict {
                        action: Action::Skip,
                        reason: format!(
                            "candidate quality {cand_quality} is not an upgrade over {best_label}"
                        ),
                    }
                }
            }
        }
    }

    fn enrich_step(item: &MediaItem, state: Option<&[u8]>, responses: &[HttpResponse]) -> Step {
        match annatarr_plugin_sdk::setting("metadata_provider").as_deref() {
            Some(source @ ("radarr" | "custom")) => {
                RadarrMovie::new(source == "custom").step(item, state, responses)
            }
            _ => TmdbMovie::from_settings().step(item, state, responses),
        }
    }
}

export_plugin!(MoviePlugin);

#[cfg(test)]
mod tests {
    use annatarr_plugin_sdk::EnrichReplayHarness;

    use super::*;

    #[test]
    fn unicode_release_markers() {
        for (raw, title, year, quality) in [
            (
                "千と千尋の神隠し.2001.1080p.BluRay",
                "千と千尋の神隠し",
                Some(2001),
                "1080p-bluray",
            ),
            (
                "Amélie\u{a0}2001\u{a0}1080p\u{a0}BluRay",
                "Amélie",
                Some(2001),
                "1080p-bluray",
            ),
            (
                "Москва　2020　2160p　REMUX",
                "Москва",
                Some(2020),
                "2160p-remux",
            ),
            ("فيلم.٢٠٢٤.720p", "فيلم ٢٠٢٤", None, "720p-webdl"),
            (
                "🦊.2024.1080p.Blu-Ray-GRP",
                "🦊",
                Some(2024),
                "1080p-bluray",
            ),
            (
                "Cafe\u{301}.2024.720p.WEB-DL",
                "Cafe\u{301}",
                Some(2024),
                "720p-webdl",
            ),
        ] {
            let p = MoviePlugin::parse_release(raw);
            assert_eq!(p.media_title, title);
            assert_eq!(get_int(&p.properties, "year"), year);
            assert_eq!(p.quality.as_deref(), Some(quality));
        }
        assert!(
            MoviePlugin::parse_release("Café.2020.4K.BluRay")
                .quality
                .is_none()
        );
    }

    #[test]
    fn video_quality_rejects_720p_remux_and_preserves_ordering() {
        assert_eq!(
            VideoQuality::new(Resolution::P720, VideoFileType::Remux),
            Err(VideoQualityError::UnsupportedCombination {
                resolution: Resolution::P720,
                file_type: VideoFileType::Remux,
            })
        );
        assert_eq!(
            detect_quality("Movie.2024.720p.REMUX", Resolution::P720),
            Err(VideoQualityError::UnsupportedCombination {
                resolution: Resolution::P720,
                file_type: VideoFileType::Remux,
            })
        );
        assert!(MoviePlugin::parse_release("Movie.2024.720p.REMUX").quality.is_none());
        assert_eq!(
            MoviePlugin::parse_release("Movie.2024.2160p.BDRemux")
                .quality
                .as_deref(),
            Some("2160p-remux")
        );

        let ordered = [
            VideoQuality::new(Resolution::P720, VideoFileType::Webdl).unwrap(),
            VideoQuality::new(Resolution::P720, VideoFileType::Bluray).unwrap(),
            VideoQuality::new(Resolution::P1080, VideoFileType::Webdl).unwrap(),
            VideoQuality::new(Resolution::P1080, VideoFileType::Bluray).unwrap(),
            VideoQuality::new(Resolution::P2160, VideoFileType::Webdl).unwrap(),
            VideoQuality::new(Resolution::P2160, VideoFileType::Bluray).unwrap(),
            VideoQuality::new(Resolution::P2160, VideoFileType::Remux).unwrap(),
        ];
        for pair in ordered.windows(2) {
            assert!(pair[0] < pair[1], "expected {:?} < {:?}", pair[0], pair[1]);
        }
    }

    #[test]
    fn movie_release_patterns_positive_and_negative() {
        let cases = [
            (
                "Dune.2021.2160p.UHD.BluRay.REMUX.HEVC-FraMeSToR",
                "Dune",
                Some(2021),
                Some("2160p-remux"),
                Some("FraMeSToR"),
            ),
            (
                "2001.A.Space.Odyssey.1968.1080p.BluRay.x264-GROUP",
                "2001 A Space Odyssey",
                Some(1968),
                Some("1080p-bluray"),
                Some("GROUP"),
            ),
            (
                "Arrival (2016) 1080p WEB-DL",
                "Arrival",
                Some(2016),
                Some("1080p-webdl"),
                None,
            ),
        ];

        for (input, exp_title, exp_year, exp_q, exp_grp) in cases {
            let parsed = MoviePlugin::parse_release(input);
            assert_eq!(parsed.media_title, exp_title, "title for {input}");
            assert_eq!(
                get_int(&parsed.properties, "year"),
                exp_year,
                "year for {input}"
            );
            assert_eq!(parsed.quality.as_deref(), exp_q, "quality for {input}");
            assert_eq!(
                parsed.release_group.as_deref(),
                exp_grp,
                "group for {input}"
            );
        }

        // Negative cases: TV marker rejected by match_release; non-year numbers ignored
        assert!(release::movie_year("Movie.1080p.WEB-DL").is_none());
        assert!(
            release::find("Dune.Prophecy.S01E01.2024.1080p.WEB-DL", release::episode).is_some()
        );
    }

    #[test]
    fn movie_match_distinguishes_years() {
        let library = vec![MediaItem {
            id: 10,
            title: "Dune (2021)".to_owned(),
            monitored: true,
            properties: PropertyBuilder::new().int("year", 2021).build(),
        }];

        let old = ReleaseEntry {
            id: 1,
            title: "Dune.1984.1080p.BluRay".to_owned(),
            link: "https://example.com/1".to_owned(),
            published: "2026-11-26T00:00:00Z".to_owned(),
            indexer: "test".to_owned(),
            size_bytes: None,
        };
        assert_eq!(
            MoviePlugin::match_release(&old, &library).decision,
            MatchDecision::NoMatch
        );

        let new = ReleaseEntry {
            id: 2,
            title: "Dune.2021.2160p.BluRay.REMUX-FraMeSToR".to_owned(),
            link: "https://example.com/2".to_owned(),
            published: "2026-11-26T00:00:00Z".to_owned(),
            indexer: "test".to_owned(),
            size_bytes: None,
        };
        let matched = MoviePlugin::match_release(&new, &library);
        assert_eq!(matched.decision, MatchDecision::Matched);
        assert_eq!(matched.matched_item, Some(10));
    }

    #[test]
    fn lookup_previews_candidates_then_uses_selected_id() {
        let mut item = MediaItem {
            id: 0,
            title: "Dune".into(),
            monitored: false,
            properties: vec![],
        };
        let (props,requests)=EnrichReplayHarness::run::<MoviePlugin,_>(&item,3,|req|HttpResponse{
            id:req.id,status:200,error:None,
            body:br#"{"results":[{"id":841,"title":"Dune","release_date":"1984-12-14"},{"id":438631,"title":"Dune","release_date":"2021-10-22"}]}"#.to_vec()
        }).unwrap();
        assert_eq!(requests.len(), 1);
        let results = annatarr_plugin_sdk::get_strings(&props, "match_candidates").unwrap();
        assert_eq!(results.len(), 2);
        assert!(results[0].contains("1984") && results[1].contains("2021"));
        item.properties = PropertyBuilder::new().text("tmdb_id", "438631").build();
        let (preview, requests) = EnrichReplayHarness::run::<MoviePlugin, _>(&item, 3, |req| {
            assert!(
                req.url
                    .ends_with("/movie/438631?append_to_response=reviews,credits,release_dates,videos")
            );
            HttpResponse {
                id: req.id,
                status: 200,
                error: None,
                body: br#"{"id":438631,"runtime":155}"#.to_vec(),
            }
        })
        .unwrap();
        assert_eq!(requests.len(), 1);
        assert_eq!(get_int(&preview, "runtime"), Some(155));
    }

    #[test]
    fn tmdb_enrichment_replay_harness_succeeds() {
        let item = MediaItem {
            id: 1,
            title: "Dune (2021)".to_owned(),
            monitored: true,
            properties: PropertyBuilder::new().int("year", 2021).build(),
        };

        let (props, requests) = EnrichReplayHarness::run::<MoviePlugin, _>(&item, 4, |req| {
            if req.url.contains("/search/movie") {
                assert!(req.url.contains("query=Dune&year=2021"));
                HttpResponse {
                    id: req.id,
                    status: 200,
                    body: br#"{"results":[{"id":438631,"title":"Dune","release_date":"2021-10-22"}]}"#.to_vec(),
                    error: None,
                }
            } else if req.url.contains("/movie/438631?append_to_response=reviews,credits,release_dates,videos") {
                HttpResponse {
                    id: req.id,
                    status: 200,
                    body: br#"{"id":438631,"imdb_id":"tt1160419","poster_path":"/movie.jpg","backdrop_path":"/scene.jpg","vote_average":8.2,"vote_count":12,"credits":{"cast":[{"name":"Actor","character":"Hero","profile_path":"/face.jpg"}]},"reviews":{"results":[{"author":"Ada","content":"Great!"}]},"runtime":155,"overview":"Paul Atreides arrives on Arrakis.","release_date":"2021-10-22"}"#.to_vec(),
                    error: None,
                }
            } else {
                HttpResponse {
                    id: req.id,
                    status: 404,
                    body: Vec::new(),
                    error: None,
                }
            }
        })
        .expect("enrichment replay should succeed");

        assert_eq!(requests.len(), 2);
        assert_eq!(requests[0].round, 0);
        assert_eq!(requests[0].request.credential.as_deref(), Some("tmdb"));
        assert!(requests[0].request.url.contains("query=Dune&year=2021"));
        assert_eq!(requests[1].round, 1);
        assert_eq!(
            requests[1].request.url,
            "https://api.themoviedb.org/3/movie/438631?append_to_response=reviews,credits,release_dates,videos"
        );

        assert_eq!(get_text(&props, "tmdb_id"), Some("438631"));
        assert_eq!(get_text(&props, "imdb_id"), Some("tt1160419"));
        assert_eq!(get_text(&props, "backdrop_path"), Some("/scene.jpg"));
        assert_eq!(get_int(&props, "tmdb_votes"), Some(12));
        assert!(
            annatarr_plugin_sdk::get_strings(&props, "tmdb_credits").unwrap()[0]
                .contains("/face.jpg")
        );
        assert_eq!(
            annatarr_plugin_sdk::get_strings(&props, "tmdb_reviews").unwrap()[0],
            "Ada\nGreat!"
        );
        assert_eq!(get_text(&props, "poster_path"), Some("/movie.jpg"));
        assert_eq!(get_int(&props, "runtime"), Some(155));
        assert_eq!(
            get_text(&props, "overview"),
            Some("Paul Atreides arrives on Arrakis.")
        );
    }
}
