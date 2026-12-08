//! Word stemmers for English, Russian, and Kazakh.
use alloc::borrow::Cow;

mod english;
mod kazakh;
mod russian;

/// Maps one normalized word to its search stem.
pub trait Stemmer {
    /// Returns the stem of a lowercase word. Prepare text with NFC normalization first.
    fn stem<'a>(&self, word: &'a str) -> Cow<'a, str>;
}

/// The built-in word stemming algorithms.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum BuiltInStemmer {
    /// Snowball English (Porter2).
    EnglishPorter2,
    /// Snowball Russian.
    RussianSnowball,
    /// Rule-based Kazakh nominal inflection stripping.
    KazakhNominal,
}

impl Stemmer for BuiltInStemmer {
    fn stem<'a>(&self, word: &'a str) -> Cow<'a, str> {
        match self {
            Self::EnglishPorter2 => english::stem(word),
            Self::RussianSnowball => russian::stem(word),
            Self::KazakhNominal => kazakh::stem(word),
        }
    }
}
