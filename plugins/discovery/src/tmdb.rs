use annatarr_plugin_sdk::discovery::*;
use serde_json::Value;

pub const HOST: &str = "api.themoviedb.org";

const FEEDS: &[(&str, &str, &str, &str)] = &[
    ("trending", "Trending this week", "movie", "trending/movie/week"),
    ("popular", "Popular movies", "movie", "movie/popular"),
    ("top-rated", "Top rated", "movie", "movie/top_rated"),
    ("upcoming", "Coming soon", "movie", "movie/upcoming"),
    ("tv-trending", "Trending shows", "show", "trending/tv/week"),
    ("tv-popular", "Popular shows", "show", "tv/popular"),
    ("tv-top-rated", "Top rated shows", "show", "tv/top_rated"),
    ("tv-on-the-air", "On the air", "show", "tv/on_the_air"),
];

pub fn list_feeds() -> Vec<Feed> {
    FEEDS
        .iter()
        .map(|&(id, title, media_type, _)| Feed {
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
    let Some(&(_, _, media_type, path)) = FEEDS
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
                url: format!("https://{HOST}/3/{path}?page={number}"),
                headers: vec![],
                credential: Some("tmdb".into()),
            }],
        });
    };
    let parsed = serde_json::from_slice::<Value>(&response.body).ok();
    let Some(data) = parsed.filter(|d| {
        response.status == 200 && response.error.is_none() && d["results"].is_array()
    }) else {
        return DiscoveryStep::Failed("TMDB unavailable".into());
    };
    let items = data["results"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|m| m["adult"] != true)
        .filter_map(|m| {
            let id = m["id"].as_u64().filter(|id| *id > 0)?;
            let (title, date) = if media_type == "show" {
                (
                    m["name"].as_str().or_else(|| m["title"].as_str())?,
                    m["first_air_date"]
                        .as_str()
                        .or_else(|| m["release_date"].as_str()),
                )
            } else {
                (
                    m["title"].as_str().or_else(|| m["name"].as_str())?,
                    m["release_date"]
                        .as_str()
                        .or_else(|| m["first_air_date"].as_str()),
                )
            };
            Some(Recommendation {
                title: title.into(),
                year: date
                    .and_then(|s| s.get(..4))
                    .and_then(|y| y.parse().ok()),
                overview: m["overview"]
                    .as_str()
                    .unwrap_or_default()
                    .chars()
                    .take(400)
                    .collect(),
                poster: m["poster_path"]
                    .as_str()
                    .map(|p| format!("https://image.tmdb.org/t/p/w342{p}")),
                external_ids: vec![("tmdb_id".into(), id.to_string())],
            })
        })
        .take(50)
        .collect();
    let next_page = (u64::from(number)
        < data["total_pages"].as_u64().unwrap_or_default().min(500))
    .then_some(number + 1);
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
        assert_eq!(feeds.len(), 8);
        assert_eq!(feeds.iter().filter(|f| f.media_type == "movie").count(), 4);
        assert_eq!(feeds.iter().filter(|f| f.media_type == "show").count(), 4);
        assert!(feeds.iter().any(|f| f.id == "popular" && f.media_type == "movie"));
        assert!(feeds.iter().any(|f| f.id == "tv-popular" && f.media_type == "show"));
    }

    #[test]
    fn parses_movies_and_filters_adult_with_pagination() {
        let step = discover("popular", 1, vec![]);
        let DiscoveryStep::Need(need) = step else {
            panic!("expected request");
        };
        assert_eq!(
            need.requests[0].url,
            "https://api.themoviedb.org/3/movie/popular?page=1"
        );
        assert_eq!(need.requests[0].credential.as_deref(), Some("tmdb"));

        let body = br#"{
            "results": [
                {"id": 603, "title": "The Matrix", "release_date": "1999-03-31", "overview": "Hackers.", "poster_path": "/m.jpg", "adult": false},
                {"id": 999, "title": "Blocked", "adult": true}
            ],
            "total_pages": 3
        }"#;
        let DiscoveryStep::Done(page) = discover("popular", 1, ok_response(body)) else {
            panic!("expected page");
        };
        assert_eq!(page.items.len(), 1);
        assert_eq!(page.items[0].title, "The Matrix");
        assert_eq!(page.items[0].year, Some(1999));
        assert_eq!(
            page.items[0].poster.as_deref(),
            Some("https://image.tmdb.org/t/p/w342/m.jpg")
        );
        assert_eq!(
            page.items[0].external_ids,
            vec![("tmdb_id".into(), "603".into())]
        );
        assert_eq!(page.next_page, Some(2));
    }

    #[test]
    fn parses_tv_shows_using_name_and_first_air_date() {
        let step = discover("tv-popular", 2, vec![]);
        let DiscoveryStep::Need(need) = step else {
            panic!("expected request");
        };
        assert_eq!(
            need.requests[0].url,
            "https://api.themoviedb.org/3/tv/popular?page=2"
        );

        let body = br#"{
            "results": [
                {"id": 95396, "name": "Severance", "first_air_date": "2022-02-18", "overview": "Macrodata.", "poster_path": "/sev.jpg"}
            ],
            "total_pages": 2
        }"#;
        let DiscoveryStep::Done(page) = discover("tv-popular", 2, ok_response(body)) else {
            panic!("expected page");
        };
        assert_eq!(page.items.len(), 1);
        assert_eq!(page.items[0].title, "Severance");
        assert_eq!(page.items[0].year, Some(2022));
        assert_eq!(
            page.items[0].poster.as_deref(),
            Some("https://image.tmdb.org/t/p/w342/sev.jpg")
        );
        assert_eq!(
            page.items[0].external_ids,
            vec![("tmdb_id".into(), "95396".into())]
        );
        assert_eq!(page.next_page, None);
    }

    #[test]
    fn rejects_invalid_feed_and_page() {
        assert!(matches!(discover("missing", 1, vec![]), DiscoveryStep::Failed(_)));
        assert!(matches!(discover("popular", 0, vec![]), DiscoveryStep::Failed(_)));
        assert!(matches!(discover("popular", 501, vec![]), DiscoveryStep::Failed(_)));
    }
}
