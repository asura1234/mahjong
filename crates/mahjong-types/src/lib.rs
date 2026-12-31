//! Shared frozen data contract for the deterministic Mahjong engine, rule language, bots,
//! runner, and replay format.
//!
//! # Security / Information-Isolation Boundary
//!
//! `SeatAccess` and `SessionBinding` intentionally do **not** live in `mahjong-types`.
//! They live privately inside `mahjong-core` (`crates/mahjong-core/src/access.rs`) with private
//! fields and no public constructors or serde derives, guaranteeing that bots and external crates
//! can never forge, inspect, or serialize live seat access tokens.

pub mod action;
pub mod adjudication;
pub mod arrangement;
pub mod event;
pub mod ids;
pub mod input;
pub mod ratio;
pub mod replay;
pub mod rng;
pub mod rule;
pub mod ruleset;
pub mod scoring;
pub mod settlement;
pub mod tile;
pub mod view;
pub mod wall;

pub use action::*;
pub use adjudication::*;
pub use arrangement::*;
pub use event::*;
pub use ids::*;
pub use input::*;
pub use ratio::*;
pub use replay::*;
pub use rng::*;
pub use rule::*;
pub use ruleset::*;
pub use scoring::*;
pub use settlement::*;
pub use tile::*;
pub use view::*;
pub use wall::*;
