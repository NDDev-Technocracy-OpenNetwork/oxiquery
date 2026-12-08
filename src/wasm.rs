//! JavaScript bindings for the portable text and query transforms.
use alloc::{string::String, vec::Vec};

use wasm_bindgen::prelude::wasm_bindgen;

use crate::{
    layout::{Direction, LayoutRegistry},
    plan::QueryPlanner,
};

/// Returns folded search text.
#[wasm_bindgen(js_name = "fold")]
#[must_use]
pub fn wasm_fold(input: &str) -> String {
    crate::fold(input)
}

/// Returns NFC text.
#[wasm_bindgen(js_name = "normalize")]
#[must_use]
pub fn wasm_normalize(input: &str) -> String {
    crate::normalize(input)
}

/// Returns alphanumeric tokens in input order.
#[wasm_bindgen(js_name = "tokenize")]
#[must_use]
pub fn wasm_tokenize(input: &str) -> Vec<String> {
    crate::tokenize(input).map(String::from).collect()
}

/// Returns the first candidate from the default layout pairs, trying both directions.
#[wasm_bindgen(js_name = "repairLayout")]
#[must_use]
pub fn wasm_repair_layout(input: &str) -> Option<String> {
    LayoutRegistry::default()
        .pairs()
        .flat_map(|pair| {
            [Direction::Forward, Direction::Reverse].map(move |direction| (pair, direction))
        })
        .find_map(|(pair, direction)| {
            pair.repair(input, direction)
                .map(|candidate| candidate.text)
        })
}

/// Returns lane text in the order produced by the default planner.
#[wasm_bindgen(js_name = "planQueries")]
#[must_use]
pub fn wasm_plan_queries(input: &str) -> Vec<String> {
    QueryPlanner::default()
        .plan(input)
        .lanes
        .into_iter()
        .map(|lane| lane.text)
        .collect()
}
