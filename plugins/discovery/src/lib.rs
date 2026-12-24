use annatarr_plugin_sdk::discovery::*;

mod mdblist;
mod stevenlu;
mod tmdb;
mod trakt;
mod tvmaze;

pub(crate) fn valid_id(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 100
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))
}

fn host_allowed(allowed_hosts: &[String], target: &str) -> bool {
    allowed_hosts
        .iter()
        .any(|h| h.eq_ignore_ascii_case(target))
}

struct Discovery;

impl Guest for Discovery {
    fn list_feeds() -> Vec<Feed> {
        let mut feeds = Vec::with_capacity(22);
        feeds.extend(tmdb::list_feeds());
        feeds.extend(trakt::list_feeds());
        feeds.extend(mdblist::list_feeds());
        feeds.extend(stevenlu::list_feeds());
        feeds.extend(tvmaze::list_feeds());
        feeds
    }

    fn list_feeds_for_hosts(allowed_hosts: Vec<String>) -> Vec<FilteredFeed> {
        let mut feeds = Vec::new();
        if host_allowed(&allowed_hosts, tmdb::HOST) {
            feeds.extend(tmdb::list_feeds());
        }
        if host_allowed(&allowed_hosts, trakt::HOST) {
            feeds.extend(trakt::list_feeds());
        }
        if host_allowed(&allowed_hosts, mdblist::HOST) {
            feeds.extend(mdblist::list_feeds());
        }
        if host_allowed(&allowed_hosts, stevenlu::HOST) {
            feeds.extend(stevenlu::list_feeds());
        }
        if host_allowed(&allowed_hosts, tvmaze::HOST) {
            feeds.extend(tvmaze::list_feeds());
        }
        feeds
            .into_iter()
            .map(|f| FilteredFeed {
                id: f.id,
                title: f.title,
                media_type: f.media_type,
            })
            .collect()
    }

    fn discover(
        feed_id: String,
        number: u32,
        responses: Vec<HttpResponse>,
        _: Vec<u8>,
    ) -> DiscoveryStep {
        if tmdb::handles_feed(&feed_id) {
            tmdb::discover(&feed_id, number, responses)
        } else if trakt::handles_feed(&feed_id) {
            trakt::discover(&feed_id, number, responses)
        } else if mdblist::handles_feed(&feed_id) {
            mdblist::discover(&feed_id, number, responses)
        } else if stevenlu::handles_feed(&feed_id) {
            stevenlu::discover(&feed_id, number, responses)
        } else if tvmaze::handles_feed(&feed_id) {
            tvmaze::discover(&feed_id, number, responses)
        } else {
            DiscoveryStep::Failed("Invalid feed or page".into())
        }
    }
}

#[cfg(target_arch = "wasm32")]
export_discovery!(Discovery);

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;

    #[test]
    fn list_feeds_returns_all_22_unique_feeds() {
        let feeds = Discovery::list_feeds();
        assert_eq!(feeds.len(), 22);
        let ids: BTreeSet<&str> = feeds.iter().map(|f| f.id.as_str()).collect();
        assert_eq!(ids.len(), 22);
    }

    #[test]
    fn filters_feeds_by_allowed_hosts() {
        let tmdb_only = Discovery::list_feeds_for_hosts(vec!["api.themoviedb.org".into()]);
        assert_eq!(tmdb_only.len(), 8);
        assert!(tmdb_only.iter().any(|f| f.id == "trending"));
        assert!(tmdb_only.iter().any(|f| f.id == "tv-popular"));

        let free_only = Discovery::list_feeds_for_hosts(vec![
            "api.tvmaze.com".into(),
            "popular-movies-data.stevenlu.com".into(),
        ]);
        assert_eq!(free_only.len(), 4);
        assert!(free_only.iter().any(|f| f.id == "stevenlu-popular"));
        assert!(free_only.iter().any(|f| f.id == "tvmaze-schedule"));
        assert!(free_only.iter().any(|f| f.id == "tvmaze-web-schedule"));
        assert!(free_only.iter().any(|f| f.id == "tvmaze-shows"));

        let case_insensitive = Discovery::list_feeds_for_hosts(vec!["API.TRAKT.TV".into()]);
        assert_eq!(case_insensitive.len(), 6);

        assert!(Discovery::list_feeds_for_hosts(vec![]).is_empty());
    }

    #[test]
    fn dispatches_to_matching_provider() {
        assert!(matches!(
            Discovery::discover("trending".into(), 1, vec![], vec![]),
            DiscoveryStep::Need(n) if n.requests[0].url.contains("api.themoviedb.org")
        ));
        assert!(matches!(
            Discovery::discover("trakt-movies-trending".into(), 1, vec![], vec![]),
            DiscoveryStep::Need(n) if n.requests[0].url.contains("api.trakt.tv")
        ));
        assert!(matches!(
            Discovery::discover("mdblist-top-movies".into(), 1, vec![], vec![]),
            DiscoveryStep::Need(n) if n.requests[0].url.contains("api.mdblist.com")
        ));
        assert!(matches!(
            Discovery::discover("stevenlu-popular".into(), 1, vec![], vec![]),
            DiscoveryStep::Need(n) if n.requests[0].url.contains("popular-movies-data.stevenlu.com")
        ));
        assert!(matches!(
            Discovery::discover("tvmaze-schedule".into(), 1, vec![], vec![]),
            DiscoveryStep::Need(n) if n.requests[0].url.contains("api.tvmaze.com")
        ));
        assert!(matches!(
            Discovery::discover("nonexistent".into(), 1, vec![], vec![]),
            DiscoveryStep::Failed(_)
        ));
    }
}
