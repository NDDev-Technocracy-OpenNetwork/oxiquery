//! Portable text normalization and query planning for multilingual search.
//!
//! # Examples
//!
//! ```rust
//! use oxiquery::{fold, plan::QueryPlanner};
//!
//! assert_eq!(fold("İstanbul, Straße, Қала"), "istanbul, strasse, кала");
//! let plan = QueryPlanner::default().plan("Running");
//! assert!(plan.lanes.iter().any(|lane| lane.text == "run"));
//! ```
//!
#![forbid(unsafe_code)]
#![cfg_attr(not(feature = "std"), no_std)]

extern crate alloc;

pub mod index;
#[cfg(feature = "isbn")]
pub mod isbn;
pub mod layout;
#[cfg(feature = "meilisearch")]
pub mod meilisearch;
pub mod plan;
#[cfg(feature = "postgres")]
pub mod postgres;
pub mod stem;
mod text;
pub mod translit;
#[cfg(feature = "wasm")]
pub mod wasm;

pub use text::{Script, classify_script, fold, normalize, tokenize};
