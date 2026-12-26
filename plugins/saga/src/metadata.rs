use annatarr_plugin_sdk::{
    EnrichStageOutcome as Outcome, EnrichState, HttpRequest, HttpResponse, MediaItem,
    PropertyBuilder, Step, normalize_title,
};
use serde::{Deserialize, Serialize};

use crate::provider;

const SEASON_BATCH: usize = 6;

pub(crate) struct SearchHit {
    pub id: u64,
    pub names: Vec<String>,
}

pub(crate) struct SearchPage {
    pub hits: Vec<SearchHit>,
    pub has_more_pages: bool,
}

pub(crate) struct EpisodeEntry {
    pub season: u32,
    pub episode: u32,
    pub name: Option<String>,
    pub air_date: Option<String>,
}

#[derive(Default)]
pub(crate) struct ShowDetails {
    pub id: u64,
    pub tmdb_id: Option<u64>,
    pub tvdb_id: Option<u64>,
    pub tvmaze_id: Option<u64>,
    pub imdb_id: Option<String>,
    pub status: Option<String>,
    pub overview: Option<String>,
    pub first_air_date: Option<String>,
    pub poster_path: Option<String>,
    pub network: Option<String>,
    pub runtime: Option<i64>,
    pub genres: Vec<String>,
    pub episodes: Vec<EpisodeEntry>,
    pub pending_seasons: Vec<u32>,
}

#[derive(Serialize, Deserialize)]
enum Stage {
    Search,
    Details(u64),
    Seasons(PendingSeasons),
}

#[derive(Serialize, Deserialize)]
struct PendingSeasons {
    id: u64,
    fields: Vec<(String, String)>,
    #[serde(default)]
    int_fields: Vec<(String, i64)>,
    remaining: Vec<u32>,
    batches: Vec<String>,
}

pub(crate) fn encode_query(s: &str) -> String {
    s.bytes()
        .map(|b| {
            if b.is_ascii_alphanumeric() || b"-._~".contains(&b) {
                (b as char).to_string()
            } else {
                format!("%{b:02X}")
            }
        })
        .collect()
}

fn encode_episode_batches(episodes: Vec<EpisodeEntry>) -> Result<Vec<String>, String> {
    let entries: Vec<_> = episodes
        .into_iter()
        .map(|ep| ([ep.season, ep.episode], ep.name, ep.air_date))
        .collect();
    entries
        .chunks(100)
        .map(serde_json::to_string)
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| e.to_string())
}

fn find_ok_body<'a>(
    responses: &'a [HttpResponse],
    id: u32,
    provider_name: &str,
) -> Result<&'a [u8], String> {
    let r = responses
        .iter()
        .find(|r| r.id == id)
        .ok_or_else(|| format!("Missing {provider_name} response"))?;
    if r.error.is_some() || r.status != 200 {
        return Err(format!(
            "{provider_name} request failed (HTTP {}). Check the selected provider, credentials and network grants.",
            r.status
        ));
    }
    Ok(&r.body)
}

pub(crate) trait ShowMetadataProvider {
    fn name(&self) -> &'static str;
    fn id_key(&self) -> &'static str;
    fn id_label(&self) -> &'static str;
    fn build_request(&self, id: u32, url: String) -> HttpRequest;
    fn search_url(&self, item: &MediaItem) -> String;
    fn details_url(&self, id: u64) -> String;
    fn parse_search(&self, body: &[u8]) -> Result<SearchPage, String>;
    fn parse_details(&self, body: &[u8]) -> Result<ShowDetails, String>;

    fn season_url(&self, _show_id: u64, _season: u32) -> Option<String> {
        None
    }

    fn parse_season(
        &self,
        _expected_season: u32,
        _body: &[u8],
    ) -> Result<Vec<EpisodeEntry>, String> {
        Err(format!("{} does not support per-season fetches", self.name()))
    }

    fn step(&self, item: &MediaItem, state: Option<&[u8]>, responses: &[HttpResponse]) -> Step {
        EnrichState::run_stage(state, responses, |stage: Option<Stage>, resps| {
            let advance = || -> Result<Outcome<Stage>, String> {
                let mut show = match stage {
                    None => match provider::saved_id(item, self.id_key())? {
                        Some(id) => {
                            return Ok(Outcome::Need {
                                requests: vec![self.build_request(1, self.details_url(id))],
                                next_state: Stage::Details(id),
                            });
                        }
                        None => {
                            return Ok(Outcome::Need {
                                requests: vec![self.build_request(1, self.search_url(item))],
                                next_state: Stage::Search,
                            });
                        }
                    },
                    Some(Stage::Search) => {
                        let body = find_ok_body(resps, 1, self.name())?;
                        let page = self.parse_search(body)?;
                        let target = normalize_title(&item.title);
                        let ids = page
                            .hits
                            .iter()
                            .filter(|h| h.names.iter().any(|n| normalize_title(n) == target))
                            .map(|h| h.id);
                        let id = match provider::unique(ids, self.id_label()) {
                            Ok(id) if !page.has_more_pages => id,
                            _ => {
                                return Err(format!(
                                    "Ambiguous TV title. Set the {} ID in Edit and retry.",
                                    self.id_label()
                                ));
                            }
                        };
                        return Ok(Outcome::Need {
                            requests: vec![self.build_request(1, self.details_url(id))],
                            next_state: Stage::Details(id),
                        });
                    }
                    Some(Stage::Details(id)) => {
                        let body = find_ok_body(resps, 1, self.name())?;
                        let details = self.parse_details(body)?;
                        if details.id != id {
                            return Err(format!("Unexpected {} ID", self.id_label()));
                        }

                        let mut fields = Vec::new();
                        for (key, value) in [
                            ("tmdb_id", details.tmdb_id),
                            ("tvdb_id", details.tvdb_id),
                            ("tvmaze_id", details.tvmaze_id),
                        ] {
                            if let Some(v) = value.filter(|v| *v > 0) {
                                fields.push((key.to_owned(), v.to_string()));
                            }
                        }
                        for (key, value) in [
                            ("imdb_id", details.imdb_id),
                            ("status", details.status),
                            ("overview", details.overview),
                            ("first_air_date", details.first_air_date),
                            ("poster_path", details.poster_path),
                            ("network", details.network),
                        ] {
                            if let Some(v) = value.filter(|v| !v.is_empty()) {
                                fields.push((key.to_owned(), v));
                            }
                        }
                        if !details.genres.is_empty() {
                            fields.push(("genres".to_owned(), details.genres.join(", ")));
                        }
                        let mut int_fields = Vec::new();
                        if let Some(runtime) = details.runtime.filter(|&r| r > 0) {
                            int_fields.push(("runtime".to_owned(), runtime));
                        }

                        let batches = if details.episodes.is_empty() {
                            Vec::new()
                        } else {
                            encode_episode_batches(details.episodes)?
                        };

                        let mut remaining = details.pending_seasons;
                        remaining.sort_unstable();
                        remaining.dedup();
                        if remaining.len() > 7 * SEASON_BATCH {
                            return Err("Series exceeds the 42-season refresh limit".into());
                        }

                        PendingSeasons {
                            id,
                            fields,
                            int_fields,
                            remaining,
                            batches,
                        }
                    }
                    Some(Stage::Seasons(mut show)) => {
                        for n in show.remaining.drain(..SEASON_BATCH.min(show.remaining.len())) {
                            let body = find_ok_body(resps, n + 1, self.name())?;
                            let episodes = self.parse_season(n, body)?;
                            show.batches.extend(encode_episode_batches(episodes)?);
                        }
                        show
                    }
                };

                if show.remaining.is_empty() {
                    let mut props = PropertyBuilder::new();
                    for (key, value) in show.fields.drain(..) {
                        props = props.text(key, value);
                    }
                    for (key, value) in show.int_fields.drain(..) {
                        props = props.int(key, value);
                    }
                    return Ok(Outcome::Done(
                        props.strings("entity_metadata", show.batches).build(),
                    ));
                }

                let requests = show
                    .remaining
                    .iter()
                    .take(SEASON_BATCH)
                    .map(|n| {
                        let url = self.season_url(show.id, *n).ok_or_else(|| {
                            format!("{} does not support per-season fetches", self.name())
                        })?;
                        Ok(self.build_request(*n + 1, url))
                    })
                    .collect::<Result<Vec<_>, String>>()?;
                Ok(Outcome::Need {
                    requests,
                    next_state: Stage::Seasons(show),
                })
            };
            advance().unwrap_or_else(Outcome::Failed)
        })
    }
}
