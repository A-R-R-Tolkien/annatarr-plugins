use annatarr_plugin_sdk::{HttpRequest, MediaItem};
use serde::Deserialize;

use crate::metadata::{
    EpisodeEntry, SearchHit, SearchPage, ShowDetails, ShowMetadataProvider, encode_query,
};
use crate::provider;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Search {
    tvdb_id: u64,
    title: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Episode {
    season_number: u32,
    episode_number: Option<u32>,
    title: Option<String>,
    air_date: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Skyhook {
    tvdb_id: u64,
    tmdb_id: Option<u64>,
    overview: Option<String>,
    status: Option<String>,
    first_aired: Option<String>,
    network: Option<String>,
    #[serde(default)]
    genres: Vec<String>,
    episodes: Vec<Episode>,
}

pub struct SkyhookShow {
    custom: bool,
}

impl SkyhookShow {
    const BASE: &'static str = "skyhook.sonarr.tv";

    pub fn new(custom: bool) -> Self {
        Self { custom }
    }

    fn base(&self) -> String {
        provider::origin(self.custom, Self::BASE)
    }
}

impl ShowMetadataProvider for SkyhookShow {
    fn name(&self) -> &'static str {
        "Skyhook"
    }

    fn id_key(&self) -> &'static str {
        "tvdb_id"
    }

    fn id_label(&self) -> &'static str {
        "TVDB"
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
            "{}/v1/tvdb/search/en/?term={}",
            self.base(),
            encode_query(&item.title)
        )
    }

    fn details_url(&self, id: u64) -> String {
        format!("{}/v1/tvdb/shows/en/{id}", self.base())
    }

    fn parse_search(&self, body: &[u8]) -> Result<SearchPage, String> {
        let shows: Vec<Search> =
            serde_json::from_slice(body).map_err(|_| "Invalid metadata response".to_owned())?;
        let hits = shows
            .into_iter()
            .map(|s| SearchHit {
                id: s.tvdb_id,
                names: vec![s.title],
            })
            .collect();
        Ok(SearchPage {
            hits,
            has_more_pages: false,
        })
    }

    fn parse_details(&self, body: &[u8]) -> Result<ShowDetails, String> {
        let show: Skyhook =
            serde_json::from_slice(body).map_err(|_| "Invalid metadata response".to_owned())?;
        let episodes = show
            .episodes
            .into_iter()
            .filter_map(|e| {
                Some(EpisodeEntry {
                    season: e.season_number,
                    episode: e.episode_number?,
                    name: e.title,
                    air_date: e.air_date,
                })
            })
            .collect();
        Ok(ShowDetails {
            id: show.tvdb_id,
            tvdb_id: Some(show.tvdb_id),
            tmdb_id: show.tmdb_id.filter(|v| *v > 0),
            overview: show.overview,
            status: show.status,
            first_air_date: show.first_aired,
            network: show.network,
            genres: show.genres,
            episodes,
            ..ShowDetails::default()
        })
    }
}
