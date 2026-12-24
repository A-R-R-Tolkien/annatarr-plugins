//! TMDB v3 TV lookup. The host attaches the bearer token and handles all I/O.
use annatarr_plugin_sdk::{HttpRequest, MediaItem};
use serde::Deserialize;
use serde_json::Value;

use crate::metadata::{
    EpisodeEntry, SearchHit, SearchPage, ShowDetails, ShowMetadataProvider, encode_query,
};

#[derive(Deserialize)]
struct Season {
    season_number: u32,
    episodes: Vec<Episode>,
}

#[derive(Deserialize)]
struct Episode {
    episode_number: u32,
    name: Option<String>,
    air_date: Option<String>,
}

pub struct TmdbShow {
    language: Option<String>,
}

impl TmdbShow {
    pub fn from_settings() -> Self {
        Self {
            language: annatarr_plugin_sdk::setting("language").filter(|s| s != "provider"),
        }
    }

    fn url(&self, path: String) -> String {
        let mut url = format!("https://api.themoviedb.org/3/{path}");
        if let Some(lang) = &self.language {
            url.push(if path.contains('?') { '&' } else { '?' });
            url.push_str(&format!("language={}", encode_query(lang)));
        }
        url
    }
}

impl ShowMetadataProvider for TmdbShow {
    fn name(&self) -> &'static str {
        "TMDB"
    }

    fn id_key(&self) -> &'static str {
        "tmdb_id"
    }

    fn id_label(&self) -> &'static str {
        "TMDB"
    }

    fn build_request(&self, id: u32, url: String) -> HttpRequest {
        HttpRequest {
            id,
            url,
            headers: vec![("Accept".into(), "application/json".into())],
            credential: Some("tmdb".into()),
        }
    }

    fn search_url(&self, item: &MediaItem) -> String {
        self.url(format!("search/tv?query={}", encode_query(&item.title)))
    }

    fn details_url(&self, id: u64) -> String {
        self.url(format!("tv/{id}?append_to_response=external_ids"))
    }

    fn season_url(&self, show_id: u64, season: u32) -> Option<String> {
        Some(self.url(format!("tv/{show_id}/season/{season}")))
    }

    fn parse_search(&self, body: &[u8]) -> Result<SearchPage, String> {
        let data: Value =
            serde_json::from_slice(body).map_err(|_| "Invalid TMDB response".to_owned())?;
        let hits = data["results"]
            .as_array()
            .ok_or("Missing TMDB results")?
            .iter()
            .filter_map(|row| {
                let id = row["id"].as_u64()?;
                let names = ["name", "original_name"]
                    .iter()
                    .filter_map(|k| row[k].as_str().map(str::to_owned))
                    .collect();
                Some(SearchHit { id, names })
            })
            .collect();
        let has_more_pages = data["total_pages"].as_u64().unwrap_or(1) > 1;
        Ok(SearchPage {
            hits,
            has_more_pages,
        })
    }

    fn parse_details(&self, body: &[u8]) -> Result<ShowDetails, String> {
        let data: Value =
            serde_json::from_slice(body).map_err(|_| "Invalid TMDB response".to_owned())?;
        let id = data["id"].as_u64().ok_or("Missing TMDB series ID")?;
        let pending_seasons = data["seasons"]
            .as_array()
            .ok_or("Missing TMDB seasons")?
            .iter()
            .filter_map(|s| {
                s["season_number"]
                    .as_u64()
                    .and_then(|n| u32::try_from(n).ok())
            })
            .collect();
        let network = data["networks"].as_array().map(|list| {
            list.iter()
                .filter_map(|v| v["name"].as_str())
                .collect::<Vec<_>>()
                .join(", ")
        });
        let genres = data["genres"]
            .as_array()
            .map(|list| {
                list.iter()
                    .filter_map(|v| v["name"].as_str().map(str::to_owned))
                    .collect()
            })
            .unwrap_or_default();

        Ok(ShowDetails {
            id,
            tmdb_id: Some(id),
            tvdb_id: data["external_ids"]["tvdb_id"].as_u64(),
            status: data["status"].as_str().map(str::to_owned),
            overview: data["overview"].as_str().map(str::to_owned),
            first_air_date: data["first_air_date"].as_str().map(str::to_owned),
            poster_path: data["poster_path"].as_str().map(str::to_owned),
            network,
            genres,
            pending_seasons,
            ..ShowDetails::default()
        })
    }

    fn parse_season(&self, expected_season: u32, body: &[u8]) -> Result<Vec<EpisodeEntry>, String> {
        let season: Season =
            serde_json::from_slice(body).map_err(|_| "Invalid TMDB response".to_owned())?;
        if season.season_number != expected_season {
            return Err("Unexpected TMDB season".into());
        }
        Ok(season
            .episodes
            .into_iter()
            .map(|ep| EpisodeEntry {
                season: expected_season,
                episode: ep.episode_number,
                name: ep.name,
                air_date: ep.air_date,
            })
            .collect())
    }
}
