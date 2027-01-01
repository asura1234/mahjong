//! Serializable error surface for the JSON/WASM bindings boundary.

use mahjong_bots::BotError;
use mahjong_types::{BlockReason, EngineError, HistoryError, RuleError};
use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Structured error code returned across the JSON/WASM wire boundary.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BindingErrorCode {
    InvalidJson,
    UnknownPreset,
    UnknownFixture,
    InvalidConfig,
    RuleResolution,
    AccessDenied,
    StaleDecision,
    DuplicateReply,
    ImpossibleAction,
    InvalidArgument,
    InvalidCursor,
    NoProgress,
    InvalidRecord,
    HistoryError,
    NoPendingDecision,
    NothingToUndo,
    BotFailed,
    SerializationFailed,
}

/// Serializable error payload returned on failed wire calls.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WireError {
    pub code: BindingErrorCode,
    pub message: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub block_reason: Option<BlockReason>,
}

/// Typed error produced by [`crate::MahjongSession`] and binding helpers.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum BindingError {
    #[error("invalid JSON payload: {0}")]
    InvalidJson(String),
    #[error("unknown ruleset preset: {0}")]
    UnknownPreset(String),
    #[error("unknown fixture id: {0}")]
    UnknownFixture(String),
    #[error("invalid configuration: {0}")]
    InvalidConfig(String),
    #[error("rule error: {0}")]
    Rule(#[from] RuleError),
    #[error("engine error: {0}")]
    Engine(#[from] EngineError),
    #[error("history error: {0}")]
    History(#[from] HistoryError),
    #[error("bot error: {0}")]
    Bot(#[from] BotError),
    #[error("no pending human decision available")]
    NoPendingDecision,
    #[error("nothing to undo on the current branch")]
    NothingToUndo,
    #[error("serialization failed: {0}")]
    Serialization(String),
}

impl BindingError {
    /// Convert this error into a stable, serializable [`WireError`].
    pub fn to_wire(&self) -> WireError {
        let (code, block_reason) = match self {
            Self::InvalidJson(_) => (BindingErrorCode::InvalidJson, None),
            Self::UnknownPreset(_) => (BindingErrorCode::UnknownPreset, None),
            Self::UnknownFixture(_) => (BindingErrorCode::UnknownFixture, None),
            Self::InvalidConfig(_) => (BindingErrorCode::InvalidConfig, None),
            Self::Rule(_) => (BindingErrorCode::RuleResolution, None),
            Self::Engine(engine_err) => map_engine_error(engine_err),
            Self::History(_) => (BindingErrorCode::HistoryError, None),
            Self::Bot(_) => (BindingErrorCode::BotFailed, None),
            Self::NoPendingDecision => (BindingErrorCode::NoPendingDecision, None),
            Self::NothingToUndo => (BindingErrorCode::NothingToUndo, None),
            Self::Serialization(_) => (BindingErrorCode::SerializationFailed, None),
        };
        WireError {
            code,
            message: self.to_string(),
            block_reason,
        }
    }

    /// Serialize this error into a UTF-8 JSON object for cross-boundary rejection.
    pub(crate) fn to_wire_json(&self) -> String {
        serde_json::to_string(&self.to_wire()).unwrap_or_else(|_err| {
            r#"{"code":"serialization_failed","message":"failed to encode wire error"}"#.to_owned()
        })
    }
}

fn map_engine_error(err: &EngineError) -> (BindingErrorCode, Option<BlockReason>) {
    match err {
        EngineError::IncompatibleEngine { .. } | EngineError::InvalidRecord => {
            (BindingErrorCode::InvalidRecord, None)
        }
        EngineError::InvalidConfig | EngineError::UnknownSeat => {
            (BindingErrorCode::InvalidConfig, None)
        }
        EngineError::AccessDenied => (BindingErrorCode::AccessDenied, None),
        EngineError::StaleDecision => (BindingErrorCode::StaleDecision, None),
        EngineError::DuplicateReply => (BindingErrorCode::DuplicateReply, None),
        EngineError::Impossible(reason) => {
            (BindingErrorCode::ImpossibleAction, Some(reason.clone()))
        }
        EngineError::InvalidArgument => (BindingErrorCode::InvalidArgument, None),
        EngineError::InvalidCursor => (BindingErrorCode::InvalidCursor, None),
        EngineError::NoProgress => (BindingErrorCode::NoProgress, None),
    }
}
