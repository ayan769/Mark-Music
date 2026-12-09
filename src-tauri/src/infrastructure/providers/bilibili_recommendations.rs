use super::{
    BilibiliProvider, ProviderError, RequestPriority, envelope_data, normalize_url, requests,
    valid_bvid,
};
use reqwest::Url;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

const MUSIC_PAGE: &str = "https://www.bilibili.com/c/music/";
const MUSIC_REGION: &str = "1003";
const MUSIC_FEED_PATH: &str = "/x/web-interface/region/feed/rcmd";
const PAGE_LIMIT: u8 = 8;
const TAG_LOOKUP_LIMIT: usize = 8;
const PLAYLIST_LIMIT: usize = 10;
const MIN_DURATION: u64 = 30 * 60;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RecommendedPlaylist {
    bvid: String,
    title: String,
    uploader_name: String,
    cover_url: String,
    duration_seconds: u64,
    play_count: u64,
}

#[derive(Deserialize)]
struct FeedPage {
    archives: Vec<serde_json::Value>,
}

#[derive(Deserialize)]
struct FeedVideo {
    bvid: String,
    title: String,
    #[serde(default)]
    cover: String,
    #[serde(default)]
    author: FeedAuthor,
    duration: u64,
    #[serde(default)]
    stat: FeedStats,
}

#[derive(Default, Deserialize)]
struct FeedAuthor {
    #[serde(default)]
    name: String,
}

#[derive(Default, Deserialize)]
struct FeedStats {
    #[serde(default)]
    view: u64,
}

const PLAYLIST_MARKERS: &[&str] = &[
    "歌单",
    "歌單",
    "音乐合集",
    "歌曲合集",
    "音乐合辑",
    "歌曲合辑",
    "音乐选集",
    "歌曲选集",
    "热歌榜",
    "歌曲串烧",
    "音乐串烧",
    "音樂合集",
    "熱門歌曲",
    "playlist",
];

fn has_playlist_marker(text: &str) -> bool {
    let text = text.to_ascii_lowercase();
    PLAYLIST_MARKERS.iter().any(|word| text.contains(word))
}

fn single_song_loop(title: &str) -> bool {
    [
        "单曲循环",
        "單曲循環",
        "循环一万遍",
        "循環一萬遍",
        "循环10000遍",
        "一首歌循环",
    ]
    .iter()
    .any(|word| title.contains(word))
}

fn candidates(
    videos: impl IntoIterator<Item = FeedVideo>,
    seen: &mut HashSet<String>,
) -> impl Iterator<Item = FeedVideo> {
    videos.into_iter().filter(move |video| {
        video.duration > MIN_DURATION
            && valid_bvid(&video.bvid)
            && !video.title.trim().is_empty()
            && !single_song_loop(&video.title)
            && seen.insert(video.bvid.clone())
    })
}

impl From<FeedVideo> for RecommendedPlaylist {
    fn from(video: FeedVideo) -> Self {
        Self {
            bvid: video.bvid,
            title: video.title,
            uploader_name: video.author.name,
            cover_url: normalize_url(&video.cover),
            duration_seconds: video.duration,
            play_count: video.stat.view,
        }
    }
}

impl BilibiliProvider {
    async fn music_feed_page(&self, page: u8) -> Result<FeedPage, ProviderError> {
        let mut url = self.api_url(MUSIC_FEED_PATH);
        url.query_pairs_mut()
            .append_pair("display_id", &page.to_string())
            .append_pair("request_cnt", "15")
            .append_pair("from_region", MUSIC_REGION)
            .append_pair("device", "web")
            .append_pair("plat", "30");
        self.read_json(
            url,
            requests::Stage::Catalog,
            RequestPriority::Resume,
            Some(Url::parse(MUSIC_PAGE).expect("static Bilibili music page")),
            |lease, status, headers, value| {
                if value["code"].as_i64() == Some(62013) {
                    return Ok(FeedPage { archives: vec![] });
                }
                envelope_data(lease, status, headers, value, false)
            },
        )
        .await
    }

    pub async fn recommended_playlists(&self) -> Result<Vec<RecommendedPlaylist>, ProviderError> {
        let mut seen = HashSet::new();
        let mut lookups = TAG_LOOKUP_LIMIT;
        let mut playlists = Vec::new();
        // Follow the music channel's default feed as its page loads more cards.
        for page in 1..=PAGE_LIMIT {
            let FeedPage { archives } = self.music_feed_page(page).await?;
            if archives.is_empty() {
                break;
            }
            let batch: Vec<FeedVideo> = archives
                .into_iter()
                .filter_map(|video| serde_json::from_value(video).ok())
                .collect();
            if batch.is_empty() {
                return Err(ProviderError::UnexpectedResponse);
            }
            for video in candidates(batch, &mut seen) {
                let mut matches = has_playlist_marker(&video.title);
                if !matches && lookups > 0 {
                    lookups -= 1;
                    match self.video_tags(&video.bvid).await {
                        Ok(tags) => matches = tags.iter().any(|tag| has_playlist_marker(tag)),
                        Err(error) if error.is_request_restricted() => lookups = 0,
                        Err(_) => {}
                    }
                }
                if matches {
                    playlists.push(video.into());
                    if playlists.len() == PLAYLIST_LIMIT {
                        return Ok(playlists);
                    }
                }
            }
        }
        Ok(playlists)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn video(bvid: &str, title: &str, duration: u64, view: u64) -> FeedVideo {
        serde_json::from_value(json!({
            "bvid": bvid, "title": title, "duration": duration, "stat": {"view": view},
            "cover": "//i0.hdslb.com/example.jpg", "author": {"name": "B 站音乐"}
        }))
        .unwrap()
    }

    #[test]
    fn recommendations_keep_feed_order_and_first_occurrence() {
        let mut seen = HashSet::new();
        let mut results: Vec<RecommendedPlaylist> = candidates(
            [
                video("BV1111111111", "流行歌单", 1800, 90_000),
                video("BV3333333333", "City Pop Playlist", 1801, 210),
                video("BV4444444444", "单曲循环歌单", 2200, 40_000),
            ],
            &mut seen,
        )
        .map(Into::into)
        .collect();
        results.extend(
            candidates(
                [
                    video("BV3333333333", "City Pop Playlist", 1801, 245),
                    video("BV2222222222", "歌曲选集", 3500, 250),
                ],
                &mut seen,
            )
            .map(RecommendedPlaylist::from),
        );
        assert_eq!(results.len(), 2);
        assert_eq!(results[0].bvid, "BV3333333333");
        assert_eq!(results[0].play_count, 210);
        assert_eq!(results[1].bvid, "BV2222222222");
        assert_eq!(results[1].play_count, 250);
        assert_eq!(results[0].duration_seconds, 1801);
        assert_eq!(results[0].cover_url, "https://i0.hdslb.com/example.jpg");
        assert!(has_playlist_marker("City Pop Playlist"));
        assert!(has_playlist_marker("精选歌曲合集"));
        assert!(!has_playlist_marker("钢琴教学"));
    }

    #[tokio::test]
    #[ignore = "requires access to the public Bilibili music feed"]
    async fn live_music_feed_returns_playlists() {
        let provider = BilibiliProvider::new().unwrap();
        let items = provider.recommended_playlists().await.unwrap();
        assert!(!items.is_empty());
        assert!(
            items
                .iter()
                .all(|item| item.duration_seconds > MIN_DURATION)
        );
        assert!(items.len() <= PLAYLIST_LIMIT);
        println!("{} live playlist recommendations", items.len());
    }
}
