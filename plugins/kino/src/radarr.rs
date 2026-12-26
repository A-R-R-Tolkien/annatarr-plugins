use annatarr_plugin_sdk::HttpRequest;
use serde::Deserialize;

use super::*;
use crate::certifications::MovieCertification;
use crate::metadata::{
    CollectionDetails, CollectionPart, CreditEntry, MovieDetails, MovieMetadataProvider, SearchHit,
    SearchPage, YoutubeId, url_encode_query,
};
use crate::provider;

/// Set to `true` to apply localized overview and poster from `Translations`
/// when the `language` plugin setting is configured.
const ENABLE_TRANSLATIONS: bool = false;

fn deserialize_null_default<'de, D, T>(deserializer: D) -> Result<T, D::Error>
where
    T: Default + Deserialize<'de>,
    D: serde::Deserializer<'de>,
{
    Ok(Option::deserialize(deserializer)?.unwrap_or_default())
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Rating {
    #[serde(default, alias = "count", alias = "Votes", alias = "votes")]
    count: Option<i64>,
    #[serde(default, alias = "value")]
    value: Option<f64>,
    #[serde(default, alias = "origin")]
    origin: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "PascalCase")]
struct MovieRatings {
    #[serde(default, alias = "tmdb")]
    tmdb: Option<Rating>,
    #[serde(default, alias = "imdb")]
    imdb: Option<Rating>,
    #[serde(default, alias = "rottenTomatoes")]
    rotten_tomatoes: Option<Rating>,
    #[serde(default, alias = "trakt")]
    trakt: Option<Rating>,
    #[serde(default, alias = "metacritic")]
    metacritic: Option<Rating>,
}

impl MovieRatings {
    fn by_source(&self, source: &str) -> Option<&Rating> {
        match source {
            s if s.eq_ignore_ascii_case("tmdb") => self.tmdb.as_ref(),
            s if s.eq_ignore_ascii_case("imdb") => self.imdb.as_ref(),
            s if s.eq_ignore_ascii_case("rottentomatoes") => self.rotten_tomatoes.as_ref(),
            s if s.eq_ignore_ascii_case("trakt") => self.trakt.as_ref(),
            s if s.eq_ignore_ascii_case("metacritic") => self.metacritic.as_ref(),
            _ => None,
        }
    }
}

#[derive(Debug, Deserialize)]
#[serde(untagged)]
enum RatingsField {
    List(Vec<Rating>),
    Map(MovieRatings),
    #[allow(dead_code)]
    Other(serde_json::Value),
}

impl RatingsField {
    fn by_source(&self, source: &str) -> Option<&Rating> {
        match self {
            Self::List(list) => list.iter().find(|r| {
                r.origin
                    .as_deref()
                    .is_some_and(|o| o.eq_ignore_ascii_case(source))
            }),
            Self::Map(map) => map.by_source(source),
            Self::Other(_) => None,
        }
    }
}

#[derive(Debug, Deserialize, PartialEq, Eq)]
#[repr(u32)]
pub enum Genres {
    Action = 28,
    Adventure = 12,
    Animation = 16,
    Comedy = 35,
    Crime = 80,
    Documentary = 99,
    Drama = 18,
    Family = 10751,
    Fantasy = 14,
    History = 36,
    Horror = 27,
    Music = 10402,
    Mystery = 9648,
    Romance = 10749,
    #[serde(rename = "Science Fiction", alias = "Sci-Fi")]
    ScienceFiction = 878,
    #[serde(rename = "TV Movie")]
    Tvmovie = 10770,
    Thriller = 53,
    War = 10752,
    Western = 37,
    #[serde(other)]
    Unknown = 0,
}

impl Genres {
    pub fn as_str(&self) -> Option<&'static str> {
        match self {
            Self::Action => Some("Action"),
            Self::Adventure => Some("Adventure"),
            Self::Animation => Some("Animation"),
            Self::Comedy => Some("Comedy"),
            Self::Crime => Some("Crime"),
            Self::Documentary => Some("Documentary"),
            Self::Drama => Some("Drama"),
            Self::Family => Some("Family"),
            Self::Fantasy => Some("Fantasy"),
            Self::History => Some("History"),
            Self::Horror => Some("Horror"),
            Self::Music => Some("Music"),
            Self::Mystery => Some("Mystery"),
            Self::Romance => Some("Romance"),
            Self::ScienceFiction => Some("Science Fiction"),
            Self::Tvmovie => Some("TV Movie"),
            Self::Thriller => Some("Thriller"),
            Self::War => Some("War"),
            Self::Western => Some("Western"),
            Self::Unknown => None,
        }
    }
}

#[derive(Debug, Clone, Default, Deserialize, PartialEq, Eq)]
pub enum ImageType {
    #[serde(alias = "poster")]
    Poster,
    #[serde(alias = "banner")]
    Banner,
    #[serde(alias = "fanart")]
    Fanart,
    #[serde(alias = "screenshot")]
    Screenshot,
    #[serde(alias = "headshot")]
    Headshot,
    #[serde(alias = "clearlogo")]
    Clearlogo,
    #[default]
    #[serde(other)]
    Unknown,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "PascalCase")]
struct PeopleImages {
    #[serde(
        default,
        rename = "CoverType",
        alias = "coverType",
        deserialize_with = "deserialize_null_default"
    )]
    image_type: ImageType,
    #[serde(
        default,
        alias = "url",
        deserialize_with = "deserialize_null_default"
    )]
    url: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct People {
    #[serde(
        default,
        alias = "name",
        deserialize_with = "deserialize_null_default"
    )]
    name: String,
    #[allow(dead_code)]
    #[serde(default, alias = "order")]
    order: Option<usize>,
    #[serde(default, alias = "job")]
    job: Option<String>,
    #[serde(default, alias = "character")]
    character: Option<String>,
    #[allow(dead_code)]
    #[serde(default, alias = "department")]
    department: Option<String>,
    #[allow(dead_code)]
    #[serde(
        default,
        alias = "tmdbId",
        deserialize_with = "deserialize_null_default"
    )]
    tmdb_id: u64,
    #[serde(
        default,
        alias = "images",
        deserialize_with = "deserialize_null_default"
    )]
    images: Vec<PeopleImages>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct MovieCredits {
    #[serde(
        default,
        alias = "cast",
        deserialize_with = "deserialize_null_default"
    )]
    cast: Vec<People>,
    #[serde(
        default,
        alias = "crew",
        deserialize_with = "deserialize_null_default"
    )]
    crew: Vec<People>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct SearchMovie {
    #[serde(
        default,
        rename = "TmdbId",
        alias = "tmdbId",
        deserialize_with = "deserialize_null_default"
    )]
    id: u64,
    #[serde(
        default,
        alias = "title",
        deserialize_with = "deserialize_null_default"
    )]
    title: String,
    #[serde(default, alias = "year")]
    year: Option<i64>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "PascalCase")]
struct RadarrCollection {
    #[serde(
        default,
        rename = "TmdbId",
        alias = "tmdbId",
        deserialize_with = "deserialize_null_default"
    )]
    tmdb_id: u64,
    #[serde(
        default,
        alias = "title",
        alias = "Name",
        alias = "name",
        deserialize_with = "deserialize_null_default"
    )]
    title: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
struct RadarrCollectionMovie {
    #[serde(
        default,
        rename = "TmdbId",
        alias = "tmdbId",
        deserialize_with = "deserialize_null_default"
    )]
    tmdb_id: u64,
    #[serde(
        default,
        alias = "title",
        deserialize_with = "deserialize_null_default"
    )]
    title: String,
    #[serde(default, alias = "year")]
    year: Option<i64>,
    #[serde(
        default,
        alias = "images",
        deserialize_with = "deserialize_null_default"
    )]
    images: Vec<Image>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
struct RadarrCollectionDetails {
    #[serde(default, alias = "overview")]
    overview: Option<String>,
    #[serde(
        default,
        alias = "images",
        deserialize_with = "deserialize_null_default"
    )]
    images: Vec<Image>,
    #[serde(
        default,
        alias = "movies",
        deserialize_with = "deserialize_null_default"
    )]
    movies: Vec<RadarrCollectionMovie>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Movie {
    #[serde(rename = "TmdbId", alias = "tmdbId")]
    id: u64,
    #[serde(
        default,
        alias = "title",
        deserialize_with = "deserialize_null_default"
    )]
    title: String,
    #[serde(default, alias = "movieRatings")]
    movie_ratings: Option<MovieRatings>,
    #[serde(default, alias = "ratings")]
    ratings: Option<RatingsField>,
    #[serde(
        default,
        alias = "genres",
        deserialize_with = "deserialize_null_default"
    )]
    genres: Vec<Genres>,
    #[serde(
        default,
        alias = "certifications",
        deserialize_with = "deserialize_null_default"
    )]
    certifications: Vec<MovieCertification>,
    #[serde(
        default,
        alias = "translations",
        deserialize_with = "deserialize_null_default"
    )]
    translations: Vec<MovieTranslation>,
    #[serde(default, alias = "studio")]
    studio: Option<String>,
    #[serde(default, alias = "images")]
    images: Option<Vec<Image>>,
    #[serde(default, alias = "credits")]
    credits: Option<MovieCredits>,
    #[allow(dead_code)]
    #[serde(alias = "year")]
    year: Option<i64>,
    #[serde(alias = "imdbId")]
    imdb_id: Option<String>,
    #[serde(alias = "overview")]
    overview: Option<String>,
    #[serde(
        default,
        rename = "YoutubeTrailerId",
        alias = "youtubeTrailerId",
        alias = "YoutubeTrailer",
        alias = "youtubeTrailer"
    )]
    youtube_trailer: Option<YoutubeId>,
    #[serde(alias = "runtime")]
    runtime: Option<i64>,
    #[serde(default, alias = "homepage")]
    homepage: Option<String>,
    #[serde(
        alias = "inCinema",
        alias = "InCinemas",
        alias = "inCinemas",
        alias = "PremierDate",
        alias = "premierDate"
    )]
    in_cinema: Option<String>,
    #[serde(alias = "premier")]
    premier: Option<String>,
    #[serde(default, alias = "collection")]
    collection: Option<RadarrCollection>,
}

fn normalize_lang(tag: &str) -> String {
    tag.trim().replace('_', "-").to_ascii_lowercase()
}

fn primary_lang(normalized: &str) -> &str {
    normalized.split('-').next().unwrap_or(normalized)
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct MovieTranslation {
    #[serde(
        default,
        alias = "language",
        alias = "LanguageCode",
        alias = "languageCode",
        deserialize_with = "deserialize_null_default"
    )]
    language: String,
    #[allow(dead_code)]
    #[serde(default, alias = "title")]
    title: Option<String>,
    #[serde(default, alias = "overview")]
    overview: Option<String>,
    #[serde(default, alias = "posterUrl")]
    poster_url: Option<String>,
    #[serde(
        default,
        alias = "images",
        deserialize_with = "deserialize_null_default"
    )]
    images: Vec<Image>,
}

impl MovieTranslation {
    fn poster_path(&self) -> Option<&str> {
        self.poster_url
            .as_deref()
            .and_then(tmdb_image_path)
            .or_else(|| self.images.iter().find_map(|i| i.image_path("poster")))
    }
}

impl Movie {
    fn rating(&self, source: &str) -> Option<&Rating> {
        self.movie_ratings
            .as_ref()
            .and_then(|mr| mr.by_source(source))
            .or_else(|| self.ratings.as_ref().and_then(|r| r.by_source(source)))
    }

    /// Finds the best matching translation for a BCP-47/ISO language tag.
    ///
    /// Normalizes `_` to `-` and compares case-insensitively, preferring an exact
    /// tag match before falling back to a primary subtag match (e.g. `fr-CA` -> `fr`).
    pub fn translation(&self, language: &str) -> Option<&MovieTranslation> {
        let target = normalize_lang(language);
        if target.is_empty() {
            return None;
        }
        let target_primary = primary_lang(&target);
        self.translations
            .iter()
            .find(|t| normalize_lang(&t.language) == target)
            .or_else(|| {
                self.translations.iter().find(|t| {
                    let cand = normalize_lang(&t.language);
                    !cand.is_empty() && primary_lang(&cand) == target_primary
                })
            })
    }

    #[allow(dead_code)]
    pub fn localized_title(&self, language: Option<&str>) -> &str {
        language
            .and_then(|lang| self.translation(lang))
            .and_then(|t| t.title.as_deref())
            .filter(|s| !s.is_empty())
            .unwrap_or(&self.title)
    }

    pub fn localized_overview(&self, language: Option<&str>) -> Option<&str> {
        language
            .and_then(|lang| self.translation(lang))
            .and_then(|t| t.overview.as_deref())
            .filter(|s| !s.is_empty())
            .or_else(|| self.overview.as_deref().filter(|s| !s.is_empty()))
    }

    pub fn localized_poster_path(&self, language: Option<&str>) -> Option<&str> {
        language
            .and_then(|lang| self.translation(lang))
            .and_then(MovieTranslation::poster_path)
            .or_else(|| {
                self.images
                    .iter()
                    .flatten()
                    .find_map(|i| i.image_path("poster"))
            })
    }
}

fn tmdb_image_path(url: &str) -> Option<&str> {
    let path = url
        .strip_prefix(Image::PREFIX)
        .or_else(|| url.strip_prefix("http://image.tmdb.org/t/p/"))?;
    path.find('/').map(|index| &path[index..])
}

#[derive(Debug, Clone, Deserialize)]
struct Image {
    #[serde(rename = "CoverType", alias = "coverType")]
    kind: Option<String>,
    #[serde(rename = "Url", alias = "url")]
    url: Option<String>,
}

impl Image {
    const PREFIX: &'static str = "https://image.tmdb.org/t/p/";
    fn image_path(&self, kind: &str) -> Option<&str> {
        if !self.kind.as_deref()?.eq_ignore_ascii_case(kind) {
            return None;
        }
        tmdb_image_path(self.url.as_deref()?)
    }
}

pub struct RadarrMovie {
    custom: bool,
}

impl RadarrMovie {
    const BASE: &'static str = "api.radarr.video";

    pub fn new(custom: bool) -> Self {
        Self { custom }
    }

    fn base(&self) -> String {
        provider::origin(self.custom, Self::BASE)
    }
}

impl MovieMetadataProvider for RadarrMovie {
    fn name(&self) -> &'static str {
        "Radarr"
    }

    fn build_request(&self, url: String) -> HttpRequest {
        HttpRequest {
            id: 1,
            url,
            headers: vec![
                ("Accept".into(), "application/json".into()),
                (
                    "User-Agent".into(),
                    concat!("Annatarr/", env!("CARGO_PKG_VERSION")).into(),
                ),
            ],
            credential: None,
        }
    }

    fn search_url(&self, item: &MediaItem) -> String {
        format!(
            "{}/v1/search?q={}",
            self.base(),
            url_encode_query(movie_title(item))
        )
    }

    fn details_url(&self, id: u64) -> String {
        format!("{}/v1/movie/{id}", self.base())
    }

    fn collection_url(&self, collection_id: u64) -> Option<String> {
        Some(format!("{}/v1/movie/collection/{collection_id}", self.base()))
    }

    fn parse_collection(&self, body: &[u8]) -> Result<CollectionDetails, String> {
        let col: RadarrCollectionDetails = serde_json::from_slice(body)
            .map_err(|err| format!("Invalid Radarr collection response: {err}"))?;
        let poster_path = col
            .images
            .iter()
            .find_map(|i| i.image_path("poster"))
            .map(str::to_owned);
        let parts = col
            .movies
            .into_iter()
            .filter(|m| m.tmdb_id > 0 && !m.title.trim().is_empty())
            .map(|m| {
                let poster_path = m
                    .images
                    .iter()
                    .find_map(|i| i.image_path("poster"))
                    .map(str::to_owned);
                CollectionPart {
                    id: m.tmdb_id,
                    title: m.title,
                    year: m.year,
                    poster_path,
                }
            })
            .collect();
        Ok(CollectionDetails {
            overview: col.overview.filter(|s| !s.trim().is_empty()),
            poster_path,
            parts,
        })
    }

    fn parse_search(&self, body: &[u8]) -> Result<SearchPage, String> {
        let movies: Vec<SearchMovie> = serde_json::from_slice(body)
            .map_err(|err| format!("Invalid Radarr search response: {err}"))?;
        Ok(SearchPage {
            hits: movies
                .into_iter()
                .filter(|m| m.id > 0)
                .map(|m| SearchHit {
                    id: m.id,
                    title: m.title,
                    year: m.year,
                })
                .collect(),
            has_more_pages: false,
        })
    }

    fn parse_details(&self, body: &[u8]) -> Result<MovieDetails, String> {
        let movie: Movie = serde_json::from_slice(body)
            .map_err(|err| format!("Invalid Radarr details response: {err}"))?;
        let language = ENABLE_TRANSLATIONS
            .then(|| annatarr_plugin_sdk::setting("language").filter(|v| v != "provider"))
            .flatten();

        let poster_path = movie
            .localized_poster_path(language.as_deref())
            .map(str::to_owned);
        let backdrop_path = movie
            .images
            .iter()
            .flatten()
            .find_map(|i| i.image_path("fanart"))
            .map(str::to_owned);
        let tmdb_rating = movie.rating("Tmdb").and_then(|r| r.value);
        let imdb_rating = movie.rating("Imdb").and_then(|r| r.value);
        let rotten_tomatoes_rating = movie.rating("RottenTomatoes").and_then(|r| r.value);
        let tmdb_votes = movie.rating("Tmdb").and_then(|r| r.count);

        let mut credits = Vec::new();
        if let Some(ref raw_credits) = movie.credits {
            for (section, rows, role) in [
                (
                    "cast",
                    raw_credits.cast.as_slice(),
                    (|p: &People| p.character.as_deref()) as fn(&People) -> Option<&str>,
                ),
                (
                    "crew",
                    raw_credits.crew.as_slice(),
                    (|p: &People| p.job.as_deref()) as fn(&People) -> Option<&str>,
                ),
            ] {
                for person in rows.iter().filter(|p| !p.name.trim().is_empty()).take(30) {
                    let profile_path = person
                        .images
                        .iter()
                        .find(|i| i.image_type == ImageType::Headshot)
                        .and_then(|i| tmdb_image_path(&i.url))
                        .map(str::to_owned);
                    credits.push(CreditEntry {
                        section: section.to_owned(),
                        name: person.name.clone(),
                        role: role(person).map(str::to_owned),
                        profile_path,
                    });
                }
            }
        }

        let genres = movie
            .genres
            .iter()
            .filter_map(|g| g.as_str().map(str::to_owned))
            .collect();
        let certifications = movie
            .certifications
            .iter()
            .filter_map(MovieCertification::to_code)
            .collect();
        let youtube_trailer = movie
            .youtube_trailer
            .as_ref()
            .filter(|t| !t.as_str().is_empty())
            .map(YoutubeId::url);
        let overview = movie
            .localized_overview(language.as_deref())
            .map(str::to_owned);
        let release_date = movie
            .in_cinema
            .or(movie.premier)
            .and_then(|s| s.get(..10).map(str::to_owned));

        let collection_id = movie
            .collection
            .as_ref()
            .map(|c| c.tmdb_id)
            .filter(|&id| id > 0);
        let collection_name = movie
            .collection
            .as_ref()
            .map(|c| c.title.trim().to_owned())
            .filter(|s| !s.is_empty());

        Ok(MovieDetails {
            tmdb_id: movie.id,
            imdb_id: movie.imdb_id,
            poster_path,
            backdrop_path,
            tmdb_rating,
            tmdb_votes,
            imdb_rating,
            rotten_tomatoes_rating,
            credits,
            genres,
            certifications,
            studio: movie.studio,
            youtube_trailer,
            homepage: movie.homepage,
            runtime: movie.runtime,
            overview,
            release_date,
            collection_id,
            collection_name,
            ..MovieDetails::default()
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use annatarr_plugin_sdk::{EnrichReplayHarness, configure};

    #[test]
    fn selects_year_and_maps_radarr_metadata_without_a_token() {
        let item = MediaItem {
            id: 1,
            title: "A Movie (1999)".into(),
            monitored: true,
            properties: PropertyBuilder::new().int("year", 1999).build(),
        };
        configure(vec![("metadata_provider".into(), "radarr".into())]);
        let (props,requests)=EnrichReplayHarness::run::<MoviePlugin,_>(&item,4,|r|{
            let body=match r.url.as_str(){
                "https://api.radarr.video/v1/search?q=A%20Movie"=>r#"[{"TmdbId":1,"Title":"A Movie","Year":1998},{"TmdbId":2,"Title":"A Movie","Year":1999}]"#,
                "https://api.radarr.video/v1/movie/2"=>r#"{"TmdbId":2,"ImdbId":"tt123","InCinema":"1999-10-15T00:00:00Z","Runtime":100,"Images":[{"CoverType":"Fanart","Url":"https://image.tmdb.org/t/p/original/bg.jpg"},{"CoverType":"Poster","Url":"https://image.tmdb.org/t/p/original/cover.jpg"}]}"#,
                _=>panic!("unexpected request")
            };
            HttpResponse{id:r.id,status:200,body:body.into(),error:None}
        }).unwrap();
        configure(vec![]);
        assert!(requests.iter().all(|r| r.request.credential.is_none()));
        assert_eq!(get_text(&props, "release_date"), Some("1999-10-15"));
        assert_eq!(get_text(&props, "poster_path"), Some("/cover.jpg"));
        assert_eq!(get_int(&props, "runtime"), Some(100));
    }

    #[test]
    fn deserializes_full_radarr_payload_and_maps_ratings() {
        let payload = r#"{
            "TmdbId": 603,
            "Title": "The Matrix",
            "ImdbId": "tt0133093",
            "InCinema": "1999-03-31T00:00:00Z",
            "Runtime": 136,
            "Studio": "Warner Bros. Pictures",
            "Homepage": "https://www.warnerbros.com/movies/matrix",
            "YoutubeTrailerId": "vKQi3bBA1y8",
            "Genres": ["Action", "Science Fiction", "TV Movie", "SomeFutureGenre"],
            "Certifications": [
                { "Country": "US", "Certification": "R" },
                { "Country": "GB", "Certification": "15" }
            ],
            "Ratings": [
                { "Count": 10774, "Value": 7.0, "Origin": "Tmdb", "Type": "User" }
            ],
            "MovieRatings": {
                "Tmdb": { "Count": 25000, "Value": 8.2, "Type": "User" },
                "Imdb": { "Count": 2000000, "Value": 8.7, "Type": "User" },
                "RottenTomatoes": { "Count": 200, "Value": 83, "Type": "User" },
                "Trakt": { "Count": 50000, "Value": 8.5, "Type": "User" },
                "Metacritic": { "Count": 35, "Value": 73, "Type": "User" }
            },
            "Credits": {
                "Cast": [
                    {
                        "Name": "Keanu Reeves",
                        "Order": 0,
                        "Character": "Neo",
                        "TmdbId": 6384,
                        "Images": [
                            { "CoverType": "Headshot", "Url": "https://image.tmdb.org/t/p/original/keanu.jpg" }
                        ]
                    }
                ],
                "Crew": [
                    {
                        "Name": "Lana Wachowski",
                        "Job": "Director",
                        "Department": "Directing",
                        "TmdbId": 9340
                    }
                ]
            }
        }"#;

        let movie: Movie = serde_json::from_str(payload).unwrap();
        assert_eq!(
            movie.genres,
            vec![
                Genres::Action,
                Genres::ScienceFiction,
                Genres::Tvmovie,
                Genres::Unknown,
            ]
        );
        assert_eq!(
            movie
                .youtube_trailer
                .as_ref()
                .map(YoutubeId::url)
                .as_deref(),
            Some("https://www.youtube.com/watch?v=vKQi3bBA1y8")
        );
        assert_eq!(movie.studio.as_deref(), Some("Warner Bros. Pictures"));
        assert_eq!(
            movie.certifications,
            vec![
                MovieCertification::US(crate::certifications::UsCertification::R),
                MovieCertification::GB(crate::certifications::GbCertification::Age15),
            ]
        );

        let credits = movie.credits.as_ref().unwrap();
        assert_eq!(credits.cast.len(), 1);
        assert_eq!(credits.cast[0].order, Some(0));
        assert_eq!(credits.cast[0].tmdb_id, 6384);
        assert_eq!(credits.cast[0].images[0].image_type, ImageType::Headshot);
        assert_eq!(credits.crew.len(), 1);
        assert_eq!(credits.crew[0].order, None);
        assert_eq!(credits.crew[0].job.as_deref(), Some("Director"));

        let item = MediaItem {
            id: 1,
            title: "The Matrix (1999)".into(),
            monitored: true,
            properties: PropertyBuilder::new()
                .text("tmdb_id", "603")
                .int("year", 1999)
                .build(),
        };
        configure(vec![("metadata_provider".into(), "radarr".into())]);
        let (props, _) = EnrichReplayHarness::run::<MoviePlugin, _>(&item, 4, |r| HttpResponse {
            id: r.id,
            status: 200,
            body: payload.into(),
            error: None,
        })
        .unwrap();
        configure(vec![]);
        assert_eq!(
            annatarr_plugin_sdk::get_real(&props, "tmdb_rating"),
            Some(8.2)
        );
        assert_eq!(
            annatarr_plugin_sdk::get_real(&props, "imdb_rating"),
            Some(8.7)
        );
        assert_eq!(
            annatarr_plugin_sdk::get_real(&props, "rotten_tomatoes_rating"),
            Some(83.0)
        );
        assert_eq!(get_int(&props, "tmdb_votes"), Some(25000));
        assert_eq!(
            annatarr_plugin_sdk::get_strings(&props, "genres"),
            Some(
                [
                    "Action".to_owned(),
                    "Science Fiction".to_owned(),
                    "TV Movie".to_owned(),
                ]
                .as_slice()
            )
        );
        assert_eq!(
            annatarr_plugin_sdk::get_strings(&props, "certifications"),
            Some(["US:R".to_owned(), "GB:15".to_owned()].as_slice())
        );
        assert_eq!(get_text(&props, "studio"), Some("Warner Bros. Pictures"));
        assert_eq!(
            get_text(&props, "youtube_trailer"),
            Some("https://www.youtube.com/watch?v=vKQi3bBA1y8")
        );
        assert_eq!(
            get_text(&props, "homepage"),
            Some("https://www.warnerbros.com/movies/matrix")
        );
        assert_eq!(
            annatarr_plugin_sdk::get_strings(&props, "tmdb_credits"),
            Some(
                [
                    r#"["cast","Keanu Reeves","Neo","/keanu.jpg"]"#.to_owned(),
                    r#"["crew","Lana Wachowski","Director",null]"#.to_owned(),
                ]
                .as_slice()
            )
        );
    }

    #[test]
    fn falls_back_to_ratings_list_when_movie_ratings_missing() {
        let payload = r#"{
            "TmdbId": 603,
            "Title": "The Matrix",
            "Ratings": [
                { "Count": 10774, "Value": 8.582, "Origin": "Tmdb", "Type": "User" },
                { "Count": 210, "Value": 96, "Origin": "RottenTomatoes", "Type": "User" }
            ]
        }"#;

        let item = MediaItem {
            id: 1,
            title: "The Matrix (1999)".into(),
            monitored: true,
            properties: PropertyBuilder::new()
                .text("tmdb_id", "603")
                .int("year", 1999)
                .build(),
        };
        configure(vec![("metadata_provider".into(), "radarr".into())]);
        let (props, _) = EnrichReplayHarness::run::<MoviePlugin, _>(&item, 4, |r| HttpResponse {
            id: r.id,
            status: 200,
            body: payload.into(),
            error: None,
        })
        .unwrap();
        configure(vec![]);
        assert_eq!(
            annatarr_plugin_sdk::get_real(&props, "tmdb_rating"),
            Some(8.582)
        );
        assert_eq!(annatarr_plugin_sdk::get_real(&props, "imdb_rating"), None);
        assert_eq!(
            annatarr_plugin_sdk::get_real(&props, "rotten_tomatoes_rating"),
            Some(96.0)
        );
    }

    #[test]
    fn matches_translations_with_exact_and_subtag_fallback_and_stays_disabled() {
        let payload = r#"{
            "TmdbId": 603,
            "Title": "The Matrix",
            "Overview": "Default English overview",
            "Images": [
                { "CoverType": "Poster", "Url": "https://image.tmdb.org/t/p/original/en.jpg" }
            ],
            "Translations": [
                {
                    "Language": "fr",
                    "Title": "Matrix",
                    "Overview": "Synopsis français",
                    "PosterUrl": "https://image.tmdb.org/t/p/original/fr.jpg"
                },
                {
                    "LanguageCode": "pt-BR",
                    "Title": "Matrix BR",
                    "Images": [
                        { "CoverType": "Poster", "Url": "https://image.tmdb.org/t/p/original/pt-br.jpg" }
                    ]
                },
                {
                    "Language": "de",
                    "Title": "Matrix DE"
                }
            ]
        }"#;

        let movie: Movie = serde_json::from_str(payload).unwrap();
        assert_eq!(movie.localized_title(Some("fr")), "Matrix");
        assert_eq!(
            movie.localized_overview(Some("fr")),
            Some("Synopsis français")
        );
        assert_eq!(movie.localized_poster_path(Some("fr")), Some("/fr.jpg"));

        // Primary subtag fallback: fr-CA -> fr
        assert_eq!(movie.localized_title(Some("fr-CA")), "Matrix");
        assert_eq!(movie.localized_poster_path(Some("fr-CA")), Some("/fr.jpg"));

        // Regional normalization and Images-based poster, overview falls back to base
        assert_eq!(movie.localized_title(Some("pt_BR")), "Matrix BR");
        assert_eq!(
            movie.localized_poster_path(Some("pt_BR")),
            Some("/pt-br.jpg")
        );
        assert_eq!(
            movie.localized_overview(Some("pt_BR")),
            Some("Default English overview")
        );

        // Missing poster and overview in translation fall back to base fields
        assert_eq!(movie.localized_title(Some("de")), "Matrix DE");
        assert_eq!(
            movie.localized_overview(Some("de")),
            Some("Default English overview")
        );
        assert_eq!(movie.localized_poster_path(Some("de")), Some("/en.jpg"));

        // Unmatched language falls back to base fields
        assert_eq!(movie.localized_title(Some("ja")), "The Matrix");
        assert_eq!(movie.localized_poster_path(Some("ja")), Some("/en.jpg"));

        // Disabled by default: setting language=fr does not alter step() output
        assert!(!ENABLE_TRANSLATIONS);
        let item = MediaItem {
            id: 1,
            title: "The Matrix (1999)".into(),
            monitored: true,
            properties: PropertyBuilder::new()
                .text("tmdb_id", "603")
                .int("year", 1999)
                .build(),
        };
        configure(vec![
            ("metadata_provider".into(), "radarr".into()),
            ("language".into(), "fr".into()),
        ]);
        let (props, _) = EnrichReplayHarness::run::<MoviePlugin, _>(&item, 4, |r| HttpResponse {
            id: r.id,
            status: 200,
            body: payload.into(),
            error: None,
        })
        .unwrap();
        configure(vec![]);
        assert_eq!(
            get_text(&props, "overview"),
            Some("Default English overview")
        );
        assert_eq!(get_text(&props, "poster_path"), Some("/en.jpg"));
    }

    #[test]
    fn parses_search_and_details_with_null_fields() {
        let search_payload = r#"[
            {
                "TmdbId": 389,
                "Title": "12 Angry Men",
                "Year": 1957,
                "Genres": null,
                "Certifications": null,
                "Translations": [
                    { "Language": "fr", "Title": "12 Hommes en colère", "Images": null }
                ],
                "Credits": { "Cast": null, "Crew": null }
            },
            {
                "TmdbId": 12345,
                "Title": null,
                "Year": 2000
            }
        ]"#
        .as_bytes();

        let provider = RadarrMovie::new(false);
        let page = provider.parse_search(search_payload).unwrap();
        assert_eq!(page.hits.len(), 2);
        assert_eq!(page.hits[0].id, 389);
        assert_eq!(page.hits[0].title, "12 Angry Men");
        assert_eq!(page.hits[0].year, Some(1957));
        assert_eq!(page.hits[1].id, 12345);
        assert_eq!(page.hits[1].title, "");

        let details_payload = br#"{
            "TmdbId": 389,
            "Title": "12 Angry Men",
            "Genres": null,
            "Certifications": [
                { "Country": "US", "Certification": null },
                { "Country": null, "Certification": "PG" }
            ],
            "Translations": null,
            "Images": null,
            "Credits": {
                "Cast": null,
                "Crew": null
            }
        }"#;
        let details = provider.parse_details(details_payload).unwrap();
        assert_eq!(details.tmdb_id, 389);
        assert!(details.genres.is_empty());
        assert!(details.certifications.is_empty());
        assert!(details.credits.is_empty());

        let nested_nulls_payload = br#"{
            "TmdbId": 389,
            "Title": "12 Angry Men",
            "Translations": [
                { "Language": null, "Images": null }
            ],
            "Credits": {
                "Cast": [
                    {
                        "Name": null,
                        "TmdbId": null,
                        "Images": null
                    }
                ],
                "Crew": [
                    {
                        "Name": "Sidney Lumet",
                        "Job": "Director",
                        "TmdbId": 39996,
                        "Images": [
                            { "CoverType": null, "Url": null }
                        ]
                    }
                ]
            }
        }"#;
        let details = provider.parse_details(nested_nulls_payload).unwrap();
        assert_eq!(details.tmdb_id, 389);
        assert_eq!(details.credits.len(), 1);
        assert_eq!(details.credits[0].name, "Sidney Lumet");
        assert_eq!(details.credits[0].profile_path, None);
    }

    #[test]
    fn fetches_radarr_collection_and_falls_back_on_error() {
        let item = MediaItem {
            id: 1,
            title: "The Matrix (1999)".into(),
            monitored: true,
            properties: PropertyBuilder::new()
                .text("tmdb_id", "603")
                .int("year", 1999)
                .build(),
        };
        let details_body = r#"{
            "TmdbId": 603,
            "Title": "The Matrix",
            "Collection": { "TmdbId": 2344, "Title": "The Matrix Collection" }
        }"#;
        let collection_body = r#"{
            "TmdbId": 2344,
            "Title": "The Matrix Collection",
            "Overview": "A sci-fi trilogy about simulated reality.",
            "Images": [
                { "CoverType": "Poster", "Url": "https://image.tmdb.org/t/p/original/col-poster.jpg" }
            ],
            "Movies": [
                {
                    "TmdbId": 603,
                    "Title": "The Matrix",
                    "Year": 1999,
                    "Images": [
                        { "CoverType": "Poster", "Url": "https://image.tmdb.org/t/p/original/m1.jpg" }
                    ]
                },
                {
                    "TmdbId": 604,
                    "Title": "The Matrix Reloaded",
                    "Year": 2003,
                    "Images": null
                }
            ]
        }"#;

        configure(vec![("metadata_provider".into(), "radarr".into())]);
        let (props, requests) = EnrichReplayHarness::run::<MoviePlugin, _>(&item, 4, |r| {
            let body = match r.url.as_str() {
                "https://api.radarr.video/v1/movie/603" => details_body,
                "https://api.radarr.video/v1/movie/collection/2344" => collection_body,
                other => panic!("unexpected request: {other}"),
            };
            HttpResponse {
                id: r.id,
                status: 200,
                body: body.into(),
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
            Some("A sci-fi trilogy about simulated reality.")
        );
        assert_eq!(
            get_text(&props, "collection_poster_path"),
            Some("/col-poster.jpg")
        );
        let parts = annatarr_plugin_sdk::get_strings(&props, "collection_parts").unwrap();
        assert_eq!(parts.len(), 2);
        let p0: serde_json::Value = serde_json::from_str(&parts[0]).unwrap();
        assert_eq!(p0["id"], 603);
        assert_eq!(p0["title"], "The Matrix");
        assert_eq!(p0["year"], 1999);
        assert_eq!(p0["poster_path"], "/m1.jpg");
        let p1: serde_json::Value = serde_json::from_str(&parts[1]).unwrap();
        assert_eq!(p1["id"], 604);
        assert_eq!(p1["poster_path"], serde_json::Value::Null);

        // Graceful fallback when collection endpoint fails
        configure(vec![("metadata_provider".into(), "radarr".into())]);
        let (fallback_props, _) = EnrichReplayHarness::run::<MoviePlugin, _>(&item, 4, |r| {
            if r.url == "https://api.radarr.video/v1/movie/603" {
                HttpResponse {
                    id: r.id,
                    status: 200,
                    body: details_body.into(),
                    error: None,
                }
            } else {
                HttpResponse {
                    id: r.id,
                    status: 500,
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
        assert_eq!(get_text(&fallback_props, "collection_overview"), None);
        assert!(annatarr_plugin_sdk::get_strings(&fallback_props, "collection_parts").is_none());
    }
}
