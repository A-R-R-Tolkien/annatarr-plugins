use std::collections::BTreeSet;

use annatarr_plugin_sdk::discovery::*;
use serde_json::Value;

use crate::valid_id;

pub const HOST: &str = "api.tvmaze.com";

const PAGE_SIZE: usize = 25;
const SHOWS_PER_UPSTREAM_PAGE: usize = 10;

const FEEDS: &[(&str, &str)] = &[
    ("tvmaze-schedule", "TVmaze: Airing today"),
    ("tvmaze-web-schedule", "TVmaze: Streaming today"),
    ("tvmaze-shows", "TVmaze shows"),
];

fn strip_html(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut in_tag = false;
    for ch in input.chars() {
        match ch {
            '<' => in_tag = true,
            '>' => in_tag = false,
            _ if !in_tag => out.push(ch),
            _ => {}
        }
    }
    out.replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .trim()
        .chars()
        .take(400)
        .collect()
}

fn parse_show(show: &Value) -> Option<(u64, Recommendation)> {
    let id = show["id"].as_u64().filter(|id| *id > 0)?;
    let title = show["name"].as_str()?.trim();
    if title.is_empty() {
        return None;
    }
    let year = show["premiered"]
        .as_str()
        .and_then(|s| s.get(..4))
        .and_then(|y| y.parse().ok());
    let overview = show["summary"]
        .as_str()
        .map(strip_html)
        .unwrap_or_default();
    let poster = show["image"]["medium"]
        .as_str()
        .or_else(|| show["image"]["original"].as_str())
        .map(str::trim)
        .filter(|u| u.starts_with("https://") && u.len() <= 1024)
        .map(ToOwned::to_owned);
    let mut external_ids = vec![("tvmaze_id".into(), id.to_string())];
    if let Some(tvdb) = show["externals"]["thetvdb"].as_u64().filter(|v| *v > 0) {
        external_ids.push(("tvdb_id".into(), tvdb.to_string()));
    }
    if let Some(imdb) = show["externals"]["imdb"]
        .as_str()
        .map(str::trim)
        .filter(|s| valid_id(s))
    {
        external_ids.push(("imdb_id".into(), imdb.into()));
    }
    Some((
        id,
        Recommendation {
            title: title.into(),
            year,
            overview,
            poster,
            external_ids,
        },
    ))
}

pub fn list_feeds() -> Vec<Feed> {
    FEEDS
        .iter()
        .map(|&(id, title)| Feed {
            id: id.into(),
            title: title.into(),
            media_type: "show".into(),
        })
        .collect()
}

pub fn handles_feed(feed_id: &str) -> bool {
    FEEDS.iter().any(|f| f.0 == feed_id)
}

pub fn discover(feed_id: &str, number: u32, responses: Vec<HttpResponse>) -> DiscoveryStep {
    if !handles_feed(feed_id) || !(1..=1000).contains(&number) {
        return DiscoveryStep::Failed("Invalid feed or page".into());
    }
    let Some(response) = responses.first() else {
        let url = match feed_id {
            "tvmaze-schedule" => format!("https://{HOST}/schedule"),
            "tvmaze-web-schedule" => format!("https://{HOST}/schedule/web"),
            "tvmaze-shows" => {
                let upstream_page = (number - 1) / SHOWS_PER_UPSTREAM_PAGE as u32;
                format!("https://{HOST}/shows?page={upstream_page}")
            }
            _ => return DiscoveryStep::Failed("Invalid feed".into()),
        };
        return DiscoveryStep::Need(NeedMore {
            state: vec![],
            requests: vec![HttpRequest {
                id: 1,
                url,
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
        return DiscoveryStep::Failed("TVmaze unavailable".into());
    };

    let mut seen = BTreeSet::new();
    let mut all_items = Vec::new();
    for entry in entries {
        let show = match feed_id {
            "tvmaze-schedule" => &entry["show"],
            "tvmaze-web-schedule" => {
                let embedded = &entry["_embedded"]["show"];
                if embedded.is_object() {
                    embedded
                } else {
                    &entry["show"]
                }
            }
            "tvmaze-shows" => entry,
            _ => break,
        };
        if let Some((id, item)) = parse_show(show)
            && seen.insert(id)
        {
            all_items.push(item);
        }
    }

    let start = if feed_id == "tvmaze-shows" {
        ((number as usize - 1) % SHOWS_PER_UPSTREAM_PAGE) * PAGE_SIZE
    } else {
        (number as usize - 1).saturating_mul(PAGE_SIZE)
    };
    if start >= all_items.len() {
        return DiscoveryStep::Done(Page {
            items: vec![],
            next_page: None,
        });
    }
    let end = (start + PAGE_SIZE).min(all_items.len());
    let has_more_in_upstream = all_items.len() > end;
    let has_next_upstream = feed_id == "tvmaze-shows"
        && (number as usize % SHOWS_PER_UPSTREAM_PAGE == 0)
        && all_items.len() >= 200;
    let next_page = (has_more_in_upstream || has_next_upstream).then_some(number + 1);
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
    fn strips_html_and_decodes_entities() {
        assert_eq!(
            strip_html("<p>Tom &amp; Jerry &lt;classic&gt; &quot;show&quot; &#39;1940&#39;</p>"),
            "Tom & Jerry <classic> \"show\" '1940'"
        );
    }

    #[test]
    fn builds_expected_urls_without_credentials() {
        let DiscoveryStep::Need(n1) = discover("tvmaze-schedule", 1, vec![]) else {
            panic!("expected request");
        };
        assert_eq!(n1.requests[0].url, "https://api.tvmaze.com/schedule");
        assert!(n1.requests[0].credential.is_none());

        let DiscoveryStep::Need(n2) = discover("tvmaze-shows", 11, vec![]) else {
            panic!("expected request");
        };
        assert_eq!(n2.requests[0].url, "https://api.tvmaze.com/shows?page=1");
    }

    #[test]
    fn deduplicates_schedule_and_parses_web_schedule_and_shows() {
        let schedule = br#"[
            {"show": {"id": 82, "name": "Game of Thrones", "premiered": "2011-04-17", "summary": "<p>Winter &amp; fire.</p>", "image": {"medium": "https://static.tvmaze.com/uploads/images/medium_portrait/1/2.jpg"}, "externals": {"thetvdb": 121361, "imdb": "tt0944947"}}},
            {"show": {"id": 82, "name": "Game of Thrones", "premiered": "2011-04-17"}}
        ]"#;
        let DiscoveryStep::Done(page) = discover("tvmaze-schedule", 1, ok_response(schedule))
        else {
            panic!("expected page");
        };
        assert_eq!(page.items.len(), 1);
        assert_eq!(page.items[0].title, "Game of Thrones");
        assert_eq!(page.items[0].year, Some(2011));
        assert_eq!(page.items[0].overview, "Winter & fire.");
        assert_eq!(
            page.items[0].poster.as_deref(),
            Some("https://static.tvmaze.com/uploads/images/medium_portrait/1/2.jpg")
        );
        assert_eq!(
            page.items[0].external_ids,
            vec![
                ("tvmaze_id".into(), "82".into()),
                ("tvdb_id".into(), "121361".into()),
                ("imdb_id".into(), "tt0944947".into()),
            ]
        );
        assert_eq!(page.next_page, None);

        let web = br#"[
            {"_embedded": {"show": {"id": 500, "name": "Web Show", "premiered": "2024-01-01", "externals": {"thetvdb": 999}}}}
        ]"#;
        let DiscoveryStep::Done(page) = discover("tvmaze-web-schedule", 1, ok_response(web))
        else {
            panic!("expected page");
        };
        assert_eq!(page.items.len(), 1);
        assert_eq!(page.items[0].title, "Web Show");
        assert_eq!(
            page.items[0].external_ids,
            vec![
                ("tvmaze_id".into(), "500".into()),
                ("tvdb_id".into(), "999".into()),
            ]
        );

        let shows: Vec<Value> = (1..=30)
            .map(|i| {
                serde_json::json!({"id": i, "name": format!("Show {i}"), "premiered": "2023-05-01"})
            })
            .collect();
        let body = serde_json::to_vec(&shows).unwrap();
        let DiscoveryStep::Done(p1) = discover("tvmaze-shows", 1, ok_response(&body)) else {
            panic!("expected page 1");
        };
        assert_eq!(p1.items.len(), 25);
        assert_eq!(p1.next_page, Some(2));

        let DiscoveryStep::Done(p2) = discover("tvmaze-shows", 2, ok_response(&body)) else {
            panic!("expected page 2");
        };
        assert_eq!(p2.items.len(), 5);
        assert_eq!(p2.items[0].title, "Show 26");
        assert_eq!(p2.next_page, None);
    }

    #[test]
    fn rejects_invalid_feed_and_page() {
        assert!(matches!(
            discover("missing", 1, vec![]),
            DiscoveryStep::Failed(_)
        ));
        assert!(matches!(
            discover("tvmaze-shows", 0, vec![]),
            DiscoveryStep::Failed(_)
        ));
    }
}
