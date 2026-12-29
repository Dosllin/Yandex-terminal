use crate::core::types::YtTrackItem;
use url::Url;

#[derive(serde::Serialize, serde::Deserialize, Clone, Debug, PartialEq, Eq)]
pub enum BrowseTarget {
    Home,
    Explore,
    Search(String),
    Browse {
        id: String,
        params: Option<String>,
    },
    Playlist(String),
    Video(String),
    Watch {
        video_id: String,
        playlist_id: Option<String>,
        params: Option<String>,
    },
    Wave,
    World,
    ArtistForTrack(String),
    LibrarySearch(String),
    WaveSettings,
    WaveOption {
        group: String,
        seed: String,
    },
    WaveReset,
    CustomWave(Vec<String>),
    DataPlaylist(String),
    Library,
    Likes,
}

impl BrowseTarget {
    pub fn from_input(input: &str) -> Result<Self, &'static str> {
        let input = input.trim();
        if input.is_empty() {
            return Err("Введи название или ссылку Яндекс Музыки");
        }
        if !input.contains("://") && !input.starts_with("//") {
            return Ok(Self::Search(input.into()));
        }
        let invalid = "Нужна прямая ссылка Яндекс Музыки на трек, альбом или плейлист";
        let url = Url::parse(input).map_err(|_| invalid)?;
        if !matches!(url.scheme(), "http" | "https")
            || !url.username().is_empty()
            || url.password().is_some()
            || url.port().is_some()
        {
            return Err(invalid);
        }
        if !matches!(
            url.host_str(),
            Some("music.yandex.ru" | "music.yandex.com" | "music.yandex.kz" | "music.yandex.by")
        ) {
            return Err(invalid);
        }
        let parts: Vec<_> = url.path().trim_matches('/').split('/').collect();
        match parts.as_slice() {
            ["track", id] | ["album", _, "track", id] if valid_video_id(id) => {
                Ok(Self::Video((*id).into()))
            }
            ["artist", id] if valid_video_id(id) => Ok(Self::Browse {
                id: (*id).into(),
                params: Some("artist:Исполнитель".into()),
            }),
            ["album", id] if valid_video_id(id) => Ok(Self::Browse {
                id: (*id).into(),
                params: None,
            }),
            ["users", user, "playlists", kind] if valid_id(user) && valid_video_id(kind) => {
                Ok(Self::Playlist(format!("{user}:{kind}")))
            }
            _ => Err(invalid),
        }
    }

    pub fn needs_account(&self) -> bool {
        matches!(
            self,
            Self::Library
                | Self::Likes
                | Self::DataPlaylist(_)
                | Self::Wave
                | Self::WaveSettings
                | Self::CustomWave(_)
                | Self::LibrarySearch(_)
        )
    }
}

pub fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 160
        && id
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-'))
}

pub fn valid_video_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 20 && id.bytes().all(|b| b.is_ascii_digit())
}

#[derive(serde::Serialize, serde::Deserialize, Clone, Debug, PartialEq, Eq)]
pub enum Occurrence {
    Data(String),
    Music(String),
}

#[derive(serde::Serialize, serde::Deserialize, Clone, Debug, PartialEq, Eq)]
pub enum Mutation {
    PlayingRating {
        video_id: String,
        positive: bool,
        add: bool,
        remove_opposite: bool,
    },
    Create(String),
    Add {
        playlist: BrowseTarget,
        video_id: String,
    },
    Remove {
        playlist: BrowseTarget,
        video_id: String,
        occurrence: Occurrence,
    },
    Dislike {
        video_id: String,
        disliked: bool,
    },
    PlaylistLike {
        playlist: BrowseTarget,
        liked: bool,
    },
    Rate {
        video_id: String,
        liked: bool,
    },
}

#[derive(serde::Serialize, serde::Deserialize, Clone, Debug)]
pub enum YtmItem {
    Track {
        video_id: String,
        item: YtTrackItem,
        radio: Option<BrowseTarget>,
        occurrence: Option<Occurrence>,
    },
    Collection {
        title: String,
        subtitle: String,
        thumbnail: Option<String>,
        target: BrowseTarget,
        editable: bool,
    },
}

impl YtmItem {
    pub fn title(&self) -> &str {
        match self {
            Self::Track { item, .. } => &item.title,
            Self::Collection { title, .. } => title,
        }
    }

    pub fn subtitle(&self) -> &str {
        match self {
            Self::Track { item, .. } => &item.artist,
            Self::Collection { subtitle, .. } => subtitle,
        }
    }

    pub fn thumbnail_url(&self) -> Option<&str> {
        match self {
            Self::Track { item, .. } => item.thumbnail.as_deref(),
            Self::Collection { thumbnail, .. } => thumbnail.as_deref(),
        }
    }
}

#[derive(serde::Serialize, serde::Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Continuation(pub String);

#[derive(serde::Serialize, serde::Deserialize, Clone, Debug)]
pub struct YtmShelf {
    pub title: String,
    pub items: Vec<YtmItem>,
    pub continuation: Option<Continuation>,
}

#[derive(serde::Serialize, serde::Deserialize, Clone, Debug)]
pub struct MoodChip {
    pub label: String,
    pub target: BrowseTarget,
}

#[derive(serde::Serialize, serde::Deserialize, Clone, Debug, Default)]
pub struct YtmPage {
    pub title: String,
    pub shelves: Vec<YtmShelf>,
    pub moods: Vec<MoodChip>,
    pub skipped_cards: usize,
}

#[derive(serde::Serialize, serde::Deserialize, Clone, Debug, Default, PartialEq, Eq)]
pub enum YtmShelfStatus {
    #[default]
    Idle,
    Loading,
    Ready,
    Empty,
    AccessDenied,
    ChangedSchema,
    Failed(String),
}

impl YtmShelfStatus {
    pub fn message(&self) -> Option<&str> {
        match self {
            Self::Idle | Self::Ready => None,
            Self::Loading => Some("Загрузка каталога…"),
            Self::Empty => Some("В этом разделе пока ничего нет"),
            Self::AccessDenied => Some("Раздел недоступен в гостевом режиме или в твоём регионе"),
            Self::ChangedSchema => Some("Яндекс Музыка изменил структуру ответа"),
            Self::Failed(message) => Some(message),
        }
    }
}

#[cfg(test)]
pub fn track(
    video_id: &str,
    title: String,
    artist: String,
    duration_ms: Option<u64>,
    thumbnail: Option<String>,
    radio: Option<BrowseTarget>,
) -> YtmItem {
    YtmItem::Track {
        video_id: video_id.into(),
        item: YtTrackItem {
            id: video_id.into(),
            webpage_url: format!("https://music.yandex.ru/track/{video_id}"),
            title,
            artist,
            duration_ms,
            thumbnail,
        },
        radio,
        occurrence: None,
    }
}
