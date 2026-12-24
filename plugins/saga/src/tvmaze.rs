use annatarr_plugin_sdk::{HttpRequest, MediaItem};
use serde::Deserialize;

use crate::metadata::{
    EpisodeEntry, SearchHit, SearchPage, ShowDetails, ShowMetadataProvider, encode_query,
};

#[derive(Deserialize)]
struct Search {
    id: u64,
    name: String,
}

#[derive(Deserialize)]
struct Hit {
    show: Search,
}

#[derive(Deserialize)]
struct Episode {
    season: u32,
    number: Option<u32>,
    name: Option<String>,
    airdate: Option<String>,
}

#[derive(Deserialize)]
struct Network {
    name: String,
}

#[derive(Deserialize)]
struct Externals {
    thetvdb: Option<u64>,
}

#[derive(Deserialize)]
struct Embedded {
    episodes: Vec<Episode>,
}

#[derive(Deserialize)]
struct Maze {
    id: u64,
    summary: Option<String>,
    status: Option<String>,
    premiered: Option<String>,
    genres: Vec<String>,
    network: Option<Network>,
    #[serde(rename = "webChannel")]
    web_channel: Option<Network>,
    externals: Option<Externals>,
    _embedded: Embedded,
}

pub struct TvMazeShow;

impl TvMazeShow {
    const BASE: &'static str = "https://api.tvmaze.com";
}

impl ShowMetadataProvider for TvMazeShow {
    fn name(&self) -> &'static str {
        "TVMaze"
    }

    fn id_key(&self) -> &'static str {
        "tvmaze_id"
    }

    fn id_label(&self) -> &'static str {
        "TVMaze"
    }

    fn build_request(&self, id: u32, url: String) -> HttpRequest {
        HttpRequest {
            id,
            url,
            headers: vec![
                ("Accept".into(), "application/json".into()),
                (
                    "User-Agent".into(),
                    concat!("Annatarr/", env!("CARGO_PKG_VERSION")).into(),
                ),
            ],
            credential: None,
        }
    }

    fn search_url(&self, item: &MediaItem) -> String {
        format!(
            "{}/search/shows?q={}",
            Self::BASE,
            encode_query(&item.title)
        )
    }

    fn details_url(&self, id: u64) -> String {
        format!("{}/shows/{id}?embed=episodes", Self::BASE)
    }

    fn parse_search(&self, body: &[u8]) -> Result<SearchPage, String> {
        let hits: Vec<Hit> =
            serde_json::from_slice(body).map_err(|_| "Invalid metadata response".to_owned())?;
        Ok(SearchPage {
            hits: hits
                .into_iter()
                .map(|h| SearchHit {
                    id: h.show.id,
                    names: vec![h.show.name],
                })
                .collect(),
            has_more_pages: false,
        })
    }

    fn parse_details(&self, body: &[u8]) -> Result<ShowDetails, String> {
        let show: Maze =
            serde_json::from_slice(body).map_err(|_| "Invalid metadata response".to_owned())?;
        let summary = show.summary.map(|s| {
            regex_lite::Regex::new("<[^>]*>")
                .unwrap()
                .replace_all(&s, "")
                .into_owned()
        });
        let episodes = show
            ._embedded
            .episodes
            .into_iter()
            .filter_map(|e| {
                Some(EpisodeEntry {
                    season: e.season,
                    episode: e.number?,
                    name: e.name,
                    air_date: e.airdate,
                })
            })
            .collect();
        Ok(ShowDetails {
            id: show.id,
            tvmaze_id: Some(show.id),
            tvdb_id: show.externals.and_then(|x| x.thetvdb),
            overview: summary,
            status: show.status,
            first_air_date: show.premiered,
            network: show.network.or(show.web_channel).map(|n| n.name),
            genres: show.genres,
            episodes,
            ..ShowDetails::default()
        })
    }
}
