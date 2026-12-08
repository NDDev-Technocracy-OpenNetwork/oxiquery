//! Meilisearch request payloads, canonical settings, and index compaction.
use core::{fmt, future::Future, str::FromStr};
use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::{
    index::SynonymExpander,
    plan::{QueryLane, QueryPlan},
    tokenize,
};

/// An index identifier of 1 to 400 ASCII letters, digits, hyphens, or underscores.
#[derive(Clone, Debug, Deserialize, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(try_from = "String")]
pub struct IndexUid(String);

impl IndexUid {
    /// Validates and stores the index name.
    ///
    /// # Errors
    ///
    /// Returns [MeilisearchError::InvalidIndexUid] for names outside the allowed format.
    pub fn new(uid: impl Into<String>) -> Result<Self, MeilisearchError> {
        Self::try_from(uid.into())
    }

    /// Returns the index name for use in request paths and payloads.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl TryFrom<String> for IndexUid {
    type Error = MeilisearchError;

    fn try_from(uid: String) -> Result<Self, Self::Error> {
        if (1..=400).contains(&uid.len())
            && uid
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
        {
            Ok(Self(uid))
        } else {
            Err(MeilisearchError::InvalidIndexUid)
        }
    }
}

impl FromStr for IndexUid {
    type Err = MeilisearchError;

    fn from_str(uid: &str) -> Result<Self, Self::Err> {
        Self::new(uid)
    }
}

impl AsRef<str> for IndexUid {
    fn as_ref(&self) -> &str {
        self.as_str()
    }
}

impl fmt::Display for IndexUid {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

/// Errors when preparing a Meilisearch request.
#[derive(Debug, Error)]
pub enum MeilisearchError {
    /// An index name violates the length or character rules.
    #[error("index UID must contain 1 to 400 ASCII letters, digits, hyphens, or underscores")]
    InvalidIndexUid,
    /// The request has no usable queries.
    #[error("federated search requires at least one nonempty query")]
    EmptyQuery,
    /// A ranking score threshold is nonfinite or outside the accepted range.
    #[error("ranking score threshold must be finite and between 0 and 1")]
    InvalidRankingScoreThreshold,
    /// The search payload could not be serialized.
    #[error("could not serialize federated search: {0}")]
    Serialization(#[source] serde_json::Error),
    /// The settings could not be serialized as canonical JSON.
    #[error("could not canonicalize index settings: {0}")]
    Canonicalization(#[source] serde_json::Error),
}

/// The search engine's policy for relaxing query matches.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum MatchingStrategy {
    /// Drop terms starting with the last one.
    Last,
    /// Require all terms.
    All,
    /// Drop highly frequent terms first.
    Frequency,
}

/// Pagination and facets for the merged result list.
#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FederationOptions {
    /// Number of merged hits to skip.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub offset: Option<u32>,
    /// Maximum number of merged hits to return.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub limit: Option<u32>,
    /// Facet fields to request from each index.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub facets_by_index: BTreeMap<IndexUid, Vec<String>>,
}

/// Caller-selected index and search options for a lane.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LaneQueryConfig {
    /// Index to search.
    pub index_uid: IndexUid,
    /// Restrict the search to these attributes when nonempty.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub attributes_to_search_on: Vec<String>,
    /// Meilisearch filter expression supplied by the caller.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub filter: Option<String>,
    /// Override the engine's default matching strategy.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub matching_strategy: Option<MatchingStrategy>,
    /// Include the ranking score in each hit.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub show_ranking_score: Option<bool>,
    /// Minimum ranking score for returned hits, from 0 to 1 inclusive.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ranking_score_threshold: Option<f64>,
}

impl LaneQueryConfig {
    /// Routes a lane to an index with the engine's default query options.
    #[must_use]
    pub fn new(index_uid: IndexUid) -> Self {
        Self {
            index_uid,
            attributes_to_search_on: Vec::new(),
            filter: None,
            matching_strategy: None,
            show_ranking_score: None,
            ranking_score_threshold: None,
        }
    }
}

/// Ranking options for one query in a federation.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct FederatedQueryOptions {
    /// Multiplicative ranking weight from the query lane.
    pub weight: u16,
}

/// One search in a federated multi-search request.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FederatedQuery {
    /// Search text.
    pub q: String,
    /// Index and query options, serialized beside the search text.
    #[serde(flatten)]
    pub config: LaneQueryConfig,
    /// Per-query federation options.
    pub federation_options: FederatedQueryOptions,
}

/// JSON body for POST /multi-search with federation enabled.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct FederatedSearchRequest {
    /// Pagination and facet selection for the merged results.
    pub federation: FederationOptions,
    /// Queries in query-plan order after routing and deduplication.
    pub queries: Vec<FederatedQuery>,
}

impl FederatedSearchRequest {
    /// Serializes the request for transport.
    ///
    /// # Errors
    ///
    /// Returns an error when a request has no queries, contains blank query text,
    /// sets an invalid ranking score threshold, or cannot be serialized.
    pub fn to_json(&self) -> Result<String, MeilisearchError> {
        if self.queries.is_empty() || self.queries.iter().any(|query| query.q.trim().is_empty()) {
            return Err(MeilisearchError::EmptyQuery);
        }
        if self.queries.iter().any(|query| {
            query
                .config
                .ranking_score_threshold
                .is_some_and(|threshold| {
                    !threshold.is_finite() || !(0.0..=1.0).contains(&threshold)
                })
        }) {
            return Err(MeilisearchError::InvalidRankingScoreThreshold);
        }
        serde_json::to_string(self).map_err(MeilisearchError::Serialization)
    }
}

/// Builds a federated request using caller-selected routes for the lanes.
pub struct FederatedSearch;

impl FederatedSearch {
    /// Routes nonblank, positive-weight lanes selected by the mapper.
    ///
    /// Duplicate index, text, and attribute combinations keep the options and
    /// weight of the heaviest lane. Ties keep the first lane. An empty result
    /// can be inspected through the returned request's queries.
    #[must_use]
    pub fn from_plan(
        plan: &QueryPlan,
        mapper: impl Fn(&QueryLane) -> Option<LaneQueryConfig>,
        federation: FederationOptions,
    ) -> FederatedSearchRequest {
        let mut queries: Vec<FederatedQuery> = Vec::new();
        for lane in &plan.lanes {
            if lane.text.trim().is_empty() || lane.weight == 0 {
                continue;
            }
            let Some(mut config) = mapper(lane) else {
                continue;
            };
            if config
                .filter
                .as_ref()
                .is_some_and(|filter| filter.trim().is_empty())
            {
                config.filter = None;
            }
            if let Some(query) = queries.iter_mut().find(|query| {
                query.q == lane.text
                    && query.config.index_uid == config.index_uid
                    && query.config.attributes_to_search_on == config.attributes_to_search_on
            }) {
                if lane.weight > query.federation_options.weight {
                    query.federation_options.weight = lane.weight;
                    query.config = config;
                }
            } else {
                queries.push(FederatedQuery {
                    q: lane.text.clone(),
                    config,
                    federation_options: FederatedQueryOptions {
                        weight: lane.weight,
                    },
                });
            }
        }
        FederatedSearchRequest {
            federation,
            queries,
        }
    }
}

/// Filterable field or pattern-based rule.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(untagged, rename_all_fields = "camelCase")]
pub enum FilterableAttribute {
    /// Exact field name using the engine's default capabilities.
    Field(String),
    /// Patterns with explicit facet and filter capabilities.
    Pattern {
        /// Field patterns to which the features apply.
        attribute_patterns: Vec<String>,
        /// Features enabled for matching attributes.
        features: FilterableFeatures,
    },
}

/// Capabilities for a granular filterable attribute rule.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FilterableFeatures {
    /// Allow facet search on matching attributes.
    pub facet_search: bool,
    /// Select the enabled filter operators.
    pub filter: FilterFeatures,
}

/// Operator groups allowed in filters on matching attributes.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct FilterFeatures {
    /// Allow equality operators.
    pub equality: bool,
    /// Allow comparison operators.
    pub comparison: bool,
}

/// Typo-tolerance updates for an index.
#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TypoTolerance {
    /// Enable or disable typo tolerance.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub enabled: Option<bool>,
    /// Minimum word lengths for one or two typos.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub min_word_size_for_typos: Option<MinWordSizeForTypos>,
    /// Disable typo tolerance on these words.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub disable_on_words: Option<Vec<String>>,
    /// Disable typo tolerance on these attributes.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub disable_on_attributes: Option<Vec<String>>,
    /// Disable typo tolerance on numbers.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub disable_on_numbers: Option<bool>,
}

/// Minimum word lengths that allow mistakes.
#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MinWordSizeForTypos {
    /// Minimum length for one typo.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub one_typo: Option<u8>,
    /// Minimum length for two typos.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub two_typos: Option<u8>,
}

/// Ordering for a facet's returned values.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum FacetValueOrder {
    /// Sort by value in alphabetical order.
    Alpha,
    /// Sort by descending count.
    Count,
}

/// Facet distribution settings.
#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Faceting {
    /// Maximum number of returned values per facet.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_values_per_facet: Option<u32>,
    /// Per-attribute ordering, with an optional wildcard default.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sort_facet_values_by: Option<BTreeMap<String, FacetValueOrder>>,
}

/// Limit on accessible search hits.
#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Pagination {
    /// Maximum number of hits a search can return across all pages.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_total_hits: Option<u32>,
}

/// Granularity of the proximity ranking rule.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ProximityPrecision {
    /// Compare distances between words.
    ByWord,
    /// Compare at the attribute level.
    ByAttribute,
}

/// How the engine handles prefix search.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum PrefixSearch {
    /// Build prefixes at indexing time.
    IndexingTime,
    /// Disable prefix search.
    Disabled,
}

/// Settings to send to PATCH /indexes/{indexUid}/settings.
///
/// Unset fields and an empty synonym map are omitted.
#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct IndexSettings {
    /// Attributes to search, in priority order.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub searchable_attributes: Option<Vec<String>>,
    /// Attributes to display in hits.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub displayed_attributes: Option<Vec<String>>,
    /// Fields or patterns available to filters and facets.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub filterable_attributes: Option<Vec<FilterableAttribute>>,
    /// Attributes available to sort rules.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sortable_attributes: Option<Vec<String>>,
    /// Ranking rules in priority order.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ranking_rules: Option<Vec<String>>,
    /// Words to ignore at search time.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stop_words: Option<Vec<String>>,
    /// Directed synonyms, keyed by source phrase.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub synonyms: BTreeMap<String, Vec<String>>,
    /// Typo-tolerance options.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub typo_tolerance: Option<TypoTolerance>,
    /// Facet distribution options.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub faceting: Option<Faceting>,
    /// Search-hit limit.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pagination: Option<Pagination>,
    /// Proximity ranking granularity.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub proximity_precision: Option<ProximityPrecision>,
    /// Enable or disable facet search.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub facet_search: Option<bool>,
    /// Prefix search mode.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub prefix_search: Option<PrefixSearch>,
    /// Search cutoff in milliseconds.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub search_cutoff_ms: Option<u64>,
}

impl IndexSettings {
    /// Replaces synonyms with the expander's exact directional registrations.
    ///
    /// Meilisearch supports up to three words per phrase. The expander's
    /// per-term limit still applies, and alternatives retain registration order.
    #[must_use]
    pub fn with_synonym_expander(mut self, expander: &SynonymExpander) -> Self {
        let supported = |phrase: &str| tokenize(phrase).take(4).count() <= 3;
        self.synonyms = expander
            .exact_entries()
            .filter(|(phrase, _)| supported(phrase))
            .filter_map(|(phrase, alternatives)| {
                let alternatives: Vec<_> = alternatives
                    .iter()
                    .filter(|text| supported(text))
                    .cloned()
                    .collect();
                (!alternatives.is_empty()).then(|| (phrase.to_owned(), alternatives))
            })
            .collect();
        self
    }

    /// Serializes the settings using RFC 8785 JSON Canonicalization Scheme.
    ///
    /// # Errors
    ///
    /// Returns [MeilisearchError::Canonicalization] if serialization fails.
    pub fn to_canonical_json(&self) -> Result<String, MeilisearchError> {
        serde_json_canonicalizer::to_string(self).map_err(MeilisearchError::Canonicalization)
    }
}

/// A compaction failure and any secondary fence-release failure.
#[derive(Debug, Eq, Error, PartialEq)]
pub enum CompactionError<E> {
    /// The candidate and live indexes have the same identifier.
    #[error("live and candidate index UIDs must be distinct")]
    SameIndexUid,
    /// A stage failed and there is no secondary failure.
    #[error("index compaction failed: {0}")]
    Failed(E),
    /// A stage failed and releasing the fence also failed.
    #[error("index compaction failed: {primary}; releasing the fence failed: {release}")]
    ReleaseFailed {
        /// Original stage error.
        primary: E,
        /// Fence release error.
        release: E,
    },
}

/// Coordinates a caller's candidate build and write-fenced index swap.
///
/// Use distinct live and candidate names. Each operation must await its
/// engine tasks before returning. The caller owns transport and index lifetime.
pub trait IndexCompaction: Sync {
    /// Error returned by an operation.
    type Error: Send;
    /// Result returned by a successful finish.
    type Report;

    /// Builds the candidate while writes to the live index continue.
    fn build_candidate(
        &self,
        live: &IndexUid,
        candidate: &IndexUid,
    ) -> impl Future<Output = Result<(), Self::Error>> + Send;

    /// Fences writes and applies the remaining changes to the candidate.
    fn fence_and_catch_up(
        &self,
        live: &IndexUid,
        candidate: &IndexUid,
    ) -> impl Future<Output = Result<(), Self::Error>> + Send;

    /// Swaps the caught-up candidate and the live index.
    fn swap_indexes(
        &self,
        live: &IndexUid,
        candidate: &IndexUid,
    ) -> impl Future<Output = Result<(), Self::Error>> + Send;

    /// Completes a successful swap, releases the fence, and reports the outcome.
    fn finish(
        &self,
        live: &IndexUid,
        candidate: &IndexUid,
    ) -> impl Future<Output = Result<Self::Report, Self::Error>> + Send;

    /// Releases a possibly acquired fence after a failure.
    ///
    /// This may run after a partial fence acquisition or after finish partially
    /// succeeded. Make release safe to repeat and leave both indexes available.
    fn release_fence(
        &self,
        live: &IndexUid,
    ) -> impl Future<Output = Result<(), Self::Error>> + Send;

    /// Builds, fences, swaps, and finishes in that order.
    ///
    /// # Errors
    ///
    /// Returns [CompactionError::SameIndexUid] before any operation if the two
    /// identifiers match. Otherwise, a failure returns the stage error.
    /// Once fencing has started, an error first
    /// triggers fence release and both errors are returned if release fails.
    /// Drive the future to completion so this cleanup can run.
    fn compact(
        &self,
        live: &IndexUid,
        candidate: &IndexUid,
    ) -> impl Future<Output = Result<Self::Report, CompactionError<Self::Error>>> + Send {
        async move {
            if live == candidate {
                return Err(CompactionError::SameIndexUid);
            }
            self.build_candidate(live, candidate)
                .await
                .map_err(CompactionError::Failed)?;
            let primary = match (async {
                self.fence_and_catch_up(live, candidate).await?;
                self.swap_indexes(live, candidate).await?;
                self.finish(live, candidate).await
            })
            .await
            {
                Ok(report) => return Ok(report),
                Err(error) => error,
            };
            match self.release_fence(live).await {
                Ok(()) => Err(CompactionError::Failed(primary)),
                Err(release) => Err(CompactionError::ReleaseFailed { primary, release }),
            }
        }
    }
}
