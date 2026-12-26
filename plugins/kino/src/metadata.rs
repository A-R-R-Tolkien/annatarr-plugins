use annatarr_plugin_sdk::{
    EnrichStageOutcome, EnrichState, HttpRequest, HttpResponse, MediaItem, Property,
    PropertyBuilder, Step, get_int, normalize_title,
};
use serde::{Deserialize, Serialize, Serializer};

use crate::movie_title;
use crate::provider;

#[derive(Serialize, Deserialize)]
enum Stage {
    Search,
    Details(u64),
    Collection(Box<MovieDetails>),
}

#[derive(Debug, Clone, Deserialize)]
#[serde(transparent)]
pub struct YoutubeId {
    id: String,
}

impl YoutubeId {
    pub fn new(id: impl Into<String>) -> Self {
        Self { id: id.into() }
    }

    pub fn as_str(&self) -> &str {
        &self.id
    }

    pub fn url(&self) -> String {
        format!("https://www.youtube.com/watch?v={}", self.id)
    }
}

impl std::fmt::Display for YoutubeId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "https://www.youtube.com/watch?v={}", self.id)
    }
}

impl Serialize for YoutubeId {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(self) // uses Display, avoids an intermediate String
    }
}

pub(crate) struct SearchHit {
    pub id: u64,
    pub title: String,
    pub year: Option<i64>,
}

pub(crate) struct SearchPage {
    pub hits: Vec<SearchHit>,
    pub has_more_pages: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct CreditEntry {
    pub section: String,
    pub name: String,
    pub role: Option<String>,
    pub profile_path: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct CollectionPart {
    pub id: u64,
    pub title: String,
    pub year: Option<i64>,
    pub poster_path: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct CollectionDetails {
    pub overview: Option<String>,
    pub poster_path: Option<String>,
    pub parts: Vec<CollectionPart>,
}

#[derive(Default, Serialize, Deserialize)]
pub(crate) struct MovieDetails {
    pub tmdb_id: u64,
    pub imdb_id: Option<String>,
    pub poster_path: Option<String>,
    pub backdrop_path: Option<String>,
    pub tmdb_rating: Option<f64>,
    pub tmdb_votes: Option<i64>,
    pub imdb_rating: Option<f64>,
    pub rotten_tomatoes_rating: Option<f64>,
    pub credits: Vec<CreditEntry>,
    pub reviews: Vec<String>,
    pub genres: Vec<String>,
    pub certifications: Vec<String>,
    pub studio: Option<String>,
    pub youtube_trailer: Option<String>,
    pub homepage: Option<String>,
    pub runtime: Option<i64>,
    pub overview: Option<String>,
    pub release_date: Option<String>,
    pub collection_id: Option<u64>,
    pub collection_name: Option<String>,
    pub collection_overview: Option<String>,
    pub collection_poster_path: Option<String>,
    pub collection_parts: Vec<CollectionPart>,
}

impl MovieDetails {
    pub(crate) fn into_properties(self) -> Vec<Property> {
        let mut props = PropertyBuilder::new().text("tmdb_id", self.tmdb_id.to_string());
        for (key, value) in [
            ("imdb_id", self.imdb_id),
            ("poster_path", self.poster_path),
            ("backdrop_path", self.backdrop_path),
            ("studio", self.studio),
            ("youtube_trailer", self.youtube_trailer),
            ("homepage", self.homepage),
            ("overview", self.overview),
            ("release_date", self.release_date),
            (
                "collection_id",
                self.collection_id.filter(|&id| id > 0).map(|id| id.to_string()),
            ),
            ("collection_name", self.collection_name),
            ("collection_overview", self.collection_overview),
            ("collection_poster_path", self.collection_poster_path),
        ] {
            if let Some(value) = value.filter(|s| !s.is_empty()) {
                props = props.text(key, value);
            }
        }
        if let Some(value) = self.tmdb_rating {
            props = props.real("tmdb_rating", value);
        }
        if let Some(value) = self.imdb_rating {
            props = props.real("imdb_rating", value);
        }
        if let Some(value) = self.rotten_tomatoes_rating {
            props = props.real("rotten_tomatoes_rating", value);
        }
        if let Some(value) = self.tmdb_votes {
            props = props.int("tmdb_votes", value);
        }
        if let Some(value) = self.runtime {
            props = props.int("runtime", value);
        }
        if !self.genres.is_empty() {
            props = props.strings("genres", self.genres);
        }
        if !self.certifications.is_empty() {
            props = props.strings("certifications", self.certifications);
        }
        if !self.reviews.is_empty() {
            props = props.strings("tmdb_reviews", self.reviews);
        }
        if !self.credits.is_empty() {
            let people = self
                .credits
                .into_iter()
                .map(|c| serde_json::json!([c.section, c.name, c.role, c.profile_path]).to_string())
                .collect();
            props = props.strings("tmdb_credits", people);
        }
        if !self.collection_parts.is_empty() {
            let parts = self
                .collection_parts
                .into_iter()
                .map(|p| {
                    serde_json::json!({
                        "id": p.id,
                        "title": p.title,
                        "year": p.year,
                        "poster_path": p.poster_path,
                    })
                    .to_string()
                })
                .collect();
            props = props.strings("collection_parts", parts);
        }
        props.build()
    }
}

pub(crate) fn url_encode_query(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for byte in input.as_bytes() {
        match *byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(*byte as char);
            }
            b' ' => out.push_str("%20"),
            b => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

// A transient item (id zero) asks for choices without persisting provider data.
fn candidates<'a, S>(
    hits: impl Iterator<Item = (u64, &'a str, Option<i64>)>,
) -> EnrichStageOutcome<S> {
    let values = hits
        .filter_map(|(id, title, year)| {
            let year = year?;
            if id == 0
                || title.trim().is_empty()
                || title.len() > 512
                || !(1000..=9999).contains(&year)
            {
                return None;
            }
            Some(serde_json::json!({"id":id, "title":title, "year":year}).to_string())
        })
        .take(30)
        .collect();
    EnrichStageOutcome::Done(
        PropertyBuilder::new()
            .strings("match_candidates", values)
            .build(),
    )
}

fn find_ok_body<'a>(
    responses: &'a [HttpResponse],
    provider_name: &str,
) -> Result<&'a [u8], String> {
    let resp = responses
        .iter()
        .find(|r| r.id == 1)
        .ok_or_else(|| format!("Missing {provider_name} response"))?;
    if resp.error.is_some() || resp.status != 200 {
        return Err(format!(
            "{provider_name} request failed (status {}). Check the selected provider, ID and network grants.",
            resp.status
        ));
    }
    Ok(&resp.body)
}

pub(crate) trait MovieMetadataProvider {
    fn name(&self) -> &'static str;
    fn build_request(&self, url: String) -> HttpRequest;
    fn search_url(&self, item: &MediaItem) -> String;
    fn details_url(&self, id: u64) -> String;
    fn parse_search(&self, body: &[u8]) -> Result<SearchPage, String>;
    fn parse_details(&self, body: &[u8]) -> Result<MovieDetails, String>;

    fn collection_url(&self, _collection_id: u64) -> Option<String> {
        None
    }

    fn parse_collection(&self, _body: &[u8]) -> Result<CollectionDetails, String> {
        Err(format!("{} does not support collection fetches", self.name()))
    }

    fn ambiguous_match_error(&self) -> String {
        "No unique match. Set the TMDB ID in Edit and retry.".into()
    }

    fn step(&self, item: &MediaItem, state: Option<&[u8]>, responses: &[HttpResponse]) -> Step {
        EnrichState::run_stage(state, responses, |stage: Option<Stage>, resps| {
            let advance = || -> Result<EnrichStageOutcome<Stage>, String> {
                let id = match stage {
                    None => match provider::saved_id(item, "tmdb_id")? {
                        Some(id) => id,
                        None => {
                            return Ok(EnrichStageOutcome::Need {
                                requests: vec![self.build_request(self.search_url(item))],
                                next_state: Stage::Search,
                            });
                        }
                    },
                    Some(Stage::Search) => {
                        let body = find_ok_body(resps, self.name())?;
                        let page = self.parse_search(body)?;
                        if item.id == 0 {
                            return Ok(candidates(
                                page.hits
                                    .iter()
                                    .map(|h| (h.id, h.title.as_str(), h.year)),
                            ));
                        }
                        let title = normalize_title(movie_title(item));
                        let year = get_int(&item.properties, "year");
                        let ids = page
                            .hits
                            .iter()
                            .filter(|h| {
                                normalize_title(&h.title) == title
                                    && year.is_none_or(|y| h.year == Some(y))
                            })
                            .map(|h| h.id);
                        match provider::unique(ids, "TMDB") {
                            Ok(id) if !page.has_more_pages => id,
                            _ => return Err(self.ambiguous_match_error()),
                        }
                    }
                    Some(Stage::Details(id)) => {
                        let body = find_ok_body(resps, self.name())?;
                        let details = self.parse_details(body)?;
                        if details.tmdb_id != id {
                            return Err(format!("Unexpected {} movie ID", self.name()));
                        }
                        if let Some(collection_id) = details.collection_id.filter(|&cid| cid > 0)
                            && let Some(url) = self.collection_url(collection_id)
                        {
                            return Ok(EnrichStageOutcome::Need {
                                requests: vec![self.build_request(url)],
                                next_state: Stage::Collection(Box::new(details)),
                            });
                        }
                        return Ok(EnrichStageOutcome::Done(details.into_properties()));
                    }
                    Some(Stage::Collection(mut details)) => {
                        if let Ok(body) = find_ok_body(resps, self.name())
                            && let Ok(col) = self.parse_collection(body)
                        {
                            if let Some(overview) = col.overview.filter(|s| !s.trim().is_empty()) {
                                details.collection_overview = Some(overview);
                            }
                            if let Some(poster_path) =
                                col.poster_path.filter(|s| !s.trim().is_empty())
                            {
                                details.collection_poster_path = Some(poster_path);
                            }
                            if !col.parts.is_empty() {
                                details.collection_parts = col.parts;
                            }
                        }
                        return Ok(EnrichStageOutcome::Done(details.into_properties()));
                    }
                };
                Ok(EnrichStageOutcome::Need {
                    requests: vec![self.build_request(self.details_url(id))],
                    next_state: Stage::Details(id),
                })
            };
            advance().unwrap_or_else(EnrichStageOutcome::Failed)
        })
    }
}
