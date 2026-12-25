use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DownloadProgress {
    pub id: String,
    pub percent: f32,
    pub speed: String,
    pub eta: String,
    pub status: String,
    pub output_path: Option<String>,
    pub filename: Option<String>,
    pub error_message: Option<String>,
    pub skipped_reason: Option<String>,
}

impl DownloadProgress {
    pub fn queued(id: String) -> Self {
        Self {
            id,
            percent: 0.0,
            speed: "En cola...".to_string(),
            eta: String::new(),
            status: "queued".to_string(),
            output_path: None,
            filename: None,
            error_message: None,
            skipped_reason: None,
        }
    }

    pub fn downloading(id: String, percent: f32, speed: String, eta: String) -> Self {
        Self {
            id,
            percent,
            speed,
            eta,
            status: "downloading".to_string(),
            output_path: None,
            filename: None,
            error_message: None,
            skipped_reason: None,
        }
    }

    pub fn processing(id: String) -> Self {
        Self {
            id,
            percent: 99.0,
            speed: String::new(),
            eta: String::new(),
            status: "processing".to_string(),
            output_path: None,
            filename: None,
            error_message: None,
            skipped_reason: None,
        }
    }

    pub fn processing_stage(id: String, percent: f32, stage: String) -> Self {
        Self {
            id,
            percent,
            speed: stage,
            eta: String::new(),
            status: "processing".to_string(),
            output_path: None,
            filename: None,
            error_message: None,
            skipped_reason: None,
        }
    }

    pub fn finished(id: String, output_path: String, filename: Option<String>) -> Self {
        Self {
            id,
            percent: 100.0,
            speed: String::new(),
            eta: String::new(),
            status: "finished".to_string(),
            output_path: Some(output_path),
            filename,
            error_message: None,
            skipped_reason: None,
        }
    }

    pub fn skipped(id: String, output_path: Option<String>, reason: String) -> Self {
        let filename = output_path
            .as_deref()
            .and_then(|p| std::path::Path::new(p).file_name())
            .map(|n| n.to_string_lossy().to_string());
        Self {
            id,
            percent: 100.0,
            speed: String::new(),
            eta: String::new(),
            status: "skipped".to_string(),
            output_path,
            filename,
            error_message: None,
            skipped_reason: Some(reason),
        }
    }

    pub fn cancelled(id: String) -> Self {
        Self {
            id,
            percent: 0.0,
            speed: String::new(),
            eta: String::new(),
            status: "cancelled".to_string(),
            output_path: None,
            filename: None,
            error_message: None,
            skipped_reason: None,
        }
    }

    pub fn error(id: String, message: String) -> Self {
        Self {
            id,
            percent: 0.0,
            speed: String::new(),
            eta: String::new(),
            status: "error".to_string(),
            output_path: None,
            filename: None,
            error_message: Some(message),
            skipped_reason: None,
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct CustomDownloadMetadata {
    #[serde(default)]
    pub artist: Option<String>,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub album: Option<String>,
}

impl CustomDownloadMetadata {
    pub fn is_empty(&self) -> bool {
        self.artist.is_none() && self.title.is_none() && self.album.is_none()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RemoteDownloadPayload {
    #[serde(default)]
    pub id: Option<String>,
    pub url: String,
    #[serde(default)]
    pub title: Option<String>,
    pub mode: String,
    pub quality: String,
    #[serde(default)]
    pub thumbnail: Option<String>,
    #[serde(default)]
    pub custom_artist: Option<String>,
    #[serde(default)]
    pub custom_title: Option<String>,
    #[serde(default)]
    pub custom_album: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RemoteDownloadQueued {
    pub id: String,
    pub status: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RemoteDownloadStatus {
    pub id: String,
    pub title: String,
    pub url: String,
    pub mode: String,
    pub quality: String,
    pub thumbnail: Option<String>,
    pub percent: f32,
    pub speed: String,
    pub eta: String,
    pub status: String,
    pub output_path: Option<String>,
    pub error_message: Option<String>,
    pub skipped_reason: Option<String>,
}
