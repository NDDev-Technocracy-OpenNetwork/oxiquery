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
pub mod layout;
pub mod plan;
pub mod stem;
mod text;
pub mod translit;

pub use text::{Script, classify_script, fold, normalize, tokenize};
