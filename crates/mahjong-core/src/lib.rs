//! Shared deterministic Mahjong game engine core.
//!
//! Note: `SeatAccess` and `SessionBinding` MUST live inside this crate (`src/access.rs`)
//! with private fields and NO public constructors or serde derives so that external crates
//! and bots can never forge or persist seat bindings.

pub mod access;
pub mod arrangement;
pub mod input;
pub mod view;
pub mod wall;

pub use mahjong_rules_core;
pub use mahjong_types;

pub mod adjudication;
pub mod claims;
pub mod game;
pub mod replay;
pub mod settlement;

pub use access::SeatAccess;
pub use game::Game;
pub use replay::jsonl::ReplayJsonl;
