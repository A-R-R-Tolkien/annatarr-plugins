use annatarr_plugin_sdk::{HttpRequest, MediaItem, get_int};
use serde::Deserialize;

use crate::metadata::{
    CreditEntry, MovieDetails, MovieMetadataProvider, SearchHit, SearchPage, url_encode_query,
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
struct TmdbDetailsResponse {
    id: u64,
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
    reviews: Option<serde_json::Value>,
    credits: Option<serde_json::Value>,
    #[serde(default)]
    overview: Option<String>,
    #[serde(default)]
    release_date: Option<String>,
}

pub struct TmdbMovie {
    language: Option<String>,
}

impl TmdbMovie {
    pub fn from_settings() -> Self {
        Self {
            language: annatarr_plugin_sdk::setting("language").filter(|v| v != "provider"),
        }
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
        let mut url = format!(
            "https://api.themoviedb.org/3/search/movie?query={}",
            url_encode_query(movie_title(item))
        );
        if let Some(year) = get_int(&item.properties, "year") {
            url.push_str(&format!("&year={year}"));
        }
        if let Some(lang) = &self.language {
            url.push_str(&format!("&language={}", url_encode_query(lang)));
        }
        url
    }

    fn details_url(&self, id: u64) -> String {
        let mut url =
            format!("https://api.themoviedb.org/3/movie/{id}?append_to_response=reviews,credits");
        if let Some(lang) = &self.language {
            url.push_str(&format!("&language={}", url_encode_query(lang)));
        }
        url
    }

    fn parse_search(&self, body: &[u8]) -> Result<SearchPage, String> {
        let parsed: TmdbSearchResponse =
            serde_json::from_slice(body).map_err(|err| format!("invalid TMDB search JSON: {err}"))?;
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
                                section,
                                name: name.to_owned(),
                                role: row[role_key].as_str().map(str::to_owned),
                                profile_path: row["profile_path"].as_str().map(str::to_owned),
                            });
                        }
                    }
                }
            }
        }

        Ok(MovieDetails {
            tmdb_id: details.id,
            imdb_id: details.imdb_id,
            poster_path: details.poster_path,
            backdrop_path: details.backdrop_path,
            tmdb_rating: details.vote_average,
            tmdb_votes: details.vote_count,
            credits,
            reviews,
            runtime: details.runtime,
            overview: details.overview,
            release_date: details.release_date,
            ..MovieDetails::default()
        })
    }

    fn ambiguous_match_error(&self) -> String {
        "No unique movie match. Choose a match manually.".into()
    }
}
