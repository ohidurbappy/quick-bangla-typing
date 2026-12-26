//! Phonetic Bangla input: roman letters in, Bangla words out.
//!
//! The engine is a noisy-channel decoder. A candidate word is scored by how
//! plausible the typed letters are as a spelling of it (`channel`), and by how
//! likely the word is after what has already been written (`model`), adjusted
//! by the user's own habits (`user`). `rules` is the deterministic fallback
//! that can write anything.
//!
//! `bijoy`, `clean`, `numbers` and `calendar` are tools for text that is
//! already written, and need no model.
//!
//! No dependencies, no I/O, no unsafe: it builds wherever `std` does,
//! including `wasm32-unknown-unknown`.
#![forbid(unsafe_code)]

pub mod bijoy;
pub mod calendar;
pub mod channel;
pub mod clean;
mod decoder;
mod engine;
pub mod model;
pub mod numbers;
pub mod rules;
pub mod text;
pub mod trie;
pub mod units;
mod user;

pub use decoder::LM_WEIGHT;
pub use engine::{Engine, Kind, Suggestion, Weights};
