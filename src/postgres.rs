//! Full-text and trigram inputs for parameterized PostgreSQL queries.
use alloc::{collections::BTreeSet, string::String, vec::Vec};

use crate::{
    fold,
    index::IndexTerms,
    plan::{MatchPolicy, QueryPlan},
    tokenize,
};

const MAX_LEXEME_BYTES: usize = 2046;
const MAX_QUERY_BYTES: usize = (1 << 20) - 1;

/// How to combine terms and apply prefix matching.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum TsQueryMode {
    /// Require every term.
    And,
    /// Match any term.
    Or,
    /// Require every term, with prefix matching for each one.
    PrefixAnd,
    /// Require every term, with a prefix on the final term until whitespace is typed.
    PrefixLastAnd,
}

/// Folds a lexeme and retains only letters and numbers.
///
/// Returns None if no letters or numbers remain or the lexeme exceeds
/// PostgreSQL's text-search limit.
#[must_use]
pub fn sanitize_tsquery_lexeme(token: &str) -> Option<String> {
    let lexeme: String = fold(token)
        .chars()
        .filter(|ch| ch.is_alphanumeric())
        .collect();
    (!lexeme.is_empty() && lexeme.len() <= MAX_LEXEME_BYTES).then_some(lexeme)
}

/// Builds a tsquery expression for use as a bound parameter.
///
/// Returns None when no terms remain or when a term or expression is too large
/// for PostgreSQL text search.
#[must_use]
pub fn to_tsquery(input: &str, mode: TsQueryMode) -> Option<String> {
    tsquery(input, mode, !input.ends_with(char::is_whitespace))
}

fn tsquery(input: &str, mode: TsQueryMode, prefix_last: bool) -> Option<String> {
    let separator = if mode == TsQueryMode::Or {
        " | "
    } else {
        " & "
    };
    let mut result = String::new();
    let mut terms = tokenize(input).peekable();
    while let Some(term) = terms.next() {
        let lexeme = sanitize_tsquery_lexeme(term)?;
        if !result.is_empty() {
            result.push_str(separator);
        }
        result.push_str(&lexeme);
        if mode == TsQueryMode::PrefixAnd
            || (mode == TsQueryMode::PrefixLastAnd && prefix_last && terms.peek().is_none())
        {
            result.push_str(":*");
        }
        if result.len() > MAX_QUERY_BYTES {
            return None;
        }
    }
    (!result.is_empty()).then_some(result)
}

/// Combines each distinct lane expression with OR, keeping lane order.
///
/// Each lane uses AND and applies its own final-token matching policy.
/// Returns None if no lane produces an expression or the result is too large.
#[must_use]
pub fn to_tsquery_from_plan(plan: &QueryPlan) -> Option<String> {
    let mut seen = BTreeSet::new();
    let mut expressions = Vec::new();
    let mut bytes = 0;
    for lane in &plan.lanes {
        let prefix = lane.matching == MatchPolicy::PrefixLast;
        let Some(expression) = tsquery(&lane.text, TsQueryMode::PrefixLastAnd, prefix) else {
            continue;
        };
        if seen.insert(expression.clone()) {
            bytes += expression.len() + 2 + usize::from(!expressions.is_empty()) * 3;
            if bytes > MAX_QUERY_BYTES {
                return None;
            }
            expressions.push(alloc::format!("({expression})"));
        }
    }
    match expressions.len() {
        0 => None,
        1 => seen.pop_first(),
        _ => Some(expressions.join(" | ")),
    }
}

/// Folds text and collapses whitespace for a bound pg_trgm parameter.
#[must_use]
pub fn trigram_query(input: &str) -> String {
    fold(input).split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Prepares text for a bound to_tsvector('simple', $1) parameter.
///
/// Preserves the order and repetitions in the positional projection, then
/// appends differing terms absent from that projection.
#[must_use]
pub fn tsvector_text(terms: &IndexTerms) -> String {
    if terms.differing.is_empty() {
        return terms.positional.join(" ");
    }

    let positional: BTreeSet<_> = terms.positional.iter().map(String::as_str).collect();
    terms
        .positional
        .iter()
        .map(String::as_str)
        .chain(
            terms
                .differing
                .iter()
                .map(String::as_str)
                .filter(|term| !positional.contains(term)),
        )
        .collect::<Vec<_>>()
        .join(" ")
}
