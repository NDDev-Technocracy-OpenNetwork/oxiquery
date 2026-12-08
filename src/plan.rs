//! Bounded, ordered candidates for an engine-neutral search query.
use alloc::{string::String, vec::Vec};

use crate::{
    Script, classify_script, fold,
    index::{SynonymExpander, SynonymForm, morphology},
    layout::{Direction, LayoutRegistry, protected_token},
    normalize,
    text::lowercase,
    tokenize,
    translit::{Locale, Transliterator},
};

/// Describes how a candidate was derived.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum LaneKind {
    /// Original query in NFC.
    Exact,
    /// Folded casing, diacritics, and letters.
    Folded,
    /// Folded word stems.
    Morphology,
    /// Physical keyboard repair.
    Layout,
    /// Latin-to-Cyrillic transliteration.
    CrossScript,
    /// A query made up entirely of protected identifiers.
    Identifier,
    /// A domain entity supplied by the caller.
    Entity,
    /// A caller-defined or synonym lane.
    Custom,
}

/// Matching behavior suggested to the search adapter.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum MatchPolicy {
    /// Match the final token as a prefix.
    PrefixLast,
    /// Match every token in full.
    WholeTokens,
}

/// The provenance of a lane.
#[derive(Clone, Debug, Eq, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum LaneReason {
    /// A built-in text transform.
    Transform,
    /// A keymap pair and its repair direction.
    Keyboard {
        /// Registered pair identifier.
        pair_id: String,
        /// Direction from that pair.
        direction: Direction,
    },
    /// A one-hop alternative from a caller-provided synonym table.
    Synonym,
    /// A lane supplied by the caller.
    Caller,
}

/// One candidate for downstream search.
#[derive(Clone, Debug, Eq, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct QueryLane {
    /// Candidate classification.
    pub kind: LaneKind,
    /// Search text.
    pub text: String,
    /// Configured relative weight.
    pub weight: u16,
    /// Suggested matching behavior.
    pub matching: MatchPolicy,
    /// How this candidate was produced.
    pub reason: LaneReason,
}

/// Weights for the planner's lane types. Zero disables a lane.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct LaneWeights {
    /// Exact text.
    pub exact: u16,
    /// Folded text.
    pub folded: u16,
    /// Stemmed text.
    pub morphology: u16,
    /// Keyboard repair.
    pub layout: u16,
    /// Transliteration.
    pub cross_script: u16,
    /// Protected identifiers.
    pub identifier: u16,
    /// Caller entities.
    pub entity: u16,
    /// Custom and synonym lanes.
    pub custom: u16,
}

impl Default for LaneWeights {
    fn default() -> Self {
        Self {
            exact: 100,
            folded: 90,
            morphology: 75,
            layout: 65,
            cross_script: 55,
            identifier: 100,
            entity: 90,
            custom: 50,
        }
    }
}

impl LaneWeights {
    /// Returns the configured weight for one lane kind.
    #[must_use]
    pub const fn get(self, kind: LaneKind) -> u16 {
        match kind {
            LaneKind::Exact => self.exact,
            LaneKind::Folded => self.folded,
            LaneKind::Morphology => self.morphology,
            LaneKind::Layout => self.layout,
            LaneKind::CrossScript => self.cross_script,
            LaneKind::Identifier => self.identifier,
            LaneKind::Entity => self.entity,
            LaneKind::Custom => self.custom,
        }
    }
}

/// Limits and language context for planning.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct QueryPlannerConfig {
    /// Maximum input and candidate UTF-8 byte count.
    pub max_bytes: usize,
    /// Maximum input and candidate count of alphanumeric tokens.
    pub max_tokens: usize,
    /// Maximum number of lanes after guarding and deduplication.
    pub max_lanes: usize,
    /// Optional nominal morphology hint for Cyrillic words.
    pub locale: Option<Locale>,
    /// Optional Cyrillic transliteration target.
    pub transliteration: Option<Locale>,
    /// Treat whitespace at the end of the input as a completed final token.
    pub whole_token_on_trailing_space: bool,
    /// Relative weights by lane type.
    pub weights: LaneWeights,
}

impl Default for QueryPlannerConfig {
    fn default() -> Self {
        Self {
            max_bytes: 4096,
            max_tokens: 32,
            max_lanes: 12,
            locale: None,
            transliteration: Some(Locale::Russian),
            whole_token_on_trailing_space: true,
            weights: LaneWeights::default(),
        }
    }
}

/// Allows a caller to reject queries and individual candidates.
pub trait QueryGuard {
    /// Checks the input before any normalization or repair.
    fn allow_query(&self, _input: &str) -> bool {
        true
    }

    /// Checks a candidate before it occupies a lane.
    fn allow_lane(&self, _input: &str, _lane: &QueryLane) -> bool {
        true
    }
}

/// Why the planner did or did not produce candidates.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum PlanStatus {
    /// Planning completed.
    Planned,
    /// Only whitespace was supplied.
    Empty,
    /// The input exceeded a byte or token cap.
    LimitExceeded,
    /// A caller guard rejected the input.
    Rejected,
}

/// The ordered alternatives and the planning status.
#[derive(Clone, Debug, Eq, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct QueryPlan {
    /// Outcome of query-level checks.
    pub status: PlanStatus,
    /// Deduplicated by candidate text and matching policy. Earlier lanes win.
    pub lanes: Vec<QueryLane>,
}

/// Creates plans using a configuration and caller-supplied tables.
#[derive(Default)]
pub struct QueryPlanner<'a> {
    config: QueryPlannerConfig,
    layouts: LayoutRegistry<'a>,
    synonyms: Option<&'a SynonymExpander>,
    guard: Option<&'a dyn QueryGuard>,
}

impl<'a> QueryPlanner<'a> {
    /// Creates a planner with the default layout pairs.
    #[must_use]
    pub fn new(config: QueryPlannerConfig) -> Self {
        Self {
            config,
            ..Self::default()
        }
    }

    /// Uses the supplied registry for layout repair.
    #[must_use]
    pub fn with_layouts(mut self, layouts: LayoutRegistry<'a>) -> Self {
        self.layouts = layouts;
        self
    }

    /// Enables exact, folded, and stemmed synonym lookups.
    #[must_use]
    pub fn with_synonyms(mut self, synonyms: &'a SynonymExpander) -> Self {
        self.synonyms = Some(synonyms);
        self
    }

    /// Enables a caller-supplied query and lane guard.
    #[must_use]
    pub fn with_guard(mut self, guard: &'a dyn QueryGuard) -> Self {
        self.guard = Some(guard);
        self
    }

    fn fits(&self, text: &str) -> bool {
        text.len() <= self.config.max_bytes
            && tokenize(text)
                .take(self.config.max_tokens.saturating_add(1))
                .count()
                <= self.config.max_tokens
    }

    /// Builds a query plan without caller-supplied entity or custom lanes.
    #[must_use]
    pub fn plan(&self, input: &str) -> QueryPlan {
        self.plan_with_lanes(input, core::iter::empty())
    }

    /// Builds a plan and appends caller-provided lanes up to the configured caps.
    /// Caller-provided lanes use their own weights and matching policy.
    #[must_use]
    pub fn plan_with_lanes(
        &self,
        input: &str,
        extra: impl IntoIterator<Item = QueryLane>,
    ) -> QueryPlan {
        let mut plan = QueryPlan {
            status: PlanStatus::Planned,
            lanes: Vec::new(),
        };
        let query = input.trim();
        if !self.fits(input) {
            plan.status = PlanStatus::LimitExceeded;
        } else if query.is_empty() {
            plan.status = PlanStatus::Empty;
        } else if self.guard.is_some_and(|guard| !guard.allow_query(input)) {
            plan.status = PlanStatus::Rejected;
        }
        if plan.status != PlanStatus::Planned || self.config.max_lanes == 0 {
            return plan;
        }

        let matching =
            if self.config.whole_token_on_trailing_space && input.ends_with(char::is_whitespace) {
                MatchPolicy::WholeTokens
            } else {
                MatchPolicy::PrefixLast
            };
        let mut lanes = Lanes {
            planner: self,
            input,
            matching,
            items: &mut plan.lanes,
        };
        let identifier = query.split_whitespace().all(protected_token);
        if identifier && self.config.weights.identifier > 0 {
            lanes.push(QueryLane {
                kind: LaneKind::Identifier,
                text: String::from(query),
                weight: self.config.weights.identifier,
                matching: MatchPolicy::WholeTokens,
                reason: LaneReason::Transform,
            });
        } else {
            lanes.add(LaneKind::Exact, normalize(query), LaneReason::Transform);
        }
        if !identifier {
            self.expand(query, &mut lanes);
        }
        for lane in extra {
            if lanes.full() {
                break;
            }
            lanes.push(lane);
        }
        plan
    }

    fn expand(&self, query: &str, lanes: &mut Lanes<'_, '_>) {
        let mut folded = String::with_capacity(query.len());
        for part in query.split_inclusive(char::is_whitespace) {
            let chunk = part.trim_end_matches(char::is_whitespace);
            if protected_token(chunk) {
                folded.push_str(chunk);
            } else {
                folded.push_str(&fold(chunk));
            }
            folded.push_str(&part[chunk.len()..]);
        }
        lanes.add(LaneKind::Folded, folded, LaneReason::Transform);
        if !lanes.full() && self.config.weights.morphology != 0 {
            let stemmed = query
                .split_whitespace()
                .map(|chunk| {
                    if protected_token(chunk) {
                        String::from(chunk)
                    } else {
                        tokenize(chunk)
                            .map(|token| morphology(&lowercase(token), self.config.locale))
                            .collect::<Vec<_>>()
                            .join(" ")
                    }
                })
                .filter(|chunk| !chunk.is_empty())
                .collect::<Vec<_>>()
                .join(" ");
            lanes.add(LaneKind::Morphology, stemmed, LaneReason::Transform);
        }

        if self.config.weights.layout != 0 {
            for pair in self.layouts.pairs() {
                for direction in [Direction::Forward, Direction::Reverse] {
                    if lanes.full() {
                        return;
                    }
                    if let Some(candidate) = pair.repair(query, direction) {
                        lanes.add(
                            LaneKind::Layout,
                            candidate.text,
                            LaneReason::Keyboard {
                                pair_id: candidate.pair_id,
                                direction: candidate.direction,
                            },
                        );
                    }
                }
            }
        }

        if !lanes.full()
            && self.config.weights.cross_script != 0
            && let Some(locale @ (Locale::Russian | Locale::Kazakh)) = self.config.transliteration
            && query
                .split_whitespace()
                .any(|token| !protected_token(token) && classify_script(token) == Script::Latin)
        {
            lanes.add(
                LaneKind::CrossScript,
                Transliterator::new(locale).transliterate(query),
                LaneReason::Transform,
            );
        }
        if let Some(synonyms) = self.synonyms {
            for form in [
                SynonymForm::Exact,
                SynonymForm::Folded,
                SynonymForm::Stemmed,
            ] {
                for alternative in synonyms.expand(query, form) {
                    if lanes.full() {
                        return;
                    }
                    lanes.add(LaneKind::Custom, alternative.clone(), LaneReason::Synonym);
                }
            }
        }
    }
}

struct Lanes<'a, 'b> {
    planner: &'a QueryPlanner<'b>,
    input: &'a str,
    matching: MatchPolicy,
    items: &'a mut Vec<QueryLane>,
}

impl Lanes<'_, '_> {
    fn full(&self) -> bool {
        self.items.len() >= self.planner.config.max_lanes
    }

    fn add(&mut self, kind: LaneKind, text: String, reason: LaneReason) {
        self.push(QueryLane {
            kind,
            text,
            weight: self.planner.config.weights.get(kind),
            matching: self.matching,
            reason,
        });
    }

    fn push(&mut self, lane: QueryLane) {
        if !self.full()
            && lane.weight > 0
            && !lane.text.trim().is_empty()
            && self.planner.fits(&lane.text)
            && !self
                .items
                .iter()
                .any(|item| item.text == lane.text && item.matching == lane.matching)
            && self
                .planner
                .guard
                .is_none_or(|guard| guard.allow_lane(self.input, &lane))
        {
            self.items.push(lane);
        }
    }
}
