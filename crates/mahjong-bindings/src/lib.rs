//! Deterministic Rust and WebAssembly bindings for the Mahjong Web and Electron clients.
//!
//! This crate exposes a serializable JSON/wire boundary compiled for both `--target web`
//! (browser Web Worker) and `--target nodejs` (Electron utility process over isolated preload IPC),
//! while strictly enforcing [`mahjong_core::SeatAccess`] visibility isolation on all seat views.

pub mod catalog;
pub mod error;
pub mod fixtures;
mod fixtures_fixed;
mod history;
mod projection;
pub mod session;
pub mod wasm;
pub mod wire;

pub use catalog::{
    list_presets, preset_summary, resolve_preset, PresetCatalogEntry, PresetFamily,
    PresetRulesSummary, RulesCapabilitySummary, DEFAULT_PRESET_ID,
};
pub use error::{BindingError, BindingErrorCode, WireError};
pub use fixtures::{list_fixtures, load_fixture};
pub use session::MahjongSession;
pub use wasm::{
    engine_version, list_fixtures_json, list_presets_json, preset_summary_json, WasmSession,
};
pub use wire::{
    BotProfile, BotStepRecord, DrawnSlotInfo, ExpireHumanRequest, ExportReplayResponse,
    FixtureSummary, GodSeatState, GodViewResponse, HumanDecisionSummary, LoadFixtureRequest,
    LoadPositionRequest, LoadReplayRequest, NewGameRequest, PunishableAttempt, RearrangeOperation,
    RearrangeRequest, SeatProjectionResponse, SessionPhase, StepBotsRequest, StepResult,
    SubmitActionRequest, UndoPointSummary, UndoRequest, VisibleDeltaResponse,
};
