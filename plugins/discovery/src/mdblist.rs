use annatarr_plugin_sdk::discovery::*;
use serde_json::Value;

use crate::valid_id;

pub const HOST: &str = "api.mdblist.com";

const PAGE_LIMIT: u32 = 25;
const FEEDS: &[(&str, &str, &str, &str, &str)] = &[
    (
        "mdblist-latest-movies",
        "MDBList: Latest releases",
        "movie",
        "garycrawfordgc/latest-releases",
        "movies",
    ),
    (
        "mdblist-top-movies",
        "MDBList: Top movies of the week",
        "movie",
        "garycrawfordgc/top-movies-of-the-week",
        "movies",
    ),
    (
        "mdblist-latest-shows",
        "MDBList: Latest TV shows",
        "show",
        "garycrawfordgc/latest-tv-shows",
        "shows",
    ),
    (
        "mdblist-top-shows",
        "MDBList: Top TV shows of the week",
        "show",
        "garycrawfordgc/top-tv-shows-of-the-week",
        "shows",
    ),
];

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
    let Some(&(_, _, _, slug, array_key)) = FEEDS
        .iter()
        .find(|f| f.0 == feed_id && (1..=400).contains(&number))
    else {
        return DiscoveryStep::Failed("Invalid feed or page".into());
    };
    let Some(response) = responses.first() else {
        let offset = (number - 1) * PAGE_LIMIT;
        return DiscoveryStep::Need(NeedMore {
            state: vec![],
            requests: vec![HttpRequest {
                id: 1,
                url: format!(
                    "https://{HOST}/lists/{slug}/items?limit={PAGE_LIMIT}&offset={offset}"
                ),
                headers: vec![],
                credential: Some("mdblist".into()),
            }],
        });
    };
    let parsed = serde_json::from_slice::<Value>(&response.body).ok();
    let Some(entries) = parsed
        .as_ref()
        .filter(|_| response.status == 200 && response.error.is_none())
        .and_then(|v| v.get(array_key).and_then(Value::as_array).or_else(|| v.as_array()))
    else {
        return DiscoveryStep::Failed("MDBList unavailable".into());
    };
    let items = entries
        .iter()
        .filter_map(|m| {
            let title = m["title"].as_str()?.trim();
            if title.is_empty() {
                return None;
            }
            let mut external_ids = Vec::new();
            if let Some(id) = m["id"].as_u64().filter(|id| *id > 0) {
                external_ids.push(("tmdb_id".into(), id.to_string()));
            }
            if let Some(imdb) = m["imdb_id"].as_str().map(str::trim).filter(|s| valid_id(s)) {
                external_ids.push(("imdb_id".into(), imdb.into()));
            }
            if let Some(tvdb) = m["tvdb_id"].as_u64().filter(|id| *id > 0) {
                external_ids.push(("tvdb_id".into(), tvdb.to_string()));
            }
            if external_ids.is_empty() {
                return None;
            }
            Some(Recommendation {
                title: title.into(),
                year: m["release_year"]
                    .as_u64()
                    .and_then(|y| u16::try_from(y).ok()),
                overview: m["description"]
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
    let next_page = (entries.len() == PAGE_LIMIT as usize && number < 400).then_some(number + 1);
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
        assert_eq!(feeds.len(), 4);
        assert_eq!(feeds.iter().filter(|f| f.media_type == "movie").count(), 2);
        assert_eq!(feeds.iter().filter(|f| f.media_type == "show").count(), 2);
    }

    #[test]
    fn builds_paginated_request() {
        let DiscoveryStep::Need(need) = discover("mdblist-top-movies", 3, vec![]) else {
            panic!("expected request");
        };
        assert_eq!(
            need.requests[0].url,
            "https://api.mdblist.com/lists/garycrawfordgc/top-movies-of-the-week/items?limit=25&offset=50"
        );
        assert_eq!(need.requests[0].credential.as_deref(), Some("mdblist"));
    }

    #[test]
    fn parses_movie_and_show_objects_and_top_level_array() {
        let movies = br#"{
            "movies": [
                {"id": 603, "imdb_id": "tt0133093", "title": "The Matrix", "release_year": 1999, "description": "Simulation."},
                {"title": "Missing Ids", "release_year": 2000}
            ]
        }"#;
        let DiscoveryStep::Done(page) =
            discover("mdblist-latest-movies", 1, ok_response(movies))
        else {
            panic!("expected page");
        };
        assert_eq!(page.items.len(), 1);
        assert_eq!(page.items[0].title, "The Matrix");
        assert_eq!(page.items[0].year, Some(1999));
        assert_eq!(page.items[0].overview, "Simulation.");
        assert_eq!(
            page.items[0].external_ids,
            vec![
                ("tmdb_id".into(), "603".into()),
                ("imdb_id".into(), "tt0133093".into()),
            ]
        );

        let shows = br#"{
            "shows": [
                {"id": 1396, "imdb_id": "tt0903747", "tvdb_id": 81189, "title": "Breaking Bad", "release_year": 2008}
            ]
        }"#;
        let DiscoveryStep::Done(page) =
            discover("mdblist-latest-shows", 1, ok_response(shows))
        else {
            panic!("expected page");
        };
        assert_eq!(page.items.len(), 1);
        assert_eq!(
            page.items[0].external_ids,
            vec![
                ("tmdb_id".into(), "1396".into()),
                ("imdb_id".into(), "tt0903747".into()),
                ("tvdb_id".into(), "81189".into()),
            ]
        );

        let array_items: Vec<Value> = (1..=25)
            .map(|i| serde_json::json!({"id": i, "title": format!("Movie {i}"), "release_year": 2024}))
            .collect();
        let body = serde_json::to_vec(&array_items).unwrap();
        let DiscoveryStep::Done(page) = discover("mdblist-top-movies", 1, ok_response(&body))
        else {
            panic!("expected page");
        };
        assert_eq!(page.items.len(), 25);
        assert_eq!(page.next_page, Some(2));
    }

    #[test]
    fn fails_on_bad_status_or_invalid_page() {
        assert!(matches!(
            discover("mdblist-latest-movies", 401, vec![]),
            DiscoveryStep::Failed(_)
        ));
        assert!(matches!(
            discover(
                "mdblist-latest-movies",
                1,
                vec![HttpResponse {
                    id: 1,
                    status: 500,
                    body: b"{}".to_vec(),
                    error: None,
                }]
            ),
            DiscoveryStep::Failed(_)
        ));
    }
}
