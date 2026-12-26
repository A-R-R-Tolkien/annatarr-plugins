use annatarr_plugin_sdk::{HttpRequest, MediaItem};
use serde::Deserialize;

use crate::metadata::{
    EpisodeEntry, SearchHit, SearchPage, ShowDetails, ShowMetadataProvider, encode_query,
};
use crate::provider;

fn deserialize_null_default<'de, D, T>(deserializer: D) -> Result<T, D::Error>
where
    T: Default + Deserialize<'de>,
    D: serde::Deserializer<'de>,
{
    Ok(Option::deserialize(deserializer)?.unwrap_or_default())
}

fn date_prefix(raw: String) -> Option<String> {
    let trimmed = raw.trim();
    trimmed.get(..10).map(str::to_owned).or_else(|| {
        (!trimmed.is_empty()).then(|| trimmed.to_owned())
    })
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Search {
    #[serde(
        default,
        alias = "TvdbId",
        deserialize_with = "deserialize_null_default"
    )]
    tvdb_id: u64,
    #[serde(
        default,
        alias = "Title",
        deserialize_with = "deserialize_null_default"
    )]
    title: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Episode {
    #[serde(default, alias = "SeasonNumber")]
    season_number: Option<u32>,
    #[serde(default, alias = "EpisodeNumber")]
    episode_number: Option<u32>,
    #[serde(default, alias = "Title")]
    title: Option<String>,
    #[serde(default, alias = "AirDate")]
    air_date: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Image {
    #[serde(default, alias = "CoverType")]
    cover_type: Option<String>,
    #[serde(default, alias = "Url")]
    url: Option<String>,
    #[serde(default, alias = "RemoteUrl")]
    remote_url: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Skyhook {
    #[serde(alias = "TvdbId")]
    tvdb_id: u64,
    #[serde(default, alias = "TmdbId")]
    tmdb_id: Option<u64>,
    #[serde(default, alias = "Overview")]
    overview: Option<String>,
    #[serde(default, alias = "Status")]
    status: Option<String>,
    #[serde(default, alias = "FirstAired")]
    first_aired: Option<String>,
    #[serde(default, alias = "Network")]
    network: Option<String>,
    #[serde(
        default,
        alias = "Images",
        deserialize_with = "deserialize_null_default"
    )]
    images: Vec<Image>,
    #[serde(
        default,
        alias = "Genres",
        deserialize_with = "deserialize_null_default"
    )]
    genres: Vec<String>,
    #[serde(
        default,
        alias = "Episodes",
        deserialize_with = "deserialize_null_default"
    )]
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
        let shows: Vec<Search> = serde_json::from_slice(body)
            .map_err(|err| format!("Invalid metadata response: {err}"))?;
        let hits = shows
            .into_iter()
            .filter(|s| s.tvdb_id > 0 && !s.title.trim().is_empty())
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
        let show: Skyhook = serde_json::from_slice(body)
            .map_err(|err| format!("Invalid metadata response: {err}"))?;
        let episodes = show
            .episodes
            .into_iter()
            .filter_map(|e| {
                Some(EpisodeEntry {
                    season: e.season_number?,
                    episode: e.episode_number?,
                    name: e.title.filter(|s| !s.is_empty()),
                    air_date: e.air_date.and_then(date_prefix),
                })
            })
            .collect();
        let poster_path = show
            .images
            .iter()
            .find(|i| {
                i.cover_type
                    .as_deref()
                    .is_some_and(|t| t.eq_ignore_ascii_case("poster"))
            })
            .and_then(|i| {
                i.url
                    .as_deref()
                    .or(i.remote_url.as_deref())
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(str::to_owned)
            });
        let genres = show
            .genres
            .into_iter()
            .filter(|g| !g.trim().is_empty())
            .collect();
        Ok(ShowDetails {
            id: show.tvdb_id,
            tvdb_id: Some(show.tvdb_id),
            tmdb_id: show.tmdb_id.filter(|v| *v > 0),
            overview: show.overview,
            status: show.status,
            first_air_date: show.first_aired.and_then(date_prefix),
            poster_path,
            network: show.network,
            genres,
            episodes,
            ..ShowDetails::default()
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_search_and_details_with_null_or_missing_fields() {
        let provider = SkyhookShow::new(false);

        let search_body = br#"[
            {"tvdbId": 81189, "title": "Breaking Bad"},
            {"tvdbId": null, "title": "Missing ID"},
            {"tvdbId": 99999, "title": null}
        ]"#;
        let page = provider.parse_search(search_body).unwrap();
        assert_eq!(page.hits.len(), 1);
        assert_eq!(page.hits[0].id, 81189);
        assert_eq!(page.hits[0].names, vec!["Breaking Bad"]);

        let details_nulls = br#"{
            "tvdbId": 81189,
            "tmdbId": 1396,
            "overview": "A chemistry teacher...",
            "status": "Ended",
            "firstAired": "2008-01-20T00:00:00Z",
            "network": "AMC",
            "images": null,
            "genres": null,
            "episodes": null
        }"#;
        let details = provider.parse_details(details_nulls).unwrap();
        assert_eq!(details.tvdb_id, Some(81189));
        assert_eq!(details.tmdb_id, Some(1396));
        assert_eq!(details.first_air_date.as_deref(), Some("2008-01-20"));
        assert_eq!(details.network.as_deref(), Some("AMC"));
        assert_eq!(details.poster_path, None);
        assert!(details.genres.is_empty());
        assert!(details.episodes.is_empty());

        let details_missing_episodes = br#"{
            "TvdbId": 81189,
            "Overview": "PascalCase payload",
            "FirstAired": "2008-01-20",
            "Images": [
                {"CoverType": "Banner", "Url": "https://artworks.thetvdb.com/banners/graphical/81189-g.jpg"},
                {"CoverType": "Poster", "RemoteUrl": "https://artworks.thetvdb.com/banners/posters/81189-1.jpg"}
            ],
            "Genres": ["Drama", "Crime", ""],
            "Episodes": [
                {"SeasonNumber": null, "EpisodeNumber": 1, "Title": "Bad"},
                {"SeasonNumber": 1, "EpisodeNumber": 1, "Title": "Pilot", "AirDate": "2008-01-20T00:00:00Z"}
            ]
        }"#;
        let details = provider.parse_details(details_missing_episodes).unwrap();
        assert_eq!(
            details.poster_path.as_deref(),
            Some("https://artworks.thetvdb.com/banners/posters/81189-1.jpg")
        );
        assert_eq!(details.genres, vec!["Drama", "Crime"]);
        assert_eq!(details.episodes.len(), 1);
        assert_eq!(details.episodes[0].season, 1);
        assert_eq!(details.episodes[0].episode, 1);
        assert_eq!(details.episodes[0].name.as_deref(), Some("Pilot"));
        assert_eq!(details.episodes[0].air_date.as_deref(), Some("2008-01-20"));
    }
}
