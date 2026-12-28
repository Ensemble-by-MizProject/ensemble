use serde::{Deserialize, Serialize};
use thiserror::Error;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ChapterStructureDiff {
    pub position: usize,
    pub local_title: Option<String>,
    pub remote_title: Option<String>,
    pub remote_chapter_id: Option<u64>,
    pub reason: String,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Ao3ErrorKind {
    CloudflareChallenge,
    CloudflareBlocked,
    RateLimited,
    Ao3Maintenance,
    NotAuthenticated,
    SessionExpired,
    InvalidWorkUrl,
    AuthorMismatch,
    WorkMismatch,
    StructureConflict,
    SubmissionRejected,
    Validation,
    Storage,
    Network,
}

#[derive(Debug, Error, Clone)]
pub enum Ao3UploadError {
    #[error("{message}")]
    CloudflareChallenge {
        cf_ray: Option<String>,
        status: u16,
        message: String,
    },

    #[error("{message}")]
    CloudflareBlocked {
        cf_ray: Option<String>,
        status: u16,
        message: String,
    },

    #[error("{message}")]
    RateLimited {
        retry_after_secs: Option<u64>,
        message: String,
    },

    #[error("{message}")]
    Ao3Maintenance { status: u16, message: String },

    #[error("{0}")]
    NotAuthenticated(String),

    #[error("{0}")]
    SessionExpired(String),

    #[error("{0}")]
    InvalidWorkUrl(String),

    #[error("{message}")]
    AuthorMismatch {
        signed_in_user: String,
        remote_authors: Vec<String>,
        local_author: String,
        message: String,
    },

    #[error("{reason}")]
    WorkMismatch {
        work_id: u64,
        remote_title: String,
        local_title: String,
        reason: String,
    },

    #[error("{summary}")]
    StructureConflict {
        local_count: usize,
        remote_count: usize,
        summary: String,
        diffs: Vec<ChapterStructureDiff>,
    },

    #[error("{message}")]
    SubmissionRejected {
        errors: Vec<String>,
        message: String,
    },

    #[error("{0}")]
    Validation(String),

    #[error("{0}")]
    Storage(String),

    #[error("{0}")]
    Network(String),
}

impl Ao3UploadError {
    pub fn kind(&self) -> Ao3ErrorKind {
        match self {
            Self::CloudflareChallenge { .. } => Ao3ErrorKind::CloudflareChallenge,
            Self::CloudflareBlocked { .. } => Ao3ErrorKind::CloudflareBlocked,
            Self::RateLimited { .. } => Ao3ErrorKind::RateLimited,
            Self::Ao3Maintenance { .. } => Ao3ErrorKind::Ao3Maintenance,
            Self::NotAuthenticated(_) => Ao3ErrorKind::NotAuthenticated,
            Self::SessionExpired(_) => Ao3ErrorKind::SessionExpired,
            Self::InvalidWorkUrl(_) => Ao3ErrorKind::InvalidWorkUrl,
            Self::AuthorMismatch { .. } => Ao3ErrorKind::AuthorMismatch,
            Self::WorkMismatch { .. } => Ao3ErrorKind::WorkMismatch,
            Self::StructureConflict { .. } => Ao3ErrorKind::StructureConflict,
            Self::SubmissionRejected { .. } => Ao3ErrorKind::SubmissionRejected,
            Self::Validation(_) => Ao3ErrorKind::Validation,
            Self::Storage(_) => Ao3ErrorKind::Storage,
            Self::Network(_) => Ao3ErrorKind::Network,
        }
    }

    pub fn cf_ray(&self) -> Option<&str> {
        match self {
            Self::CloudflareChallenge { cf_ray, .. } | Self::CloudflareBlocked { cf_ray, .. } => {
                cf_ray.as_deref()
            }
            _ => None,
        }
    }

    pub fn retry_after_secs(&self) -> Option<u64> {
        match self {
            Self::RateLimited {
                retry_after_secs, ..
            } => *retry_after_secs,
            _ => None,
        }
    }

    pub fn is_cloudflare(&self) -> bool {
        matches!(
            self,
            Self::CloudflareChallenge { .. } | Self::CloudflareBlocked { .. }
        )
    }
}
