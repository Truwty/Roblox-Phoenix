#![forbid(unsafe_code)]

//! Read-only integration with Roblox's public Discover, search and thumbnail APIs.
//! No cookies, CSRF tokens, Open Cloud keys, or Roblox page scraping are used.

use serde_json::Value;
use std::{io::Read, sync::mpsc, thread, time::Duration};
use ureq::Agent;
use url::Url;
use uuid::Uuid;

const API_HOST: &str = "https://apis.roblox.com";
const THUMBNAILS_HOST: &str = "https://thumbnails.roblox.com";
const USER_AGENT: &str = "RobloxPhoinex/1.2 (+https://github.com/Truwty/Roblox-Phoenix)";
const REQUEST_TIMEOUT: Duration = Duration::from_secs(10);
const JSON_LIMIT: u64 = 4 * 1024 * 1024;
const IMAGE_LIMIT: u64 = 2 * 1024 * 1024;
const ICON_BATCH_SIZE: usize = 50;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CatalogGame {
    pub universe_id: u64,
    pub root_place_id: u64,
    pub name: String,
    pub description: String,
    pub player_count: u64,
    pub total_up_votes: u64,
    pub total_down_votes: u64,
    pub creator_name: String,
    pub is_sponsored: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CatalogSort {
    pub sort_id: String,
    pub display_name: String,
    pub games: Vec<CatalogGame>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CatalogDiscovery {
    pub sorts: Vec<CatalogSort>,
    pub session_id: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CatalogSortPage {
    pub games: Vec<CatalogGame>,
    pub next_page_token: Option<String>,
    pub session_id: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CatalogSearchPage {
    pub games: Vec<CatalogGame>,
    pub next_page_token: Option<String>,
    pub session_id: String,
}

#[derive(Debug)]
pub struct CatalogImage {
    pub target_id: u64,
    pub bytes: Vec<u8>,
}

fn agent() -> Agent {
    let config = Agent::config_builder()
        .https_only(true)
        .max_redirects(0)
        .user_agent(USER_AGENT)
        .timeout_global(Some(REQUEST_TIMEOUT))
        .timeout_connect(Some(REQUEST_TIMEOUT))
        .build();
    Agent::new_with_config(config)
}

fn get_json(agent: &Agent, url: &Url, label: &str) -> Result<Value, String> {
    let response = agent
        .get(url.as_str())
        .header("Accept", "application/json, text/plain, */*")
        .header("Accept-Language", "en-GB,en;q=0.9")
        .header("Origin", "https://www.roblox.com")
        .header("Referer", "https://www.roblox.com/")
        .call()
        .map_err(|error| format!("{label}: {error}"))?;
    let (_, body) = response.into_parts();
    let mut reader = body.into_with_config().limit(JSON_LIMIT).reader();
    let mut contents = String::new();
    reader
        .read_to_string(&mut contents)
        .map_err(|error| format!("{label}: response body could not be read: {error}"))?;

    serde_json::from_str(&contents)
        .map_err(|error| format!("{label}: Roblox returned invalid JSON: {error}"))
}

fn get_image(agent: &Agent, url: &str) -> Option<Vec<u8>> {
    let parsed = Url::parse(url).ok()?;
    let host = parsed.host_str()?;
    if parsed.scheme() != "https" || !(host == "rbxcdn.com" || host.ends_with(".rbxcdn.com")) {
        return None;
    }

    let response = agent
        .get(parsed.as_str())
        .header("Accept", "image/png,image/webp,image/*")
        .call()
        .ok()?;
    let (_, body) = response.into_parts();
    let mut reader = body.into_with_config().limit(IMAGE_LIMIT).reader();
    let mut bytes = Vec::new();
    reader.read_to_end(&mut bytes).ok()?;
    (!bytes.is_empty()).then_some(bytes)
}

fn text(value: &Value, key: &str) -> String {
    value
        .get(key)
        .and_then(Value::as_str)
        .unwrap_or_default()
        .trim()
        .to_owned()
}

fn number(value: &Value, keys: &[&str]) -> u64 {
    keys.iter()
        .find_map(|key| value.get(*key).and_then(Value::as_u64))
        .unwrap_or_default()
}

fn parse_game(value: &Value) -> Option<CatalogGame> {
    let universe_id = number(value, &["universeId", "universe_id", "universeID"]).max(
        value
            .get("universe")
            .and_then(|universe| universe.get("id"))
            .and_then(Value::as_u64)
            .unwrap_or_default(),
    );
    let root_place_id = number(value, &["rootPlaceId", "placeId", "rootPlaceID"]);
    let name = text(value, "name");
    if universe_id == 0 || root_place_id == 0 || name.is_empty() {
        return None;
    }

    Some(CatalogGame {
        universe_id,
        root_place_id,
        name,
        description: text(value, "description"),
        player_count: number(value, &["playerCount", "playing"]),
        total_up_votes: number(value, &["totalUpVotes", "upVotes"]),
        total_down_votes: number(value, &["totalDownVotes", "downVotes"]),
        creator_name: if text(value, "creatorName").is_empty() {
            value
                .get("creator")
                .and_then(|creator| creator.get("name"))
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned()
        } else {
            text(value, "creatorName")
        },
        is_sponsored: value
            .get("isSponsored")
            .and_then(Value::as_bool)
            .unwrap_or(false),
    })
}

fn parse_discovery(value: &Value) -> Vec<CatalogSort> {
    let Some(sorts) = value.get("sorts").and_then(Value::as_array) else {
        return Vec::new();
    };

    sorts
        .iter()
        .filter(|sort| text(sort, "contentType") == "Games")
        .filter_map(|sort| {
            let sort_id = text(sort, "sortId");
            let display_name = text(sort, "sortDisplayName");
            let games = sort
                .get("games")
                .and_then(Value::as_array)
                .map(|values| values.iter().filter_map(parse_game).collect::<Vec<_>>())
                .unwrap_or_default();

            if sort_id.is_empty() || display_name.is_empty() {
                return None;
            }

            Some(CatalogSort {
                sort_id,
                display_name,
                games,
            })
        })
        .collect()
}

fn parse_sort_content(value: &Value, session_id: String) -> CatalogSortPage {
    fn find_game_list<'a>(value: &'a Value, depth: usize) -> Option<&'a Vec<Value>> {
        if depth > 3 {
            return None;
        }
        for key in ["games", "content", "items", "gameData", "data"] {
            let Some(candidate) = value.get(key) else {
                continue;
            };
            if let Some(entries) = candidate.as_array() {
                return Some(entries);
            }
            if candidate.is_object() {
                if let Some(entries) = find_game_list(candidate, depth + 1) {
                    return Some(entries);
                }
            }
        }
        None
    }

    let games = find_game_list(value, 0)
        .map(|entries| {
            let mut games = Vec::new();
            for entry in entries {
                if let Some(game) = parse_game(entry) {
                    if !games
                        .iter()
                        .any(|existing: &CatalogGame| existing.universe_id == game.universe_id)
                    {
                        games.push(game);
                    }
                }
            }
            games
        })
        .unwrap_or_default();

    let next_page_token = [
        "nextSortContentPageToken",
        "nextPageToken",
        "sortContentPageToken",
        "nextPageCursor",
        "nextCursor",
    ]
    .iter()
    .find_map(|key| value.get(*key).and_then(Value::as_str))
    .filter(|token| !token.is_empty())
    .map(ToOwned::to_owned);

    CatalogSortPage {
        games,
        next_page_token,
        session_id,
    }
}

fn parse_search(value: &Value, session_id: String) -> CatalogSearchPage {
    let mut games = Vec::new();
    if let Some(groups) = value.get("searchResults").and_then(Value::as_array) {
        for group in groups {
            let content_type = text(group, "contentGroupType");
            if !content_type.eq_ignore_ascii_case("game")
                && !content_type.eq_ignore_ascii_case("games")
            {
                continue;
            }
            if let Some(contents) = group.get("contents").and_then(Value::as_array) {
                for content in contents {
                    if let Some(game) = parse_game(content) {
                        if !games
                            .iter()
                            .any(|existing: &CatalogGame| existing.universe_id == game.universe_id)
                        {
                            games.push(game);
                        }
                    }
                }
            }
        }
    }

    let next_page_token = value
        .get("nextPageToken")
        .and_then(Value::as_str)
        .filter(|token| !token.is_empty())
        .map(ToOwned::to_owned);

    CatalogSearchPage {
        games,
        next_page_token,
        session_id,
    }
}

pub fn discover_sorts() -> Result<CatalogDiscovery, String> {
    let agent = agent();
    let session_id = Uuid::now_v7().to_string();
    let mut next_token: Option<String> = None;
    let mut sorts = Vec::new();

    // Roblox may page the category list. Five requests is a defensive upper bound.
    for _ in 0..5 {
        let mut url = Url::parse(&format!("{API_HOST}/explore-api/v1/get-sorts"))
            .map_err(|error| format!("Could not build Roblox Discover URL: {error}"))?;
        {
            let mut query = url.query_pairs_mut();
            query
                .append_pair("sessionId", &session_id)
                .append_pair("device", "computer")
                .append_pair("country", "gb");
            if let Some(token) = next_token.as_deref() {
                query.append_pair("sortsPageToken", token);
            }
        }

        let response = get_json(&agent, &url, "Roblox Discover")?;
        sorts.extend(parse_discovery(&response));
        next_token = ["nextSortsPageToken", "nextPageToken", "sortsPageToken"]
            .iter()
            .find_map(|key| response.get(*key).and_then(Value::as_str))
            .filter(|token| !token.is_empty())
            .map(ToOwned::to_owned);

        if next_token.is_none() {
            break;
        }
    }

    sorts.dedup_by(|left, right| left.sort_id == right.sort_id);
    if sorts.is_empty() {
        return Err("Roblox Discover returned no public game categories.".to_owned());
    }
    Ok(CatalogDiscovery { sorts, session_id })
}

pub fn get_sort_content(
    sort_id: &str,
    page_token: Option<&str>,
    session_id: Option<&str>,
) -> Result<CatalogSortPage, String> {
    let sort_id = sort_id.trim();
    if sort_id.is_empty() {
        return Err("Roblox Discover category was missing its sort ID.".to_owned());
    }

    let agent = agent();
    let session_id = session_id
        .map(ToOwned::to_owned)
        .unwrap_or_else(|| Uuid::now_v7().to_string());
    let mut url = Url::parse(&format!("{API_HOST}/explore-api/v1/get-sort-content"))
        .map_err(|error| format!("Could not build Roblox category URL: {error}"))?;
    {
        let mut query = url.query_pairs_mut();
        query
            .append_pair("sessionId", &session_id)
            .append_pair("sortId", sort_id)
            .append_pair("device", "computer")
            .append_pair("country", "gb");
        if let Some(token) = page_token.filter(|token| !token.is_empty()) {
            query.append_pair("sortContentPageToken", token);
        }
    }

    let response = get_json(&agent, &url, "Roblox Discover category")?;
    let page = parse_sort_content(&response, session_id);
    if page.games.is_empty() {
        return Err("Roblox did not return any experiences for this category.".to_owned());
    }
    Ok(page)
}

pub fn search_games(
    query: &str,
    page_token: Option<&str>,
    session_id: Option<&str>,
) -> Result<CatalogSearchPage, String> {
    let query = query.trim();
    if query.is_empty() {
        return Err("Enter a game name to search the Roblox catalogue.".to_owned());
    }

    let agent = agent();
    let session_id = session_id
        .map(ToOwned::to_owned)
        .unwrap_or_else(|| Uuid::now_v7().to_string());
    let mut url = Url::parse(&format!("{API_HOST}/search-api/omni-search"))
        .map_err(|error| format!("Could not build Roblox search URL: {error}"))?;
    {
        let mut pairs = url.query_pairs_mut();
        pairs
            .append_pair("searchQuery", query)
            .append_pair("pageType", "all")
            .append_pair("sessionId", &session_id);
        if let Some(token) = page_token.filter(|token| !token.is_empty()) {
            pairs.append_pair("pageToken", token);
        }
    }

    let response = get_json(&agent, &url, "Roblox game search")?;
    let page = parse_search(&response, session_id);
    if page.games.is_empty() {
        return Err(
            "Roblox did not return any matching experiences. Try another search.".to_owned(),
        );
    }
    Ok(page)
}

fn fetch_icon_urls(
    agent: &Agent,
    ids: &[u64],
    endpoint_path: &str,
    query_key: &str,
) -> Vec<(u64, String)> {
    let mut icons = Vec::new();

    for chunk in ids.chunks(ICON_BATCH_SIZE) {
        if chunk.is_empty() {
            continue;
        }

        let Ok(mut url) = Url::parse(&format!("{THUMBNAILS_HOST}{endpoint_path}")) else {
            continue;
        };
        url.query_pairs_mut()
            .append_pair(
                query_key,
                &chunk
                    .iter()
                    .map(u64::to_string)
                    .collect::<Vec<_>>()
                    .join(","),
            )
            .append_pair("size", "256x256")
            .append_pair("format", "Png")
            .append_pair("isCircular", "false")
            .append_pair("returnPolicy", "PlaceHolder");

        let Ok(response) = get_json(agent, &url, "Roblox game thumbnails") else {
            continue;
        };
        let Some(entries) = response.get("data").and_then(Value::as_array) else {
            continue;
        };

        for entry in entries {
            let id = entry
                .get("targetId")
                .and_then(Value::as_u64)
                .unwrap_or_default();
            let image_url = text(entry, "imageUrl");
            if id > 0 && !image_url.is_empty() {
                icons.push((id, image_url));
            }
        }
    }

    icons
}

/// Parse Roblox's multi-get experience thumbnail response. The outer
/// `universeId` is the application key; the nested `targetId` identifies a
/// thumbnail asset and must not be used as the game ID.
fn parse_game_thumbnail_urls(response: &Value) -> Vec<(u64, String)> {
    let Some(entries) = response.get("data").and_then(Value::as_array) else {
        return Vec::new();
    };

    entries
        .iter()
        .filter_map(|entry| {
            let universe_id = entry.get("universeId").and_then(Value::as_u64)?;
            let thumbnails = entry.get("thumbnails").and_then(Value::as_array)?;
            let image_url = thumbnails
                .iter()
                .map(|thumbnail| text(thumbnail, "imageUrl"))
                .find(|url| !url.is_empty())?;
            Some((universe_id, image_url))
        })
        .collect()
}

fn fetch_game_thumbnail_urls(agent: &Agent, ids: &[u64]) -> Vec<(u64, String)> {
    let mut thumbnails = Vec::new();

    for chunk in ids.chunks(ICON_BATCH_SIZE) {
        if chunk.is_empty() {
            continue;
        }

        let Ok(mut url) =
            Url::parse(&format!("{THUMBNAILS_HOST}/v1/games/multiget/thumbnails"))
        else {
            continue;
        };
        url.query_pairs_mut()
            .append_pair(
                "universeIds",
                &chunk
                    .iter()
                    .map(u64::to_string)
                    .collect::<Vec<_>>()
                    .join(","),
            )
            .append_pair("countPerUniverse", "1")
            .append_pair("defaults", "true")
            .append_pair("size", "768x432")
            .append_pair("format", "Png")
            .append_pair("isCircular", "false");

        let Ok(response) = get_json(agent, &url, "Roblox experience thumbnails") else {
            continue;
        };
        thumbnails.extend(parse_game_thumbnail_urls(&response));
    }

    thumbnails
}

fn download_images(agent: &Agent, icons: Vec<(u64, String)>) -> Vec<CatalogImage> {
    let mut images = Vec::with_capacity(icons.len());

    // Keep concurrent CDN traffic bounded; each wave has at most eight requests.
    for wave in icons.chunks(8) {
        let (sender, receiver) = mpsc::channel();
        thread::scope(|scope| {
            for (target_id, image_url) in wave {
                let sender = sender.clone();
                let image_url = image_url.clone();
                let target_id = *target_id;
                scope.spawn(move || {
                    if let Some(bytes) = get_image(agent, &image_url) {
                        let _ = sender.send(CatalogImage { target_id, bytes });
                    }
                });
            }
        });
        drop(sender);
        images.extend(receiver.into_iter());
    }
    images
}

/// Downloads public Roblox avatar headshots for linked/local account profiles.
pub fn download_user_headshots(user_ids: &[u64], limit: usize) -> Vec<CatalogImage> {
    let ids = user_ids
        .iter()
        .copied()
        .filter(|id| *id > 0)
        .take(limit)
        .collect::<Vec<_>>();
    if ids.is_empty() {
        return Vec::new();
    }
    let agent = agent();
    let urls = fetch_icon_urls(&agent, &ids, "/v1/users/avatar-headshot", "userIds");
    download_images(&agent, urls)
}

/// Downloads official 16:9 experience thumbnails. If Roblox has no published
/// thumbnail for a universe, its official square game icon is used as a fallback.
pub fn download_game_thumbnails(games: &[CatalogGame], limit: usize) -> Vec<CatalogImage> {
    let agent = agent();
    let ids = games
        .iter()
        .take(limit)
        .map(|game| game.universe_id)
        .filter(|id| *id > 0)
        .collect::<Vec<_>>();
    if ids.is_empty() {
        return Vec::new();
    }

    let thumbnails = fetch_game_thumbnail_urls(&agent, &ids);
    let found_ids = thumbnails
        .iter()
        .map(|(universe_id, _)| *universe_id)
        .collect::<std::collections::HashSet<_>>();
    let mut images = download_images(&agent, thumbnails);

    let missing_ids = ids
        .iter()
        .copied()
        .filter(|universe_id| !found_ids.contains(universe_id))
        .collect::<Vec<_>>();
    if !missing_ids.is_empty() {
        let fallback_icons =
            fetch_icon_urls(&agent, &missing_ids, "/v1/games/icons", "universeIds");
        images.extend(download_images(&agent, fallback_icons));
    }

    images
}

pub fn download_place_icons(place_ids: &[u64], limit: usize) -> Vec<CatalogImage> {
    let agent = agent();
    let ids = place_ids
        .iter()
        .copied()
        .filter(|id| *id > 0)
        .take(limit)
        .collect::<Vec<_>>();
    let icons = fetch_icon_urls(&agent, &ids, "/v1/places/gameicons", "placeIds");

    download_images(&agent, icons)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn game_thumbnail_parser_keys_artwork_by_universe_not_thumbnail_asset_id() {
        let payload = serde_json::json!({
            "data": [
                {
                    "universeId": 123,
                    "thumbnails": [
                        {
                            "targetId": 987654,
                            "imageUrl": "https://t1.rbxcdn.com/example-thumbnail"
                        }
                    ]
                },
                {
                    "universeId": 456,
                    "thumbnails": []
                },
                {
                    "thumbnails": [
                        {
                            "targetId": 222,
                            "imageUrl": "https://t1.rbxcdn.com/orphan-thumbnail"
                        }
                    ]
                }
            ]
        });

        assert_eq!(
            parse_game_thumbnail_urls(&payload),
            vec![(
                123,
                "https://t1.rbxcdn.com/example-thumbnail".to_owned()
            )]
        );
    }

    #[test]
    fn discovery_keeps_real_game_sorts_and_discards_non_game_rows() {
        let payload = serde_json::json!({
            "sorts": [
                {"contentType":"Filters","sortId":"filters","sortDisplayName":"Filters","games":[]},
                {
                    "contentType":"Games",
                    "sortId":"top-trending",
                    "sortDisplayName":"Top Trending",
                    "games":[{
                        "universeId":123,
                        "rootPlaceId":456,
                        "name":"Example Experience",
                        "playerCount":789,
                        "totalUpVotes":90,
                        "totalDownVotes":10,
                        "isSponsored":false
                    }]
                }
            ]
        });

        let sorts = parse_discovery(&payload);
        assert_eq!(sorts.len(), 1);
        assert_eq!(sorts[0].display_name, "Top Trending");
        assert_eq!(sorts[0].games[0].universe_id, 123);
        assert_eq!(sorts[0].games[0].root_place_id, 456);
        assert_eq!(sorts[0].games[0].player_count, 789);
    }

    #[test]
    fn discovery_keeps_categories_without_inline_game_previews() {
        let payload = serde_json::json!({
            "sorts": [{
                "contentType": "Games",
                "sortId": "top-playing-now",
                "sortDisplayName": "Top Playing Now",
                "games": []
            }]
        });

        let sorts = parse_discovery(&payload);
        assert_eq!(sorts.len(), 1);
        assert_eq!(sorts[0].sort_id, "top-playing-now");
        assert!(sorts[0].games.is_empty());
    }

    #[test]
    fn sort_content_accepts_nested_game_lists_and_page_tokens() {
        let payload = serde_json::json!({
            "content": {
                "data": {
                    "games": [{
                        "universeId": 999,
                        "rootPlaceId": 888,
                        "name": "Nested chart game",
                        "playing": 77
                    }]
                }
            },
            "nextSortContentPageToken": "chart-next"
        });

        let page = parse_sort_content(&payload, "test-session".to_owned());
        assert_eq!(page.games.len(), 1);
        assert_eq!(page.games[0].universe_id, 999);
        assert_eq!(page.games[0].player_count, 77);
        assert_eq!(page.next_page_token.as_deref(), Some("chart-next"));
    }

    #[test]
    fn search_flattens_only_game_groups_and_preserves_pagination() {
        let payload = serde_json::json!({
            "nextPageToken":"next-token",
            "searchResults":[
                {"contentGroupType":"AvatarItem","contents":[{"name":"Not a game"}]},
                {
                    "contentGroupType":"Game",
                    "contents":[{
                        "universeId":321,
                        "rootPlaceId":654,
                        "name":"Search Result",
                        "description":"A public game",
                        "playerCount":42,
                        "creatorName":"Creator"
                    }]
                }
            ]
        });

        let page = parse_search(&payload, "test-session".to_owned());
        assert_eq!(page.games.len(), 1);
        assert_eq!(page.games[0].name, "Search Result");
        assert_eq!(page.games[0].root_place_id, 654);
        assert_eq!(page.next_page_token.as_deref(), Some("next-token"));
    }

    #[test]
    fn invalid_or_incomplete_search_results_are_ignored() {
        let payload = serde_json::json!({
            "searchResults":[{
                "contentGroupType":"Game",
                "contents":[
                    {"universeId":1,"rootPlaceId":2,"name":"Valid"},
                    {"universeId":2,"name":"Missing root place"},
                    {"universeId":3,"rootPlaceId":4,"name":"   "}
                ]
            }]
        });

        let page = parse_search(&payload, "test-session".to_owned());
        assert_eq!(page.games.len(), 1);
        assert_eq!(page.games[0].name, "Valid");
        assert_eq!(page.session_id, "test-session");
    }
}
