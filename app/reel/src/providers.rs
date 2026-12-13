//! Metadata providers: TMDB for films and TV, AniList and MyAnimeList for
//! anime, Trakt for sync. No key is ever stored in the repository.
//!
//! Implementations live behind these functions so the UI never talks to a
//! network API directly. All requests go through `crate::http`, which uses
//! curl and strips query strings from error messages. That keeps a TMDB key
//! out of logs even when a request fails.

use crate::http::{urlencode, Request};
use crate::settings::Settings;
use crate::state::{WatchEntry, WatchState};
use serde_json::{json, Value};
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct TitleMatch {
    pub provider: String,
    pub provider_id: String,
    pub title: String,
    pub year: u32,
    pub overview: String,
    /// movie, tv or anime
    pub kind: String,
    pub poster: String,
}

const TMDB_API: &str = "https://api.themoviedb.org/3";
const TMDB_IMAGE: &str = "https://image.tmdb.org/t/p/w342";
const ANILIST_API: &str = "https://graphql.anilist.co";
const JIKAN_API: &str = "https://api.jikan.moe/v4";
const TRAKT_API: &str = "https://api.trakt.tv";

// ---------------------------------------------------------------------------
// Public API
// ---------------------------------------------------------------------------

/// Best match for a local title. TMDB first for films and TV, AniList for
/// anime-style names. Returns `None` when no provider is configured or the
/// title is not found. At most about 10 seconds of network time.
pub fn enrich(settings: &Settings, query: &str) -> Option<TitleMatch> {
    let query = query.trim();
    if query.chars().count() < 2 {
        return None;
    }
    if !settings.tmdb_api_key.trim().is_empty() {
        if let Ok(matches) = tmdb_search(settings.tmdb_api_key.trim(), query, 5) {
            if let Some(best) = pick_best(&matches, query) {
                return Some(best);
            }
        }
    }
    anilist_search(query, 5)
        .ok()
        .and_then(|matches| pick_best(&matches, query))
}

/// Free text search across the configured providers.
#[allow(dead_code)] // used by the metadata browser in a later UI pass
pub fn search(settings: &Settings, query: &str) -> Vec<TitleMatch> {
    let query = query.trim();
    if query.chars().count() < 2 {
        return Vec::new();
    }
    let mut out = Vec::new();
    if !settings.tmdb_api_key.trim().is_empty() {
        if let Ok(mut matches) = tmdb_search(settings.tmdb_api_key.trim(), query, 8) {
            out.append(&mut matches);
        }
    }
    if let Ok(mut matches) = anilist_search(query, 8) {
        out.append(&mut matches);
    }
    // Deduplicate by (normalized title, year). TMDB entries come first, which
    // is what a film or TV search wants. AniList fills in anime.
    let mut seen = std::collections::HashSet::new();
    out.retain(|m| seen.insert((normalize_title(&m.title), m.year)));
    out.truncate(30);
    out
}

/// Resolve a MyAnimeList id for AniSkip. Uses the public Jikan API.
/// A wrong id would skip the wrong scene, so a weak title match returns None.
pub fn mal_id_for(_settings: &Settings, show: &str, _episode_title: &str) -> Option<u64> {
    let show = show.trim();
    if show.chars().count() < 2 {
        return None;
    }
    let url = format!("{JIKAN_API}/anime?q={}&limit=5&sfw=true", urlencode(show));
    let response = Request::get(url).timeout(6).send().ok()?;
    if response.status != 200 {
        return None;
    }
    let value = response.json().ok()?;
    parse_jikan_best(&value, show).map(|(id, _)| id)
}

/// Push a watch position to Trakt. Called at most once per playback stop.
/// `position` is seconds watched; Trakt wants a percentage.
pub fn trakt_scrobble(
    settings: &Settings,
    entry: &WatchEntry,
    position: f64,
) -> Result<(), String> {
    let client_id = settings.trakt_client_id.trim();
    let token = settings.trakt_access_token.trim();
    if client_id.is_empty() || token.is_empty() {
        return Ok(());
    }
    let body = build_scrobble_body(entry, position);
    let response = Request::post_json(format!("{TRAKT_API}/scrobble/stop"), &body)
        .header("trakt-api-version", "2")
        .header("trakt-api-key", client_id)
        .header("Authorization", &format!("Bearer {token}"))
        .timeout(10)
        .send()
        .map_err(|e| format!("Trakt request failed: {e}"))?;
    if !(200..300).contains(&response.status) {
        return Err(format!("Trakt returned HTTP {}", response.status));
    }
    Ok(())
}

/// Pull the Trakt history as watch entries, for the resume-anywhere merge.
#[allow(dead_code)] // used by resume sync when Trakt is connected
pub fn trakt_pull(settings: &Settings) -> Result<WatchState, String> {
    let client_id = settings.trakt_client_id.trim();
    let token = settings.trakt_access_token.trim();
    if client_id.is_empty() || token.is_empty() {
        return Err("Trakt is not connected".into());
    }
    let auth = |request: Request| {
        request
            .header("trakt-api-version", "2")
            .header("trakt-api-key", client_id)
            .header("Authorization", &format!("Bearer {token}"))
            .timeout(15)
    };
    let shows = auth(Request::get(format!(
        "{TRAKT_API}/sync/watched/shows?extended=full"
    )))
    .send()
    .map_err(|e| format!("Trakt request failed: {e}"))?;
    if !(200..300).contains(&shows.status) {
        return Err(format!("Trakt returned HTTP {}", shows.status));
    }
    let movies = auth(Request::get(format!(
        "{TRAKT_API}/sync/watched/movies?extended=full"
    )))
    .send()
    .map_err(|e| format!("Trakt request failed: {e}"))?;
    if !(200..300).contains(&movies.status) {
        return Err(format!("Trakt returned HTTP {}", movies.status));
    }
    let mut state = WatchState {
        version: 1,
        entries: Vec::new(),
    };
    if let Ok(value) = shows.json() {
        state.entries.extend(parse_trakt_shows(&value));
    }
    if let Ok(value) = movies.json() {
        state.entries.extend(parse_trakt_movies(&value));
    }
    Ok(state)
}

// ---------------------------------------------------------------------------
// TMDB
// ---------------------------------------------------------------------------

fn tmdb_search(key: &str, query: &str, timeout: u32) -> Result<Vec<TitleMatch>, String> {
    let url = format!(
        "{TMDB_API}/search/multi?api_key={key}&query={}&include_adult=false&language=en-US",
        urlencode(query)
    );
    let response = Request::get(url).timeout(timeout).send()?;
    if response.status != 200 {
        return Err(format!("TMDB returned HTTP {}", response.status));
    }
    Ok(parse_tmdb_results(&response.json()?))
}

/// Map a `/search/multi` response. People are dropped. Results are ordered by
/// popularity, the tie-breaker the UI contract asks for.
pub fn parse_tmdb_results(value: &Value) -> Vec<TitleMatch> {
    let Some(results) = value.get("results").and_then(|v| v.as_array()) else {
        return Vec::new();
    };
    let mut rows: Vec<(f64, TitleMatch)> = Vec::new();
    for item in results {
        let kind = item
            .get("media_type")
            .and_then(|v| v.as_str())
            .unwrap_or("");
        if kind != "movie" && kind != "tv" {
            continue;
        }
        let title = item
            .get(if kind == "tv" { "name" } else { "title" })
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim()
            .to_string();
        if title.is_empty() {
            continue;
        }
        let date = item
            .get(if kind == "tv" {
                "first_air_date"
            } else {
                "release_date"
            })
            .and_then(|v| v.as_str())
            .unwrap_or("");
        let year = date
            .get(..4)
            .and_then(|y| y.parse::<u32>().ok())
            .unwrap_or(0);
        let poster = item
            .get("poster_path")
            .and_then(|v| v.as_str())
            .map(|p| format!("{TMDB_IMAGE}{p}"))
            .unwrap_or_default();
        let m = TitleMatch {
            provider: "tmdb".into(),
            provider_id: item
                .get("id")
                .and_then(|v| v.as_u64())
                .unwrap_or(0)
                .to_string(),
            title,
            year,
            overview: item
                .get("overview")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string(),
            kind: kind.into(),
            poster,
        };
        let popularity = item
            .get("popularity")
            .and_then(|v| v.as_f64())
            .unwrap_or(0.0);
        rows.push((popularity, m));
    }
    rows.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
    rows.into_iter().map(|(_, m)| m).collect()
}

// ---------------------------------------------------------------------------
// AniList
// ---------------------------------------------------------------------------

fn anilist_search(query: &str, timeout: u32) -> Result<Vec<TitleMatch>, String> {
    let body = json!({
        "query": "query ($q: String) { Page(perPage: 10) { media(search: $q, type: ANIME, sort: SEARCH_MATCH, isAdult: false) { id title { romaji english } startDate { year } description(asHtml: false) coverImage { large } } } }",
        "variables": { "q": query }
    });
    let response = Request::post_json(ANILIST_API, &body)
        .header("Accept", "application/json")
        .timeout(timeout)
        .send()?;
    if response.status != 200 {
        return Err(format!("AniList returned HTTP {}", response.status));
    }
    Ok(parse_anilist_results(&response.json()?))
}

pub fn parse_anilist_results(value: &Value) -> Vec<TitleMatch> {
    let Some(media) = value.pointer("/data/Page/media").and_then(|v| v.as_array()) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for item in media {
        let english = item
            .pointer("/title/english")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim();
        let romaji = item
            .pointer("/title/romaji")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim();
        let title = if english.is_empty() { romaji } else { english };
        if title.is_empty() {
            continue;
        }
        let year = item
            .pointer("/startDate/year")
            .and_then(|v| v.as_u64())
            .unwrap_or(0) as u32;
        out.push(TitleMatch {
            provider: "anilist".into(),
            provider_id: item
                .get("id")
                .and_then(|v| v.as_u64())
                .unwrap_or(0)
                .to_string(),
            title: title.to_string(),
            year,
            overview: strip_html(
                item.get("description")
                    .and_then(|v| v.as_str())
                    .unwrap_or(""),
            ),
            kind: "anime".into(),
            poster: item
                .pointer("/coverImage/large")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string(),
        });
    }
    out
}

// ---------------------------------------------------------------------------
// MyAnimeList (Jikan v4)
// ---------------------------------------------------------------------------

/// Return the best Jikan result when its title match is strong enough.
pub fn parse_jikan_best(value: &Value, query: &str) -> Option<(u64, String)> {
    let data = value.get("data").and_then(|v| v.as_array())?;
    let wanted = normalize_title(query);
    let mut best: Option<(f64, u64, String)> = None;
    for item in data {
        let Some(id) = item.get("mal_id").and_then(|v| v.as_u64()) else {
            continue;
        };
        let mut titles: Vec<String> = Vec::new();
        for key in ["title", "title_english", "title_japanese"] {
            if let Some(t) = item.get(key).and_then(|v| v.as_str()) {
                if !t.trim().is_empty() {
                    titles.push(t.to_string());
                }
            }
        }
        if let Some(synonyms) = item.get("synonyms").and_then(|v| v.as_array()) {
            for s in synonyms.iter().filter_map(|s| s.as_str()) {
                titles.push(s.to_string());
            }
        }
        let score = titles
            .iter()
            .map(|t| title_score(&wanted, &normalize_title(t)))
            .fold(0.0_f64, f64::max);
        if score >= 0.55 {
            let title = item
                .get("title")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            if best.as_ref().map(|(s, _, _)| score > *s).unwrap_or(true) {
                best = Some((score, id, title));
            }
        }
    }
    best.map(|(_, id, title)| (id, title))
}

// ---------------------------------------------------------------------------
// Trakt
// ---------------------------------------------------------------------------

/// Build the `/scrobble/stop` payload. Kept pure so it can be tested without
/// a Trakt account.
pub fn build_scrobble_body(entry: &WatchEntry, position: f64) -> Value {
    let percent = if entry.duration_secs > 0.0 {
        (position / entry.duration_secs * 100.0).clamp(0.0, 100.0)
    } else {
        0.0
    };
    let ids = trakt_ids(&entry.provider, &entry.provider_id);
    let show_title = if entry.show.trim().is_empty() {
        entry.title.clone()
    } else {
        entry.show.clone()
    };
    if entry.episode > 0 || entry.season > 0 {
        json!({
            "show": { "title": show_title, "year": 0, "ids": ids },
            "episode": {
                "season": entry.season.max(1),
                "number": entry.episode.max(1),
                "title": entry.episode_title,
            },
            "progress": percent,
        })
    } else {
        json!({
            "movie": { "title": entry.title, "year": 0, "ids": ids },
            "progress": percent,
        })
    }
}

fn trakt_ids(provider: &str, provider_id: &str) -> Value {
    let Ok(number) = provider_id.trim().parse::<u64>() else {
        return json!({});
    };
    match provider {
        "tmdb" => json!({ "tmdb": number }),
        "mal" => json!({ "mal": number }),
        "trakt" => json!({ "trakt": number }),
        // AniList ids are not MyAnimeList ids, so they are not sent.
        _ => json!({}),
    }
}

fn epoch_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

pub fn parse_trakt_shows(value: &Value) -> Vec<WatchEntry> {
    let Some(items) = value.as_array() else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for item in items {
        let Some(show) = item.get("show") else {
            continue;
        };
        let title = show
            .get("title")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim()
            .to_string();
        if title.is_empty() {
            continue;
        }
        let trakt_id = show
            .pointer("/ids/trakt")
            .and_then(|v| v.as_u64())
            .unwrap_or(0);
        let tmdb_id = show
            .pointer("/ids/tmdb")
            .and_then(|v| v.as_u64())
            .unwrap_or(0);
        let provider = if trakt_id > 0 { "trakt" } else { "tmdb" };
        let provider_id = if trakt_id > 0 { trakt_id } else { tmdb_id };
        // The newest watched episode becomes the resume point for the show.
        let mut newest: Option<(String, u32, u32)> = None;
        if let Some(seasons) = item.get("seasons").and_then(|v| v.as_array()) {
            for season in seasons {
                let season_number =
                    season.get("number").and_then(|v| v.as_u64()).unwrap_or(0) as u32;
                if let Some(episodes) = season.get("episodes").and_then(|v| v.as_array()) {
                    for episode in episodes {
                        let episode_number =
                            episode.get("number").and_then(|v| v.as_u64()).unwrap_or(0) as u32;
                        let when = episode
                            .get("last_watched_at")
                            .and_then(|v| v.as_str())
                            .unwrap_or("")
                            .to_string();
                        if newest.as_ref().map(|(w, _, _)| when > *w).unwrap_or(true) {
                            newest = Some((when, season_number, episode_number));
                        }
                    }
                }
            }
        }
        let (season, episode) = newest.map(|(_, s, e)| (s, e)).unwrap_or((0, 0));
        out.push(WatchEntry {
            media_id: format!("trakt:show:{provider_id}"),
            title: title.clone(),
            show: title,
            season,
            episode,
            episode_title: String::new(),
            position_secs: 0.0,
            duration_secs: 0.0,
            played: true,
            updated: epoch_now(),
            provider: provider.into(),
            provider_id: provider_id.to_string(),
        });
    }
    out
}

pub fn parse_trakt_movies(value: &Value) -> Vec<WatchEntry> {
    let Some(items) = value.as_array() else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for item in items {
        let Some(movie) = item.get("movie") else {
            continue;
        };
        let title = movie
            .get("title")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim()
            .to_string();
        if title.is_empty() {
            continue;
        }
        let trakt_id = movie
            .pointer("/ids/trakt")
            .and_then(|v| v.as_u64())
            .unwrap_or(0);
        let tmdb_id = movie
            .pointer("/ids/tmdb")
            .and_then(|v| v.as_u64())
            .unwrap_or(0);
        let provider = if trakt_id > 0 { "trakt" } else { "tmdb" };
        let provider_id = if trakt_id > 0 { trakt_id } else { tmdb_id };
        out.push(WatchEntry {
            media_id: format!("trakt:movie:{provider_id}"),
            title: title.clone(),
            show: title,
            season: 0,
            episode: 0,
            episode_title: String::new(),
            position_secs: 0.0,
            duration_secs: 0.0,
            played: true,
            updated: epoch_now(),
            provider: provider.into(),
            provider_id: provider_id.to_string(),
        });
    }
    out
}

// ---------------------------------------------------------------------------
// Small pure helpers
// ---------------------------------------------------------------------------

/// Lowercase, punctuation to spaces, collapse spaces, drop a leading "the".
fn normalize_title(value: &str) -> String {
    let mut out = String::new();
    for ch in value.chars() {
        if ch.is_alphanumeric() {
            for lower in ch.to_lowercase() {
                out.push(lower);
            }
        } else if !out.ends_with(' ') {
            out.push(' ');
        }
    }
    let mut out = out.split_whitespace().collect::<Vec<_>>().join(" ");
    if let Some(rest) = out.strip_prefix("the ") {
        out = rest.to_string();
    }
    out
}

fn title_score(wanted: &str, candidate: &str) -> f64 {
    if wanted.is_empty() || candidate.is_empty() {
        return 0.0;
    }
    if wanted == candidate {
        return 1.0;
    }
    if candidate.starts_with(wanted) || wanted.starts_with(candidate) {
        return 0.85;
    }
    if candidate.contains(wanted) || wanted.contains(candidate) {
        return 0.7;
    }
    let a: std::collections::HashSet<&str> = wanted.split_whitespace().collect();
    let b: std::collections::HashSet<&str> = candidate.split_whitespace().collect();
    if a.is_empty() || b.is_empty() {
        return 0.0;
    }
    let common = a.intersection(&b).count() as f64;
    let union = a.union(&b).count() as f64;
    0.4 * (common / union)
}

/// Exact normalized title first, then the first entry (providers return their
/// own best order, TMDB by popularity). Never picks a wildly different title.
fn pick_best(matches: &[TitleMatch], query: &str) -> Option<TitleMatch> {
    if matches.is_empty() {
        return None;
    }
    let wanted = normalize_title(query);
    if let Some(exact) = matches.iter().find(|m| normalize_title(&m.title) == wanted) {
        return Some(exact.clone());
    }
    let first = &matches[0];
    if title_score(&wanted, &normalize_title(&first.title)) >= 0.4 {
        Some(first.clone())
    } else {
        None
    }
}

fn strip_html(value: &str) -> String {
    let mut out = String::new();
    let mut in_tag = false;
    for ch in value.chars() {
        match ch {
            '<' => in_tag = true,
            '>' => {
                in_tag = false;
                if !out.ends_with(' ') {
                    out.push(' ');
                }
            }
            _ if !in_tag => out.push(ch),
            _ => {}
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tmdb_maps_tv_movie_and_drops_people() {
        let value: Value = serde_json::from_str(
            r#"{"results":[
                {"media_type":"person","id":1,"name":"Someone"},
                {"media_type":"movie","id":603,"title":"The Matrix","release_date":"1999-03-31","overview":"Neo.","poster_path":"/abc.jpg","popularity":10.0},
                {"media_type":"tv","id":1399,"name":"Game of Thrones","first_air_date":"2011-04-17","overview":"","poster_path":null,"popularity":50.0}
            ]}"#,
        )
        .unwrap();
        let rows = parse_tmdb_results(&value);
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].title, "Game of Thrones");
        assert_eq!(rows[0].kind, "tv");
        assert_eq!(rows[0].year, 2011);
        assert_eq!(rows[1].provider_id, "603");
        assert_eq!(rows[1].year, 1999);
        assert_eq!(rows[1].poster, "https://image.tmdb.org/t/p/w342/abc.jpg");
    }

    #[test]
    fn anilist_prefers_english_title() {
        let value: Value = serde_json::from_str(
            r#"{"data":{"Page":{"media":[
                {"id":21,"title":{"romaji":"Sousou no Frieren","english":"Frieren: Beyond Journey's End"},"startDate":{"year":2023},"description":"<br>A mage.","coverImage":{"large":"https://img/x.jpg"}},
                {"id":22,"title":{"romaji":"Only Romaji","english":null},"startDate":{"year":null},"description":null,"coverImage":null}
            ]}}}"#,
        )
        .unwrap();
        let rows = parse_anilist_results(&value);
        assert_eq!(rows[0].title, "Frieren: Beyond Journey's End");
        assert_eq!(rows[0].kind, "anime");
        assert_eq!(rows[0].year, 2023);
        assert_eq!(rows[0].overview, "A mage.");
        assert_eq!(rows[1].title, "Only Romaji");
    }

    #[test]
    fn jikan_finds_exact_title_only() {
        let value: Value = serde_json::from_str(
            r#"{"data":[
                {"mal_id":1,"title":"Cowboy Bebop","title_english":"Cowboy Bebop","synonyms":["Bebop"]},
                {"mal_id":2,"title":"Cowboy Bebop: The Movie","title_english":null}
            ]}"#,
        )
        .unwrap();
        let best = parse_jikan_best(&value, "Cowboy Bebop").unwrap();
        assert_eq!(best.0, 1);
        assert!(parse_jikan_best(&value, "Something Else Entirely").is_none());
    }

    fn sample_entry() -> WatchEntry {
        WatchEntry {
            media_id: "x".into(),
            title: "Frieren".into(),
            show: "Frieren".into(),
            season: 1,
            episode: 3,
            episode_title: "The Mage".into(),
            position_secs: 750.0,
            duration_secs: 1500.0,
            played: false,
            updated: 0,
            provider: "tmdb".into(),
            provider_id: "209867".into(),
        }
    }

    #[test]
    fn trakt_scrobble_body_for_episode() {
        let body = build_scrobble_body(&sample_entry(), 750.0);
        assert_eq!(body.pointer("/episode/season").unwrap().as_u64(), Some(1));
        assert_eq!(body.pointer("/episode/number").unwrap().as_u64(), Some(3));
        assert_eq!(
            body.pointer("/show/ids/tmdb").unwrap().as_u64(),
            Some(209867)
        );
        assert_eq!(body.pointer("/progress").unwrap().as_f64(), Some(50.0));
        assert!(body.get("movie").is_none());
    }

    #[test]
    fn trakt_scrobble_body_for_movie_and_clamps() {
        let mut entry = sample_entry();
        entry.season = 0;
        entry.episode = 0;
        entry.title = "The Matrix".into();
        let body = build_scrobble_body(&entry, 99999.0);
        assert!(body.get("movie").is_some());
        assert!(body.get("episode").is_none());
        assert_eq!(body.pointer("/progress").unwrap().as_f64(), Some(100.0));
    }

    #[test]
    fn trakt_ids_never_mistake_anilist_for_mal() {
        assert_eq!(trakt_ids("anilist", "21"), json!({}));
        assert_eq!(trakt_ids("mal", "21"), json!({"mal": 21}));
        assert_eq!(trakt_ids("tmdb", "603"), json!({"tmdb": 603}));
        assert_eq!(trakt_ids("tmdb", "not-a-number"), json!({}));
    }

    #[test]
    fn trakt_watched_shows_and_movies_convert() {
        let shows: Value = serde_json::from_str(
            r#"[{"plays":3,"show":{"title":"Frieren","ids":{"trakt":11,"tmdb":209867}},
                "seasons":[{"number":1,"episodes":[{"number":2,"plays":1,"last_watched_at":"2024-01-01T00:00:00Z"},{"number":4,"plays":1,"last_watched_at":"2024-02-01T00:00:00Z"}]}]}]"#,
        )
        .unwrap();
        let entries = parse_trakt_shows(&shows);
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].media_id, "trakt:show:11");
        assert_eq!((entries[0].season, entries[0].episode), (1, 4));
        assert!(entries[0].played);

        let movies: Value = serde_json::from_str(
            r#"[{"plays":1,"movie":{"title":"The Matrix","ids":{"trakt":481,"tmdb":603}}}]"#,
        )
        .unwrap();
        let entries = parse_trakt_movies(&movies);
        assert_eq!(entries[0].media_id, "trakt:movie:481");
        assert_eq!(entries[0].provider, "trakt");
    }

    #[test]
    fn best_match_prefers_exact_title() {
        let rows = vec![
            TitleMatch {
                title: "Frieren: Beyond Journey's End".into(),
                year: 2023,
                ..Default::default()
            },
            TitleMatch {
                title: "Frieren".into(),
                year: 2023,
                ..Default::default()
            },
        ];
        assert_eq!(pick_best(&rows, "Frieren").unwrap().title, "Frieren");
    }

    #[test]
    fn normalizes_punctuation() {
        assert_eq!(normalize_title("The.Show!"), "show");
        assert_eq!(normalize_title("Marvel's"), "marvel s");
    }

    #[test]
    fn dedupes_searches_case_insensitively() {
        let a = TitleMatch {
            title: "The Matrix".into(),
            year: 1999,
            ..Default::default()
        };
        let b = TitleMatch {
            title: "the matrix".into(),
            year: 1999,
            ..Default::default()
        };
        assert_eq!(
            (normalize_title(&a.title), a.year),
            (normalize_title(&b.title), b.year)
        );
    }
}
