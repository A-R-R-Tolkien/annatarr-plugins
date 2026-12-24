use annatarr_plugin_sdk::discovery::*;
use serde_json::Value;

use crate::valid_id;

pub const HOST: &str = "api.trakt.tv";

const PAGE_LIMIT: usize = 25;
const FEEDS: &[(&str, &str, &str, &str, Option<&str>)] = &[
    (
        "trakt-movies-trending",
        "Trakt: Trending movies",
        "movie",
        "movies/trending",
        Some("movie"),
    ),
    (
        "trakt-movies-popular",
        "Trakt: Popular movies",
        "movie",
        "movies/popular",
        None,
    ),
    (
        "trakt-movies-anticipated",
        "Trakt: Anticipated movies",
        "movie",
        "movies/anticipated",
        Some("movie"),
    ),
    (
        "trakt-shows-trending",
        "Trakt: Trending shows",
        "show",
        "shows/trending",
        Some("show"),
    ),
    (
        "trakt-shows-popular",
        "Trakt: Popular shows",
        "show",
        "shows/popular",
        None,
    ),
    (
        "trakt-shows-anticipated",
        "Trakt: Anticipated shows",
        "show",
        "shows/anticipated",
        Some("show"),
    ),
];

fn push_u64_id(out: &mut Vec<(String, String)>, ids: &Value, src: &str, dst: &str) {
    if let Some(id) = ids[src].as_u64().filter(|id| *id > 0) {
        out.push((dst.into(), id.to_string()));
    }
}

fn push_str_id(out: &mut Vec<(String, String)>, ids: &Value, src: &str, dst: &str) {
    if let Some(id) = ids[src].as_str().map(str::trim).filter(|id| valid_id(id)) {
        out.push((dst.into(), id.into()));
    }
}

pub fn list_feeds() -> Vec<Feed> {
    FEEDS
        .iter()
        .map(|&(id, title, media_type, _, _)| Feed {
            id: id.into(),
            title: title.into(),
            media_type: media_type.into(),
        })
        .collect()
}

pub fn handles_feed(feed_id: &str) -> bool {
    FEEDS.iter().any(|f| f.0 == feed_id)
}

pub fn discover(feed_id: &str, number: u32, responses: Vec<HttpResponse>) -> DiscoveryStep {
    let Some(&(_, _, _, path, wrap_key)) = FEEDS
        .iter()
        .find(|f| f.0 == feed_id && (1..=500).contains(&number))
    else {
        return DiscoveryStep::Failed("Invalid feed or page".into());
    };
    let Some(response) = responses.first() else {
        return DiscoveryStep::Need(NeedMore {
            state: vec![],
            requests: vec![HttpRequest {
                id: 1,
                url: format!(
                    "https://{HOST}/{path}?extended=full&page={number}&limit={PAGE_LIMIT}"
                ),
                headers: vec![
                    ("trakt-api-version".into(), "2".into()),
                    ("Accept".into(), "application/json".into()),
                ],
                credential: Some("trakt".into()),
            }],
        });
    };
    let parsed = serde_json::from_slice::<Value>(&response.body).ok();
    let Some(entries) = parsed
        .as_ref()
        .filter(|_| response.status == 200 && response.error.is_none())
        .and_then(|v| v.as_array())
    else {
        return DiscoveryStep::Failed("Trakt unavailable".into());
    };
    let items = entries
        .iter()
        .filter_map(|entry| {
            let item = match wrap_key {
                Some(key) => entry.get(key)?,
                None => entry,
            };
            let title = item["title"].as_str()?.trim();
            if title.is_empty() {
                return None;
            }
            let ids = &item["ids"];
            let mut external_ids = Vec::new();
            push_u64_id(&mut external_ids, ids, "tmdb", "tmdb_id");
            push_str_id(&mut external_ids, ids, "imdb", "imdb_id");
            push_u64_id(&mut external_ids, ids, "tvdb", "tvdb_id");
            if external_ids.is_empty() {
                push_u64_id(&mut external_ids, ids, "trakt", "trakt_id");
            }
            if external_ids.is_empty() {
                return None;
            }
            Some(Recommendation {
                title: title.into(),
                year: item["year"].as_u64().and_then(|y| u16::try_from(y).ok()),
                overview: item["overview"]
                    .as_str()
                    .unwrap_or_default()
                    .chars()
                    .take(400)
                    .collect(),
                poster: None,
                external_ids,
            })
        })
        .take(50)
        .collect();
    let next_page = (entries.len() == PAGE_LIMIT && number < 500).then_some(number + 1);
    DiscoveryStep::Done(Page { items, next_page })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ok_response(body: &[u8]) -> Vec<HttpResponse> {
        vec![HttpResponse {
            id: 1,
            status: 200,
            body: body.to_vec(),
            error: None,
        }]
    }

    #[test]
    fn lists_movie_and_show_feeds() {
        let feeds = list_feeds();
        assert_eq!(feeds.len(), 6);
        assert_eq!(feeds.iter().filter(|f| f.media_type == "movie").count(), 3);
        assert_eq!(feeds.iter().filter(|f| f.media_type == "show").count(), 3);
    }

    #[test]
    fn builds_authenticated_trakt_request() {
        let DiscoveryStep::Need(need) = discover("trakt-movies-trending", 2, vec![]) else {
            panic!("expected request");
        };
        assert_eq!(
            need.requests[0].url,
            "https://api.trakt.tv/movies/trending?extended=full&page=2&limit=25"
        );
        assert_eq!(need.requests[0].credential.as_deref(), Some("trakt"));
        assert!(need.requests[0]
            .headers
            .iter()
            .any(|(k, v)| k == "trakt-api-version" && v == "2"));
    }

    #[test]
    fn parses_wrapped_movie_and_show_entries() {
        let movies = br#"[
            {"watchers": 100, "movie": {"title": "Dune", "year": 2021, "overview": "Desert planet.", "ids": {"trakt": 1, "tmdb": 438631, "imdb": "tt1160419"}}},
            {"watchers": 5, "movie": {"title": "Trakt Only", "year": 2020, "ids": {"trakt": 99}}},
            {"watchers": 1, "movie": {"title": "No Ids", "year": 2020, "ids": {}}}
        ]"#;
        let DiscoveryStep::Done(page) =
            discover("trakt-movies-trending", 1, ok_response(movies))
        else {
            panic!("expected page");
        };
        assert_eq!(page.items.len(), 2);
        assert_eq!(page.items[0].title, "Dune");
        assert_eq!(page.items[0].year, Some(2021));
        assert_eq!(
            page.items[0].external_ids,
            vec![
                ("tmdb_id".into(), "438631".into()),
                ("imdb_id".into(), "tt1160419".into()),
            ]
        );
        assert_eq!(
            page.items[1].external_ids,
            vec![("trakt_id".into(), "99".into())]
        );
        assert_eq!(page.next_page, None);

        let shows = br#"[
            {"list_count": 40, "show": {"title": "Severance", "year": 2022, "overview": "Work-life.", "ids": {"tmdb": 95396, "imdb": "tt11280740", "tvdb": 371980}}}
        ]"#;
        let DiscoveryStep::Done(page) =
            discover("trakt-shows-anticipated", 1, ok_response(shows))
        else {
            panic!("expected page");
        };
        assert_eq!(page.items.len(), 1);
        assert_eq!(
            page.items[0].external_ids,
            vec![
                ("tmdb_id".into(), "95396".into()),
                ("imdb_id".into(), "tt11280740".into()),
                ("tvdb_id".into(), "371980".into()),
            ]
        );
    }

    #[test]
    fn parses_flat_popular_entries_and_paginates() {
        let items: Vec<Value> = (1..=25)
            .map(|i| {
                serde_json::json!({
                    "title": format!("Show {i}"),
                    "year": 2024,
                    "ids": {"tmdb": i, "tvdb": i + 100}
                })
            })
            .collect();
        let body = serde_json::to_vec(&items).unwrap();
        let DiscoveryStep::Done(page) = discover("trakt-shows-popular", 1, ok_response(&body))
        else {
            panic!("expected page");
        };
        assert_eq!(page.items.len(), 25);
        assert_eq!(page.next_page, Some(2));
    }

    #[test]
    fn fails_on_error_or_invalid_feed() {
        assert!(matches!(
            discover("unknown", 1, vec![]),
            DiscoveryStep::Failed(_)
        ));
        assert!(matches!(
            discover(
                "trakt-movies-popular",
                1,
                vec![HttpResponse {
                    id: 1,
                    status: 401,
                    body: b"{}".to_vec(),
                    error: None,
                }]
            ),
            DiscoveryStep::Failed(_)
        ));
    }
}
