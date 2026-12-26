use annatarr_plugin_sdk::{HttpRequest, MediaItem};
use serde::Deserialize;

use crate::metadata::{
    EpisodeEntry, SearchHit, SearchPage, ShowDetails, ShowMetadataProvider, encode_query,
};
use crate::provider;

fn date_prefix(raw: String) -> Option<String> {
    let trimmed = raw.trim();
    trimmed
        .get(..10)
        .map(str::to_owned)
        .or_else(|| (!trimmed.is_empty()).then(|| trimmed.to_owned()))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Search {
    #[serde(default, alias = "TvdbId")]
    tvdb_id: Option<u64>,
    #[serde(default, alias = "Title")]
    title: Option<String>,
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

#[derive(Debug, Clone, Deserialize, PartialEq, Eq)]
enum ShowStatus {
    #[serde(alias = "continuing", alias = "Continuing")]
    Continuing,
    #[serde(alias = "ended", alias = "Ended")]
    Ended,
    #[serde(alias = "upcoming", alias = "Upcoming")]
    Upcoming,
    #[serde(alias = "deleted", alias = "Deleted")]
    Deleted,
    #[serde(other)]
    Unknown,
}

impl ShowStatus {
    fn as_str(&self) -> Option<&'static str> {
        match self {
            Self::Continuing => Some("Continuing"),
            Self::Ended => Some("Ended"),
            Self::Upcoming => Some("Upcoming"),
            Self::Deleted => Some("Deleted"),
            Self::Unknown => None,
        }
    }
}

#[derive(Debug, Clone, Deserialize, PartialEq, Eq)]
#[serde(from = "String")]
enum Genres {
    Crime,
    Drama,
    Mystery,
    Suspense,
    Thriller,
    Other(String),
}

impl From<String> for Genres {
    fn from(raw: String) -> Self {
        let trimmed = raw.trim();
        if trimmed.eq_ignore_ascii_case("Crime") {
            Self::Crime
        } else if trimmed.eq_ignore_ascii_case("Drama") {
            Self::Drama
        } else if trimmed.eq_ignore_ascii_case("Mystery") {
            Self::Mystery
        } else if trimmed.eq_ignore_ascii_case("Suspense") {
            Self::Suspense
        } else if trimmed.eq_ignore_ascii_case("Thriller") {
            Self::Thriller
        } else {
            Self::Other(trimmed.to_owned())
        }
    }
}

impl Genres {
    fn as_str(&self) -> &str {
        match self {
            Self::Crime => "Crime",
            Self::Drama => "Drama",
            Self::Mystery => "Mystery",
            Self::Suspense => "Suspense",
            Self::Thriller => "Thriller",
            Self::Other(s) => s.as_str(),
        }
    }
}

#[allow(dead_code)]
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(transparent)]
struct Url(String);

#[allow(dead_code)]
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Actors {
    #[serde(default, alias = "Name")]
    name: Option<String>,
    #[serde(default, alias = "Character")]
    character: Option<String>,
    #[serde(default, alias = "Image")]
    image: Option<Url>,
}

#[allow(dead_code)]
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Season {
    #[serde(default, rename = "seasonNumber", alias = "SeasonNumber")]
    number: Option<usize>,
    #[serde(default, alias = "Images")]
    images: Option<Vec<Image>>,
}

#[allow(dead_code)]
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Episode {
    #[serde(default, rename = "tvdbShowId", alias = "TvdbShowId")]
    tvdb_id: Option<u64>,
    #[serde(default, rename = "tvdbId", alias = "TvdbId", alias = "id", alias = "Id")]
    id: Option<u64>,
    #[serde(default, alias = "SeasonNumber")]
    season_number: Option<u32>,
    #[serde(default, alias = "EpisodeNumber")]
    episode_number: Option<u32>,
    #[serde(default, alias = "Title")]
    title: Option<String>,
    #[serde(default, alias = "AirDate")]
    air_date: Option<String>,
    #[serde(default, alias = "AirDateUtc")]
    air_date_utc: Option<String>,
    #[serde(default, alias = "Runtime")]
    runtime: Option<u64>,
    #[serde(default, alias = "Overview")]
    overview: Option<String>,
    #[serde(default, alias = "Image")]
    image: Option<String>,
}

#[allow(dead_code)]
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Skyhook {
    #[serde(alias = "TvdbId")]
    tvdb_id: u64,
    #[serde(default, alias = "TmdbId")]
    tmdb_id: Option<u64>,
    #[serde(default, alias = "MalIds")]
    mal_ids: Option<Vec<u64>>,
    #[serde(default, alias = "AniDbIds", alias = "anidbIds")]
    anidb_ids: Option<Vec<u64>>,
    #[serde(default, alias = "AniListIds", alias = "anilistIds")]
    anidb_list_ids: Option<Vec<u64>>,
    #[serde(default, alias = "LastUpdated")]
    last_updated: Option<String>,
    #[serde(default, alias = "Status")]
    status: Option<ShowStatus>,
    #[serde(default, alias = "Runtime")]
    runtime: Option<i64>,
    #[serde(default, alias = "TimeOfDay")]
    time_of_day: Option<String>,
    #[serde(default, alias = "OriginalNetwork")]
    original_network: Option<String>,
    #[serde(default, alias = "Network")]
    network: Option<String>,
    #[serde(default, alias = "ImdbId")]
    imdb_id: Option<String>,
    #[serde(default, alias = "Overview")]
    overview: Option<String>,
    #[serde(default, alias = "Slug")]
    slug: Option<String>,
    #[serde(default, alias = "OriginalCountry")]
    original_country: Option<String>,
    #[serde(default, alias = "Actors")]
    actors: Option<Vec<Actors>>,
    #[serde(default, alias = "OriginalLanguage")]
    original_language: Option<String>,
    #[serde(default, alias = "FirstAired")]
    first_aired: Option<String>,
    #[serde(default, alias = "Images")]
    images: Option<Vec<Image>>,
    #[serde(default, alias = "Seasons")]
    seasons: Option<Vec<Season>>,
    #[serde(default, alias = "Genres")]
    genres: Option<Vec<Genres>>,
    #[serde(default, alias = "Episodes")]
    episodes: Option<Vec<Episode>>,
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
            .filter_map(|s| {
                let id = s.tvdb_id.filter(|&id| id > 0)?;
                let title = s.title.filter(|t| !t.trim().is_empty())?;
                Some(SearchHit {
                    id,
                    names: vec![title],
                })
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
            .flatten()
            .filter_map(|e| {
                Some(EpisodeEntry {
                    season: e.season_number?,
                    episode: e.episode_number?,
                    name: e.title.filter(|s| !s.is_empty()),
                    air_date: e.air_date.or(e.air_date_utc).and_then(date_prefix),
                })
            })
            .collect();
        let poster_path = show
            .images
            .iter()
            .flatten()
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
            .flatten()
            .filter_map(|g| {
                let s = g.as_str();
                (!s.is_empty()).then(|| s.to_owned())
            })
            .collect();
        let network = show
            .network
            .filter(|s| !s.trim().is_empty())
            .or_else(|| show.original_network.filter(|s| !s.trim().is_empty()));
        let status = show
            .status
            .as_ref()
            .and_then(ShowStatus::as_str)
            .map(str::to_owned);
        Ok(ShowDetails {
            id: show.tvdb_id,
            tvdb_id: Some(show.tvdb_id),
            tmdb_id: show.tmdb_id.filter(|v| *v > 0),
            imdb_id: show.imdb_id.filter(|s| !s.trim().is_empty()),
            overview: show.overview,
            status,
            first_air_date: show.first_aired.and_then(date_prefix),
            poster_path,
            network,
            runtime: show.runtime.filter(|&r| r > 0),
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
            "imdbId": "tt0903747",
            "malIds": null,
            "anidbIds": null,
            "aniListIds": [101, 102],
            "lastUpdated": "2026-12-25T00:00:00Z",
            "overview": "A chemistry teacher...",
            "status": "ended",
            "runtime": 45,
            "timeOfDay": "21:00",
            "originalNetwork": "AMC",
            "network": null,
            "slug": "breaking-bad",
            "originalCountry": "usa",
            "originalLanguage": "eng",
            "actors": [
                {"name": "Bryan Cranston", "character": "Walter White", "image": "https://artworks.thetvdb.com/person/1.jpg"},
                {"name": "Aaron Paul", "character": null, "image": null}
            ],
            "seasons": [
                {"seasonNumber": 1, "images": null}
            ],
            "firstAired": "2008-01-20T00:00:00Z",
            "images": null,
            "genres": null,
            "episodes": null
        }"#;
        let details = provider.parse_details(details_nulls).unwrap();
        assert_eq!(details.tvdb_id, Some(81189));
        assert_eq!(details.tmdb_id, Some(1396));
        assert_eq!(details.imdb_id.as_deref(), Some("tt0903747"));
        assert_eq!(details.status.as_deref(), Some("Ended"));
        assert_eq!(details.runtime, Some(45));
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
            "Genres": ["Drama", "Crime", "Comedy", ""],
            "Episodes": [
                {"SeasonNumber": null, "EpisodeNumber": 1, "Title": "Bad"},
                {
                    "tvdbShowId": 81189,
                    "tvdbId": 349232,
                    "SeasonNumber": 1,
                    "EpisodeNumber": 1,
                    "Title": "Pilot",
                    "AirDate": "2008-01-20T00:00:00Z",
                    "airDateUtc": "2008-01-21T02:00:00Z",
                    "runtime": 58,
                    "overview": "Walter White starts cooking.",
                    "image": "https://artworks.thetvdb.com/ep/1.jpg"
                },
                {
                    "tvdbShowId": null,
                    "tvdbId": null,
                    "seasonNumber": 0,
                    "episodeNumber": 1,
                    "title": null,
                    "airDate": null,
                    "airDateUtc": "2009-02-17T00:00:00Z",
                    "runtime": null,
                    "overview": null,
                    "image": null
                }
            ]
        }"#;
        let details = provider.parse_details(details_missing_episodes).unwrap();
        assert_eq!(
            details.poster_path.as_deref(),
            Some("https://artworks.thetvdb.com/banners/posters/81189-1.jpg")
        );
        assert_eq!(details.genres, vec!["Drama", "Crime", "Comedy"]);
        assert_eq!(details.episodes.len(), 2);
        assert_eq!(details.episodes[0].season, 1);
        assert_eq!(details.episodes[0].episode, 1);
        assert_eq!(details.episodes[0].name.as_deref(), Some("Pilot"));
        assert_eq!(details.episodes[0].air_date.as_deref(), Some("2008-01-20"));
        assert_eq!(details.episodes[1].season, 0);
        assert_eq!(details.episodes[1].episode, 1);
        assert_eq!(details.episodes[1].name, None);
        assert_eq!(details.episodes[1].air_date.as_deref(), Some("2009-02-17"));
    }
}
