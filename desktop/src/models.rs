use serde::{Deserialize, Serialize};

/// Authenticated SoundCloud user profile.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct User {
    pub id: u64,
    pub username: String,
    pub avatar_url: Option<String>,
    pub permalink_url: Option<String>,
    pub subscription_plan: Option<String>,
    pub is_go_plus: bool,
}

/// Core track metadata displayed in track lists and the player bar.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Track {
    pub id: u64,
    pub urn: String,
    pub title: String,
    pub artist: String,
    pub duration_ms: u64,
    pub artwork_url: Option<String>,
    pub permalink_url: Option<String>,
    pub track_authorization: Option<String>,
    pub is_go_plus: bool,
    pub liked: bool,
}

/// User or liked playlist summary + optionally loaded tracks.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Playlist {
    pub id: u64,
    pub title: String,
    pub creator: String,
    pub artwork_url: Option<String>,
    pub track_count: usize,
    pub tracks: Vec<Track>,
}

/// Primary sidebar navigation destinations.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NavTab {
    Search,
    Likes,
    Playlists,
    Queue,
    Settings,
}

/// Sections inside the Settings view.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SettingsTab {
    #[default]
    Audio,
    Equalizer,
    Appearance,
    Storage,
    Account,
    About,
}

/// Playback repeat cycle modes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum RepeatMode {
    #[default]
    Off,
    All,
    One,
}

impl RepeatMode {
    pub fn next(self) -> Self {
        match self {
            Self::Off => Self::All,
            Self::All => Self::One,
            Self::One => Self::Off,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Off => "Repeat: Off",
            Self::All => "Repeat: All",
            Self::One => "Repeat: One",
        }
    }
}

/// Severity for floating glass toast notifications.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToastKind {
    Info,
    Success,
    Error,
}

/// Transient floating toast displayed above the player bar.
#[derive(Debug, Clone)]
pub struct Toast {
    pub message: String,
    pub kind: ToastKind,
    pub created_at: f64,
}

/// Active audio stream quality tier reported to the player bar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StreamQuality {
    Hq256,
    Hq160,
    SqMp3,
    SqOpus,
    Standard,
}

impl StreamQuality {
    pub fn badge(self) -> &'static str {
        match self {
            Self::Hq256 => "256K AAC",
            Self::Hq160 => "160K AAC",
            Self::SqMp3 => "MP3 128",
            Self::SqOpus => "OPUS",
            Self::Standard => "SQ",
        }
    }

    pub fn is_hq(self) -> bool {
        matches!(self, Self::Hq256 | Self::Hq160)
    }
}

/// Asynchronous events emitted from background tasks to the UI thread.
#[derive(Debug)]
pub enum AppEvent {
    AuthVerified {
        user: User,
        client_id: Option<String>,
    },
    AuthFailed(String),
    SearchResults {
        tracks: Vec<Track>,
        has_more: bool,
        append: bool,
    },
    SearchFailed(String),
    LikesLoaded {
        tracks: Vec<Track>,
        next_href: Option<String>,
        append: bool,
    },
    LikesFailed(String),
    PlaylistsLoaded(Vec<Playlist>),
    PlaylistsFailed(String),
    PlaylistTracksLoaded {
        playlist_id: u64,
        tracks: Vec<Track>,
    },
    PlaylistTracksFailed(String),
    LikeToggleFailed {
        track_id: u64,
        revert_to: bool,
        error: String,
    },
    TrackBuffering {
        generation: u64,
        buffering: bool,
    },
    TrackLoadReady {
        generation: u64,
        quality: StreamQuality,
    },
    TrackLoadFailed {
        generation: u64,
        error: String,
    },
    AudioEnded,
}
