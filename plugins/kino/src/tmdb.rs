use annatarr_plugin_sdk::{HttpRequest, MediaItem, get_int};
use serde::Deserialize;

use crate::certifications::MovieCertification;
use crate::metadata::{
    CollectionDetails, CollectionPart, CreditEntry, MovieDetails, MovieMetadataProvider, SearchHit,
    SearchPage, YoutubeId, url_encode_query,
};
use crate::movie_title;

#[derive(Debug, Deserialize)]
struct TmdbSearchResponse {
    #[serde(default)]
    results: Vec<TmdbSearchResult>,
    total_pages: Option<u64>,
}

#[derive(Debug, Deserialize)]
struct TmdbSearchResult {
    id: u64,
    title: String,
    release_date: Option<String>,
}

impl TmdbSearchResult {
    fn year(&self) -> Option<i64> {
        self.release_date.as_ref()?.get(..4)?.parse().ok()
    }
}

#[derive(Debug, Deserialize)]
struct TmdbNamed {
    #[serde(default)]
    name: String,
}

#[derive(Debug, Deserialize)]
struct TmdbReleaseDates {
    #[serde(default)]
    results: Vec<TmdbReleaseCountry>,
}

#[derive(Debug, Deserialize)]
struct TmdbReleaseCountry {
    iso_3166_1: String,
    #[serde(default)]
    release_dates: Vec<TmdbReleaseEntry>,
}

#[derive(Debug, Deserialize)]
struct TmdbReleaseEntry {
    #[serde(default)]
    certification: String,
    #[serde(default, rename = "type")]
    release_type: Option<u8>,
}

#[derive(Debug, Deserialize)]
struct TmdbVideos {
    #[serde(default)]
    results: Vec<TmdbVideo>,
}

#[derive(Debug, Deserialize)]
struct TmdbVideo {
    #[serde(default)]
    site: String,
    #[serde(default, rename = "type")]
    kind: String,
    #[serde(default)]
    official: bool,
    #[serde(default)]
    key: String,
}

#[derive(Debug, Deserialize)]
struct TmdbCollectionRef {
    id: u64,
    #[serde(default)]
    name: String,
    #[serde(default)]
    poster_path: Option<String>,
}

#[derive(Debug, Deserialize)]
struct TmdbCollectionPart {
    id: u64,
    #[serde(default)]
    title: String,
    #[serde(default)]
    release_date: Option<String>,
    #[serde(default)]
    poster_path: Option<String>,
}

#[derive(Debug, Deserialize)]
struct TmdbCollectionDetails {
    #[serde(default)]
    overview: Option<String>,
    #[serde(default)]
    poster_path: Option<String>,
    #[serde(default)]
    parts: Vec<TmdbCollectionPart>,
}

#[allow(dead_code)]
#[derive(Debug, Default, Deserialize)]
struct AdultLabels {
    #[serde(default, alias = "adult")]
    is_adult: Option<bool>,
    #[serde(default, alias = "softcore")]
    is_softcore: Option<bool>,
}

#[allow(dead_code)]
#[derive(Debug, Deserialize)]
struct TmdbDetailsResponse {
    id: u64,
    #[serde(default, flatten)]
    adult: AdultLabels,
    #[serde(default)]
    imdb_id: Option<String>,
    #[serde(default)]
    runtime: Option<i64>,
    #[serde(default)]
    poster_path: Option<String>,
    #[serde(default)]
    backdrop_path: Option<String>,
    vote_average: Option<f64>,
    vote_count: Option<i64>,
    #[serde(default)]
    genres: Vec<TmdbNamed>,
    #[serde(default)]
    production_companies: Vec<TmdbNamed>,
    #[serde(default)]
    homepage: Option<String>,
    release_dates: Option<TmdbReleaseDates>,
    videos: Option<TmdbVideos>,
    reviews: Option<serde_json::Value>,
    credits: Option<serde_json::Value>,
    #[serde(default)]
    overview: Option<String>,
    #[serde(default)]
    release_date: Option<String>,
    #[serde(default)]
    belongs_to_collection: Option<TmdbCollectionRef>,
}

pub struct TmdbMovie {
    language: Option<String>,
}

impl TmdbMovie {
    const BASE_URL: &'static str = "https://api.themoviedb.org/3";

    pub fn from_settings() -> Self {
        Self {
            language: annatarr_plugin_sdk::setting("language").filter(|v| v != "provider"),
        }
    }

    fn url(&self, path: String) -> String {
        let mut url = format!("{}/{path}", Self::BASE_URL);
        if let Some(lang) = &self.language {
            url.push(if path.contains('?') { '&' } else { '?' });
            url.push_str(&format!("language={}", url_encode_query(lang)));
        }
        url
    }
}

impl MovieMetadataProvider for TmdbMovie {
    fn name(&self) -> &'static str {
        "TMDB"
    }

    fn build_request(&self, url: String) -> HttpRequest {
        HttpRequest {
            id: 1,
            url,
            headers: vec![("Accept".into(), "application/json".into())],
            credential: Some("tmdb".into()),
        }
    }

    fn search_url(&self, item: &MediaItem) -> String {
        let mut path = format!("search/movie?query={}", url_encode_query(movie_title(item)));
        if let Some(year) = get_int(&item.properties, "year") {
            path.push_str(&format!("&year={year}"));
        }
        self.url(path)
    }

    fn details_url(&self, id: u64) -> String {
        self.url(format!(
            "movie/{id}?append_to_response=reviews,credits,release_dates,videos"
        ))
    }

    fn collection_url(&self, collection_id: u64) -> Option<String> {
        Some(self.url(format!("collection/{collection_id}")))
    }

    fn parse_collection(&self, body: &[u8]) -> Result<CollectionDetails, String> {
        let col: TmdbCollectionDetails = serde_json::from_slice(body)
            .map_err(|err| format!("invalid TMDB collection JSON: {err}"))?;
        let parts = col
            .parts
            .into_iter()
            .filter(|p| p.id > 0 && !p.title.trim().is_empty())
            .map(|p| {
                let year = p
                    .release_date
                    .as_deref()
                    .and_then(|d| d.get(..4))
                    .and_then(|y| y.parse::<i64>().ok());
                CollectionPart {
                    id: p.id,
                    title: p.title,
                    year,
                    poster_path: p.poster_path.filter(|s| !s.trim().is_empty()),
                }
            })
            .collect();
        Ok(CollectionDetails {
            overview: col.overview.filter(|s| !s.trim().is_empty()),
            poster_path: col.poster_path.filter(|s| !s.trim().is_empty()),
            parts,
        })
    }

    fn parse_search(&self, body: &[u8]) -> Result<SearchPage, String> {
        let parsed: TmdbSearchResponse = serde_json::from_slice(body)
            .map_err(|err| format!("invalid TMDB search JSON: {err}"))?;
        let has_more_pages = parsed.total_pages.unwrap_or(1) > 1;
        let hits = parsed
            .results
            .into_iter()
            .map(|m| {
                let year = m.year();
                SearchHit {
                    id: m.id,
                    title: m.title,
                    year,
                }
            })
            .collect();
        Ok(SearchPage {
            hits,
            has_more_pages,
        })
    }

    fn parse_details(&self, body: &[u8]) -> Result<MovieDetails, String> {
        let details: TmdbDetailsResponse = serde_json::from_slice(body)
            .map_err(|err| format!("invalid TMDB details JSON: {err}"))?;

        let reviews = details
            .reviews
            .as_ref()
            .and_then(|r| r["results"].as_array())
            .map(|rows| {
                rows.iter()
                    .filter_map(|row| {
                        let author = row["author"].as_str()?.trim();
                        let body = row["content"].as_str()?.trim();
                        if body.is_empty() || author.is_empty() {
                            return None;
                        }
                        let mut excerpt: String = body.chars().take(600).collect();
                        if excerpt.len() < body.len() {
                            excerpt.push('…');
                        }
                        Some(format!(
                            "{}\n{excerpt}",
                            author.chars().take(100).collect::<String>()
                        ))
                    })
                    .take(3)
                    .collect()
            })
            .unwrap_or_default();

        let mut credits = Vec::new();
        if let Some(raw_credits) = details.credits {
            for (section, role_key) in [("cast", "character"), ("crew", "job")] {
                if let Some(rows) = raw_credits[section].as_array() {
                    for row in rows.iter().take(30) {
                        if let Some(name) = row["name"].as_str() {
                            credits.push(CreditEntry {
                                section: section.to_owned(),
                                name: name.to_owned(),
                                role: row[role_key].as_str().map(str::to_owned),
                                profile_path: row["profile_path"].as_str().map(str::to_owned),
                            });
                        }
                    }
                }
            }
        }

        let genres = details
            .genres
            .into_iter()
            .filter_map(|g| {
                let name = g.name.trim();
                (!name.is_empty()).then(|| name.to_owned())
            })
            .collect();

        let studio = details.production_companies.into_iter().find_map(|c| {
            let name = c.name.trim();
            (!name.is_empty()).then(|| name.to_owned())
        });

        let certifications = details
            .release_dates
            .into_iter()
            .flat_map(|rd| rd.results)
            .filter_map(|country| {
                let non_empty = |e: &TmdbReleaseEntry| !e.certification.trim().is_empty();
                let best = country
                    .release_dates
                    .iter()
                    .find(|e| e.release_type == Some(3) && non_empty(e))
                    .or_else(|| {
                        country
                            .release_dates
                            .iter()
                            .find(|e| e.release_type == Some(2) && non_empty(e))
                    })
                    .or_else(|| country.release_dates.iter().find(|e| non_empty(e)))?;
                MovieCertification::parse(&country.iso_3166_1, &best.certification).to_code()
            })
            .collect();

        let youtube_trailer = details.videos.and_then(|videos| {
            let mut fallback = None;
            for video in videos.results {
                let key = video.key.trim();
                if !video.site.eq_ignore_ascii_case("YouTube")
                    || !video.kind.eq_ignore_ascii_case("Trailer")
                    || key.is_empty()
                {
                    continue;
                }
                if video.official {
                    return Some(YoutubeId::new(key).url());
                }
                if fallback.is_none() {
                    fallback = Some(YoutubeId::new(key).url());
                }
            }
            fallback
        });

        let collection_id = details
            .belongs_to_collection
            .as_ref()
            .map(|c| c.id)
            .filter(|&id| id > 0);
        let collection_name = details
            .belongs_to_collection
            .as_ref()
            .map(|c| c.name.trim().to_owned())
            .filter(|s| !s.is_empty());
        let collection_poster_path = details
            .belongs_to_collection
            .and_then(|c| c.poster_path)
            .filter(|s| !s.trim().is_empty());

        Ok(MovieDetails {
            tmdb_id: details.id,
            imdb_id: details.imdb_id,
            poster_path: details.poster_path,
            backdrop_path: details.backdrop_path,
            tmdb_rating: details.vote_average,
            tmdb_votes: details.vote_count,
            credits,
            reviews,
            genres,
            certifications,
            studio,
            youtube_trailer,
            homepage: details.homepage,
            runtime: details.runtime,
            overview: details.overview,
            release_date: details.release_date,
            collection_id,
            collection_name,
            collection_poster_path,
            ..MovieDetails::default()
        })
    }

    fn ambiguous_match_error(&self) -> String {
        "No unique movie match. Choose a match manually.".into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_genres_studio_homepage_certifications_and_trailer() {
        let body = br#"{
            "id": 438631,
            "genres": [
                {"id": 878, "name": "Science Fiction"},
                {"id": 12, "name": "  Adventure  "},
                {"id": 0, "name": "   "}
            ],
            "production_companies": [
                {"name": ""},
                {"name": "Legendary Pictures"},
                {"name": "Villeneuve Films"}
            ],
            "homepage": "https://www.dunemovie.com/",
            "release_dates": {
                "results": [
                    {
                        "iso_3166_1": "US",
                        "release_dates": [
                            {"certification": "NR", "type": 1},
                            {"certification": "PG-13", "type": 3},
                            {"certification": "PG", "type": 2}
                        ]
                    },
                    {
                        "iso_3166_1": "fi",
                        "release_dates": [
                            {"certification": "", "type": 3},
                            {"certification": "12", "type": 2}
                        ]
                    },
                    {
                        "iso_3166_1": "GB",
                        "release_dates": [
                            {"certification": "   ", "type": 3}
                        ]
                    },
                    {
                        "iso_3166_1": "DE",
                        "release_dates": [
                            {"certification": "12", "type": 4}
                        ]
                    }
                ]
            },
            "videos": {
                "results": [
                    {"site": "Vimeo", "type": "Trailer", "official": true, "key": "vimeo123"},
                    {"site": "YouTube", "type": "Teaser", "official": true, "key": "teaser1"},
                    {"site": "YouTube", "type": "Trailer", "official": false, "key": "unofficial1"},
                    {"site": "youtube", "type": "trailer", "official": true, "key": "  n9xhJrPXop4  "}
                ]
            }
        }"#;

        let details = TmdbMovie::from_settings().parse_details(body).unwrap();
        assert_eq!(details.genres, vec!["Science Fiction", "Adventure"]);
        assert_eq!(details.studio.as_deref(), Some("Legendary Pictures"));
        assert_eq!(
            details.homepage.as_deref(),
            Some("https://www.dunemovie.com/")
        );
        assert_eq!(details.certifications, vec!["US:PG-13", "FI:K-12", "DE:12"]);
        assert_eq!(
            details.youtube_trailer.as_deref(),
            Some("https://www.youtube.com/watch?v=n9xhJrPXop4")
        );
    }

    #[test]
    fn falls_back_to_unofficial_youtube_trailer() {
        let body = br#"{
            "id": 1,
            "videos": {
                "results": [
                    {"site": "YouTube", "type": "Trailer", "official": false, "key": "abc123"}
                ]
            }
        }"#;

        let details = TmdbMovie::from_settings().parse_details(body).unwrap();
        assert_eq!(
            details.youtube_trailer.as_deref(),
            Some("https://www.youtube.com/watch?v=abc123")
        );
    }

    #[test]
    fn fetches_tmdb_collection_and_falls_back_on_error() {
        use crate::MoviePlugin;
        use annatarr_plugin_sdk::{
            EnrichReplayHarness, HttpResponse, PropertyBuilder, configure, get_strings, get_text,
        };

        let item = MediaItem {
            id: 1,
            title: "The Matrix (1999)".into(),
            monitored: true,
            properties: PropertyBuilder::new()
                .text("tmdb_id", "603")
                .int("year", 1999)
                .build(),
        };
        let details_body = br#"{
            "id": 603,
            "belongs_to_collection": {
                "id": 2344,
                "name": "The Matrix Collection",
                "poster_path": "/ref-poster.jpg"
            }
        }"#;
        let collection_body = br#"{
            "id": 2344,
            "name": "The Matrix Collection",
            "overview": "Humans battle machines in a simulated reality.",
            "poster_path": "/full-col.jpg",
            "parts": [
                {"id": 603, "title": "The Matrix", "release_date": "1999-03-31", "poster_path": "/m1.jpg"},
                {"id": 604, "title": "The Matrix Reloaded", "release_date": "2003-05-15", "poster_path": null}
            ]
        }"#;

        configure(vec![("metadata_provider".into(), "tmdb".into())]);
        let (props, requests) = EnrichReplayHarness::run::<MoviePlugin, _>(&item, 4, |r| {
            let body = if r.url.contains("/movie/603?") {
                details_body.as_slice()
            } else if r.url == "https://api.themoviedb.org/3/collection/2344" {
                collection_body.as_slice()
            } else {
                panic!("unexpected request: {}", r.url);
            };
            HttpResponse {
                id: r.id,
                status: 200,
                body: body.to_vec(),
                error: None,
            }
        })
        .unwrap();
        configure(vec![]);

        assert_eq!(requests.len(), 2);
        assert_eq!(get_text(&props, "collection_id"), Some("2344"));
        assert_eq!(
            get_text(&props, "collection_name"),
            Some("The Matrix Collection")
        );
        assert_eq!(
            get_text(&props, "collection_overview"),
            Some("Humans battle machines in a simulated reality.")
        );
        assert_eq!(
            get_text(&props, "collection_poster_path"),
            Some("/full-col.jpg")
        );
        let parts = get_strings(&props, "collection_parts").unwrap();
        assert_eq!(parts.len(), 2);
        let p0: serde_json::Value = serde_json::from_str(&parts[0]).unwrap();
        assert_eq!(p0["id"], 603);
        assert_eq!(p0["title"], "The Matrix");
        assert_eq!(p0["year"], 1999);
        assert_eq!(p0["poster_path"], "/m1.jpg");

        // Graceful fallback when collection fetch returns 404
        configure(vec![("metadata_provider".into(), "tmdb".into())]);
        let (fallback_props, _) = EnrichReplayHarness::run::<MoviePlugin, _>(&item, 4, |r| {
            if r.url.contains("/movie/603?") {
                HttpResponse {
                    id: r.id,
                    status: 200,
                    body: details_body.to_vec(),
                    error: None,
                }
            } else {
                HttpResponse {
                    id: r.id,
                    status: 404,
                    body: Vec::new(),
                    error: None,
                }
            }
        })
        .unwrap();
        configure(vec![]);

        assert_eq!(get_text(&fallback_props, "tmdb_id"), Some("603"));
        assert_eq!(get_text(&fallback_props, "collection_id"), Some("2344"));
        assert_eq!(
            get_text(&fallback_props, "collection_name"),
            Some("The Matrix Collection")
        );
        assert_eq!(
            get_text(&fallback_props, "collection_poster_path"),
            Some("/ref-poster.jpg")
        );
        assert!(get_strings(&fallback_props, "collection_parts").is_none());
    }
}
