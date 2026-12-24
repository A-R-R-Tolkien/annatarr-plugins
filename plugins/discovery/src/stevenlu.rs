use annatarr_plugin_sdk::discovery::*;
use serde_json::Value;

use crate::valid_id;

pub const HOST: &str = "popular-movies-data.stevenlu.com";

const FEED_ID: &str = "stevenlu-popular";
const PAGE_SIZE: usize = 25;
const FEED_URL: &str = "https://popular-movies-data.stevenlu.com/movies.json";

pub fn list_feeds() -> Vec<Feed> {
    vec![Feed {
        id: FEED_ID.into(),
        title: "StevenLu popular movies".into(),
        media_type: "movie".into(),
    }]
}

pub fn handles_feed(feed_id: &str) -> bool {
    feed_id == FEED_ID
}

pub fn discover(feed_id: &str, number: u32, responses: Vec<HttpResponse>) -> DiscoveryStep {
    if feed_id != FEED_ID || !(1..=1000).contains(&number) {
        return DiscoveryStep::Failed("Invalid feed or page".into());
    }
    let Some(response) = responses.first() else {
        return DiscoveryStep::Need(NeedMore {
            state: vec![],
            requests: vec![HttpRequest {
                id: 1,
                url: FEED_URL.into(),
                headers: vec![],
                credential: None,
            }],
        });
    };
    let parsed = serde_json::from_slice::<Value>(&response.body).ok();
    let Some(entries) = parsed
        .as_ref()
        .filter(|_| response.status == 200 && response.error.is_none())
        .and_then(Value::as_array)
    else {
        return DiscoveryStep::Failed("StevenLu feed unavailable".into());
    };
    let all_items: Vec<Recommendation> = entries
        .iter()
        .filter_map(|m| {
            let title = m["title"].as_str()?.trim();
            if title.is_empty() {
                return None;
            }
            let mut external_ids = Vec::new();
            if let Some(imdb) = m["imdb_id"].as_str().map(str::trim).filter(|s| valid_id(s)) {
                external_ids.push(("imdb_id".into(), imdb.into()));
            }
            if let Some(tmdb) = m["tmdb_id"].as_u64().filter(|id| *id > 0) {
                external_ids.push(("tmdb_id".into(), tmdb.to_string()));
            }
            if external_ids.is_empty() {
                return None;
            }
            let poster = m["poster_url"]
                .as_str()
                .map(str::trim)
                .filter(|u| u.starts_with("https://") && u.len() <= 1024)
                .map(ToOwned::to_owned);
            Some(Recommendation {
                title: title.into(),
                year: m["year"].as_u64().and_then(|y| u16::try_from(y).ok()),
                overview: m["overview"]
                    .as_str()
                    .unwrap_or_default()
                    .chars()
                    .take(400)
                    .collect(),
                poster,
                external_ids,
            })
        })
        .collect();

    let start = (number as usize - 1).saturating_mul(PAGE_SIZE);
    if start >= all_items.len() {
        return DiscoveryStep::Done(Page {
            items: vec![],
            next_page: None,
        });
    }
    let end = (start + PAGE_SIZE).min(all_items.len());
    let next_page = (all_items.len() > end).then_some(number + 1);
    DiscoveryStep::Done(Page {
        items: all_items[start..end].to_vec(),
        next_page,
    })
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
    fn requests_public_json_without_credential() {
        let DiscoveryStep::Need(need) = discover("stevenlu-popular", 1, vec![]) else {
            panic!("expected request");
        };
        assert_eq!(need.requests[0].url, FEED_URL);
        assert!(need.requests[0].credential.is_none());
    }

    #[test]
    fn parses_ids_posters_and_paginates_in_memory() {
        let mut arr = Vec::new();
        for i in 1..=27 {
            arr.push(serde_json::json!({
                "title": format!("Movie {i}"),
                "year": 2025,
                "imdb_id": format!("tt{i:07}"),
                "tmdb_id": i,
                "poster_url": if i == 1 { "https://image.tmdb.org/t/p/w342/a.jpg" } else { "http://insecure.invalid/b.jpg" }
            }));
        }
        arr.push(serde_json::json!({"title": "No ID"}));
        let body = serde_json::to_vec(&arr).unwrap();

        let DiscoveryStep::Done(p1) = discover("stevenlu-popular", 1, ok_response(&body)) else {
            panic!("expected page 1");
        };
        assert_eq!(p1.items.len(), 25);
        assert_eq!(p1.next_page, Some(2));
        assert_eq!(
            p1.items[0].poster.as_deref(),
            Some("https://image.tmdb.org/t/p/w342/a.jpg")
        );
        assert!(p1.items[1].poster.is_none());
        assert_eq!(
            p1.items[0].external_ids,
            vec![
                ("imdb_id".into(), "tt0000001".into()),
                ("tmdb_id".into(), "1".into()),
            ]
        );

        let DiscoveryStep::Done(p2) = discover("stevenlu-popular", 2, ok_response(&body)) else {
            panic!("expected page 2");
        };
        assert_eq!(p2.items.len(), 2);
        assert_eq!(p2.next_page, None);
    }

    #[test]
    fn rejects_invalid_feed_or_bad_status() {
        assert!(matches!(
            discover("other", 1, vec![]),
            DiscoveryStep::Failed(_)
        ));
        assert!(matches!(
            discover(
                "stevenlu-popular",
                1,
                vec![HttpResponse {
                    id: 1,
                    status: 503,
                    body: b"[]".to_vec(),
                    error: None,
                }]
            ),
            DiscoveryStep::Failed(_)
        ));
    }
}
