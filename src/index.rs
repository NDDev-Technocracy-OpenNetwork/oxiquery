//! Compact index projections and directional search synonyms.
use alloc::{
    collections::{BTreeMap, BTreeSet},
    string::String,
    vec::Vec,
};

use crate::{
    Script, classify_script, fold, normalize,
    stem::{BuiltInStemmer, Stemmer},
    text::{has_kazakh_letters, lowercase},
    tokenize,
    translit::Locale,
};

/// Selects the index fields to materialize.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum Projection {
    /// Emit folded words and their distinct stems in input order.
    Positional,
    /// Emit only unique changes, in lexical order, for long fields.
    Differing,
    /// Generate both fields.
    Both,
}

/// The folded and stemmed projections of an input field.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct IndexTerms {
    /// A folded term followed by its stem when they differ, in input token order.
    pub positional: Vec<String>,
    /// Unique projected terms that differ from their NFC lowercase input token.
    pub differing: Vec<String>,
}

impl IndexTerms {
    /// Builds the selected index projection using optional morphology locale context.
    #[must_use]
    pub fn project(text: &str, locale: Option<Locale>, projection: Projection) -> Self {
        let mut positional = Vec::new();
        let mut differing = BTreeSet::new();
        for token in tokenize(text) {
            let exact = lowercase(token);
            let folded = fold(&exact);
            let stemmed = stemmed_variant(&exact, &folded, locale);
            for term in core::iter::once(folded).chain(stemmed) {
                if projection == Projection::Differing {
                    if term != exact {
                        differing.insert(term);
                    }
                } else {
                    if projection == Projection::Both && term != exact {
                        differing.insert(term.clone());
                    }
                    positional.push(term);
                }
            }
        }
        Self {
            positional,
            differing: differing.into_iter().collect(),
        }
    }
}

pub(crate) fn morphology(lower: &str, locale: Option<Locale>) -> String {
    let folded = fold(lower);
    stemmed_variant(lower, &folded, locale).unwrap_or(folded)
}

fn stemmed_variant(lower: &str, folded: &str, locale: Option<Locale>) -> Option<String> {
    if lower.chars().any(char::is_numeric) {
        return None;
    }
    let cyrillic_stem = match classify_script(lower) {
        Script::Latin => {
            let stem = BuiltInStemmer::EnglishPorter2.stem(folded);
            return (stem != folded).then(|| stem.into_owned());
        }
        Script::Cyrillic if locale == Some(Locale::Kazakh) || has_kazakh_letters(lower) => {
            BuiltInStemmer::KazakhNominal.stem(lower)
        }
        Script::Cyrillic => BuiltInStemmer::RussianSnowball.stem(lower),
        _ => return None,
    };
    if cyrillic_stem == lower {
        return None;
    }
    let stem = fold(&cyrillic_stem);
    (stem != folded).then_some(stem)
}

/// Normalization used to look up a synonym.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum SynonymForm {
    /// NFC with normalized whitespace.
    Exact,
    /// Folded words.
    Folded,
    /// Folded and stemmed words.
    Stemmed,
}

/// Direction of a synonym registration.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum SynonymDirection {
    /// Expand from the first phrase to the second phrase.
    Forward,
    /// Expand in both directions.
    Both,
}

/// Limits for one-hop synonym expansion.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct SynonymLimits {
    /// Maximum number of alternative phrases returned per lookup.
    pub per_term: usize,
    /// Maximum token count for each registered phrase or lookup.
    pub words: usize,
}

impl Default for SynonymLimits {
    fn default() -> Self {
        Self {
            per_term: 8,
            words: 4,
        }
    }
}

/// A one-hop synonym lookup that preserves the registration order of alternatives.
#[derive(Clone, Debug, Default)]
pub struct SynonymExpander {
    locale: Option<Locale>,
    limits: SynonymLimits,
    exact: BTreeMap<String, Vec<String>>,
    folded: BTreeMap<String, Vec<String>>,
    stemmed: BTreeMap<String, Vec<String>>,
}

impl SynonymExpander {
    /// Creates an empty expander.
    #[must_use]
    pub fn new(locale: Option<Locale>, limits: SynonymLimits) -> Self {
        Self {
            locale,
            limits,
            ..Self::default()
        }
    }

    fn exact(phrase: &str) -> String {
        normalize(&phrase.split_whitespace().collect::<Vec<_>>().join(" "))
    }

    fn words(phrase: &str, transform: impl FnMut(&str) -> String) -> String {
        tokenize(phrase)
            .map(transform)
            .collect::<Vec<_>>()
            .join(" ")
    }

    fn valid(&self, phrase: &str) -> bool {
        let words = tokenize(phrase)
            .take(self.limits.words.saturating_add(1))
            .count();
        words > 0 && words <= self.limits.words
    }

    /// Registers a pair in all three lookup forms.
    /// Returns false if either phrase exceeds the word limit or has no words.
    pub fn register(&mut self, from: &str, to: &str, direction: SynonymDirection) -> bool {
        if !self.valid(from) || !self.valid(to) {
            return false;
        }
        self.insert(from, to);
        if direction == SynonymDirection::Both {
            self.insert(to, from);
        }
        true
    }

    fn insert(&mut self, from: &str, to: &str) {
        let locale = self.locale;
        let target = Self::exact(to);
        let keys = [
            (&mut self.exact, Self::exact(from), Self::exact(to)),
            (
                &mut self.folded,
                Self::words(from, fold),
                Self::words(to, fold),
            ),
            (
                &mut self.stemmed,
                Self::words(from, |word| morphology(&lowercase(word), locale)),
                Self::words(to, |word| morphology(&lowercase(word), locale)),
            ),
        ];
        for (entries, key, target_key) in keys {
            if key == target_key {
                continue;
            }
            let alternatives = entries.entry(key).or_default();
            if alternatives.len() < self.limits.per_term && !alternatives.contains(&target) {
                alternatives.push(target.clone());
            }
        }
    }

    #[cfg(feature = "meilisearch")]
    pub(crate) fn exact_entries(&self) -> impl Iterator<Item = (&str, &[String])> {
        self.exact
            .iter()
            .map(|(phrase, alternatives)| (phrase.as_str(), alternatives.as_slice()))
    }

    /// Looks up alternatives for one phrase in the selected form.
    #[must_use]
    pub fn expand(&self, phrase: &str, form: SynonymForm) -> &[String] {
        if !self.valid(phrase) {
            return &[];
        }
        let alternatives = match form {
            SynonymForm::Exact => self.exact.get(&Self::exact(phrase)),
            SynonymForm::Folded => self.folded.get(&Self::words(phrase, fold)),
            SynonymForm::Stemmed => self.stemmed.get(&Self::words(phrase, |word| {
                morphology(&lowercase(word), self.locale)
            })),
        };
        alternatives.map_or(&[], Vec::as_slice)
    }
}
