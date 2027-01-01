//! Thin `wasm-bindgen` JSON/wire facade compiled for both `--target web` (Web Worker)
//! and `--target nodejs` (Electron utility process over isolated preload IPC).

#![expect(
    clippy::disallowed_types,
    reason = "wasm_bindgen's BindgenedStruct macro internally references std::rc::Rc"
)]

use serde::de::DeserializeOwned;
use serde::Serialize;
use wasm_bindgen::prelude::{wasm_bindgen, JsValue};

use crate::catalog::{list_presets, preset_summary};
use crate::error::BindingError;
use crate::fixtures::{list_fixtures, load_fixture};
use crate::session::MahjongSession;
use crate::wire::{
    ExpireHumanRequest, LoadFixtureRequest, LoadPositionRequest, LoadReplayRequest, NewGameRequest,
    RearrangeRequest, StepBotsRequest, SubmitActionRequest, UndoRequest,
};

fn to_js_err(err: &BindingError) -> JsValue {
    JsValue::from_str(&err.to_wire_json())
}

fn encode_json<T: Serialize>(value: &T) -> Result<String, JsValue> {
    serde_json::to_string(value)
        .map_err(|err| to_js_err(&BindingError::Serialization(err.to_string())))
}

fn decode_json<T: DeserializeOwned>(json: &str) -> Result<T, JsValue> {
    serde_json::from_str(json).map_err(|err| to_js_err(&BindingError::InvalidJson(err.to_string())))
}

/// Return the bindings/engine crate version string.
#[wasm_bindgen]
pub fn engine_version() -> String {
    env!("CARGO_PKG_VERSION").to_owned()
}

/// Return a JSON array of all 48 built-in ruleset presets (Sichuan default).
#[wasm_bindgen]
pub fn list_presets_json() -> Result<String, JsValue> {
    let presets = list_presets().map_err(|err| to_js_err(&err))?;
    encode_json(&presets)
}

/// Return the JSON catalog summary for one built-in preset ID.
#[wasm_bindgen]
pub fn preset_summary_json(preset_id: &str) -> Result<String, JsValue> {
    let summary = preset_summary(preset_id).map_err(|err| to_js_err(&err))?;
    encode_json(&summary)
}

/// Return a JSON array describing all 11 deterministic QA fixtures.
#[wasm_bindgen]
pub fn list_fixtures_json() -> Result<String, JsValue> {
    let fixtures = list_fixtures();
    encode_json(&fixtures)
}

/// Stateful WASM handle wrapping a single trusted [`MahjongSession`].
#[wasm_bindgen]
pub struct WasmSession {
    inner: MahjongSession,
}

#[wasm_bindgen]
impl WasmSession {
    /// Start a new deterministic game from a JSON [`NewGameRequest`].
    #[wasm_bindgen(constructor)]
    pub fn new_game(request_json: &str) -> Result<WasmSession, JsValue> {
        let request: NewGameRequest = decode_json(request_json)?;
        let inner = MahjongSession::new_game(request).map_err(|err| to_js_err(&err))?;
        Ok(Self { inner })
    }

    /// Load a saved game from local or archive `ReplayJsonl` (`LoadReplayRequest` JSON).
    pub fn load_replay(request_json: &str) -> Result<WasmSession, JsValue> {
        let request: LoadReplayRequest = decode_json(request_json)?;
        let inner = MahjongSession::load_replay(request).map_err(|err| to_js_err(&err))?;
        Ok(Self { inner })
    }

    /// Resume a fresh game from a `SavedPosition` JSONL line (`LoadPositionRequest` JSON).
    pub fn load_position(request_json: &str) -> Result<WasmSession, JsValue> {
        let request: LoadPositionRequest = decode_json(request_json)?;
        let inner = MahjongSession::load_position(request).map_err(|err| to_js_err(&err))?;
        Ok(Self { inner })
    }

    /// Load one of the 11 deterministic QA fixtures (`LoadFixtureRequest` JSON).
    pub fn load_fixture(request_json: &str) -> Result<WasmSession, JsValue> {
        let request: LoadFixtureRequest = decode_json(request_json)?;
        let inner = load_fixture(&request).map_err(|err| to_js_err(&err))?;
        Ok(Self { inner })
    }

    /// Return the strict `SeatAccess`-enforced JSON projection (`SeatProjectionResponse`).
    pub fn seat_view_json(&self) -> Result<String, JsValue> {
        let view = self.inner.seat_view().map_err(|err| to_js_err(&err))?;
        encode_json(&view)
    }

    /// Return the explicit developer God View JSON (`GodViewResponse`), setting `practice_god_view_used`.
    pub fn god_view_json(&mut self) -> Result<String, JsValue> {
        let god = self.inner.god_view().map_err(|err| to_js_err(&err))?;
        encode_json(&god)
    }

    /// Return incremental visible events from `Game::visible_since` (`VisibleDeltaResponse`).
    pub fn visible_since_json(&mut self, reset_cursor: bool) -> Result<String, JsValue> {
        let delta = self
            .inner
            .visible_since(reset_cursor)
            .map_err(|err| to_js_err(&err))?;
        encode_json(&delta)
    }

    /// Classify a candidate human `Action` JSON (`Impossible | Legal | Punishable`).
    pub fn classify_action_json(&self, action_json: &str) -> Result<String, JsValue> {
        let action: mahjong_types::Action = decode_json(action_json)?;
        let ruling = self
            .inner
            .classify_action(&action)
            .map_err(|err| to_js_err(&err))?;
        encode_json(&ruling)
    }

    /// Submit a human gameplay action (`SubmitActionRequest` JSON -> `StepResult` JSON).
    pub fn submit_action_json(&mut self, request_json: &str) -> Result<String, JsValue> {
        let request: SubmitActionRequest = decode_json(request_json)?;
        let result = self
            .inner
            .submit_action(request)
            .map_err(|err| to_js_err(&err))?;
        encode_json(&result)
    }

    /// Rearrange the human seat's 1–2 row hand layout (`RearrangeRequest` JSON -> `StepResult` JSON).
    pub fn rearrange_json(&mut self, request_json: &str) -> Result<String, JsValue> {
        let request: RearrangeRequest = decode_json(request_json)?;
        let result = self
            .inner
            .rearrange(request)
            .map_err(|err| to_js_err(&err))?;
        encode_json(&result)
    }

    /// Expire the human seat's pending obligation (`ExpireHumanRequest` JSON -> `StepResult` JSON).
    pub fn expire_human_json(&mut self, request_json: &str) -> Result<String, JsValue> {
        let request: ExpireHumanRequest = decode_json(request_json)?;
        let result = self
            .inner
            .expire_human(request)
            .map_err(|err| to_js_err(&err))?;
        encode_json(&result)
    }

    /// Advance pending bot decisions (`StepBotsRequest` JSON -> `StepResult` JSON).
    pub fn step_bots_json(&mut self, request_json: &str) -> Result<String, JsValue> {
        let request: StepBotsRequest = decode_json(request_json)?;
        let result = self
            .inner
            .step_bots(request)
            .map_err(|err| to_js_err(&err))?;
        encode_json(&result)
    }

    /// Rewind and fork a new branch (`UndoRequest` JSON -> `StepResult` JSON).
    pub fn undo_json(&mut self, request_json: &str) -> Result<String, JsValue> {
        let request: UndoRequest = decode_json(request_json)?;
        let result = self.inner.undo(request).map_err(|err| to_js_err(&err))?;
        encode_json(&result)
    }

    /// Export full local, archive, seat-projected, and saved-position JSONL (`ExportReplayResponse`).
    pub fn export_replay_json(&self) -> Result<String, JsValue> {
        let bundle = self.inner.export_replay().map_err(|err| to_js_err(&err))?;
        encode_json(&bundle)
    }
}
