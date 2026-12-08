//! Search candidates based on physical key positions and protected tokens.
use alloc::{string::String, vec::Vec};

use crate::{Script, classify_script};

mod tables;

pub use tables::{KAZAKH, KAZAKH_MAC, RUSSIAN, RUSSIAN_MAC, US_QWERTY};

/// A 47-key printable layout with unshifted and shifted layers in US position order.
///
/// Layers begin with the 13 keys from grave to equals. They then include the
/// 13 keys from Q to backslash, the 11 keys from A to apostrophe, and the
/// 10 keys from Z to slash. The space bar is invariant.
#[derive(Clone, Copy, Debug)]
pub struct KeyboardLayout<'a> {
    base: &'a str,
    shift: &'a str,
    script: Script,
}

impl<'a> KeyboardLayout<'a> {
    /// Creates a layout from aligned printable layers.
    ///
    /// # Errors
    ///
    /// Returns an error when a layer has the wrong length, contains whitespace
    /// or control characters, or uses an invalid script category.
    pub fn new(base: &'a str, shift: &'a str, script: Script) -> Result<Self, LayoutError> {
        if !matches!(script, Script::Latin | Script::Cyrillic | Script::Other) {
            return Err(LayoutError::InvalidScript);
        }
        for layer in [base, shift] {
            if layer.chars().count() != 47
                || layer
                    .chars()
                    .any(|ch| ch.is_control() || ch.is_whitespace())
            {
                return Err(LayoutError::InvalidLayer);
            }
        }
        Ok(Self {
            base,
            shift,
            script,
        })
    }

    /// Returns the script used to select candidate tokens.
    #[must_use]
    pub const fn script(self) -> Script {
        self.script
    }
}

/// Validation errors for custom keymaps and pair registrations.
#[derive(Debug, Eq, PartialEq, thiserror::Error)]
pub enum LayoutError {
    /// Each layer must contain exactly 47 printable non-space characters.
    #[error("expected 47 printable non-space characters per keyboard layer")]
    InvalidLayer,
    /// A layout must specify one alphabetic script.
    #[error("expected Latin, Cyrillic, or Other for the keyboard script")]
    InvalidScript,
    /// Pair IDs must be nonempty and unique in their registry.
    #[error("expected a nonempty and unique layout pair ID")]
    InvalidPairId,
}

/// Determines which number-row keys can participate in repair.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum NumberRowPolicy {
    /// Protect the physical digit, minus, and equals positions.
    Preserve,
    /// Permit those positions when the input character is a layout-specific letter.
    /// Digits and operator punctuation remain protected.
    Guarded,
}

/// The direction of a candidate relative to the registered pair.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum Direction {
    /// The first layout is the input and the second is the intended layout.
    Forward,
    /// The second layout is the input and the first is the intended layout.
    Reverse,
}

/// A proposed query with its source pair and token-level repair counts.
#[derive(Clone, Debug, Eq, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct LayoutCandidate {
    /// The repaired query. Protected tokens retain their original bytes.
    pub text: String,
    /// ID supplied when registering this pair.
    pub pair_id: String,
    /// The direction used for this candidate.
    pub direction: Direction,
    /// Number of whitespace-delimited tokens that changed.
    pub changed_tokens: usize,
    /// Number of whitespace-delimited tokens protected by the identifier guard.
    pub suppressed_tokens: usize,
}

/// Two keyboard layouts and the policy for repairing text between them.
#[derive(Clone, Copy, Debug)]
pub struct LayoutPair<'a> {
    id: &'a str,
    first: KeyboardLayout<'a>,
    second: KeyboardLayout<'a>,
    number_row: NumberRowPolicy,
}

impl<'a> LayoutPair<'a> {
    /// Describes a pair. Registration checks that the ID is unique.
    #[must_use]
    pub const fn new(
        id: &'a str,
        first: KeyboardLayout<'a>,
        second: KeyboardLayout<'a>,
        number_row: NumberRowPolicy,
    ) -> Self {
        Self {
            id,
            first,
            second,
            number_row,
        }
    }

    /// Returns the pair's ID.
    #[must_use]
    pub const fn id(self) -> &'a str {
        self.id
    }

    /// Proposes a candidate if at least one eligible token changes.
    /// Whitespace, numeric and digit-bearing tokens, email addresses and URLs are preserved.
    #[must_use]
    pub fn repair(self, query: &str, direction: Direction) -> Option<LayoutCandidate> {
        let (source, target) = match direction {
            Direction::Forward => (self.first, self.second),
            Direction::Reverse => (self.second, self.first),
        };
        let mut result = String::with_capacity(query.len());
        let mut changed_tokens = 0;
        let mut suppressed_tokens = 0;
        for part in query.split_inclusive(char::is_whitespace) {
            let token = part.trim_end_matches(char::is_whitespace);
            if protected_token(token) {
                result.push_str(token);
                suppressed_tokens += 1;
            } else if classify_script(token) == source.script {
                let mut changed = false;
                for ch in token.chars() {
                    let mapped = remap(ch, source, target, self.number_row);
                    changed |= ch != mapped;
                    result.push(mapped);
                }
                changed_tokens += usize::from(changed);
            } else {
                result.push_str(token);
            }
            result.push_str(&part[token.len()..]);
        }
        (changed_tokens > 0).then(|| LayoutCandidate {
            text: result,
            pair_id: self.id.into(),
            direction,
            changed_tokens,
            suppressed_tokens,
        })
    }
}

fn remap(
    ch: char,
    source: KeyboardLayout<'_>,
    target: KeyboardLayout<'_>,
    policy: NumberRowPolicy,
) -> char {
    let mut output = None;
    for (from, to) in [(source.base, target.base), (source.shift, target.shift)] {
        for (index, (input, candidate)) in from.chars().zip(to.chars()).enumerate() {
            if input != ch {
                continue;
            }
            let protected = (1..=12).contains(&index)
                && (policy == NumberRowPolicy::Preserve || !ch.is_alphabetic());
            let candidate = if protected { ch } else { candidate };
            if output.is_some_and(|previous| previous != candidate) {
                return ch;
            }
            output = Some(candidate);
        }
    }
    output.unwrap_or(ch)
}

pub(crate) fn protected_token(token: &str) -> bool {
    const SCHEMES: &[&str] = &["mailto", "data", "urn", "isbn", "tel", "ftp"];
    const COMMON_TLDS: &[&str] = &[
        "com",
        "org",
        "net",
        "io",
        "dev",
        "ai",
        "gov",
        "edu",
        "app",
        "co",
        "me",
        "info",
        "biz",
        "test",
        "example",
        "localhost",
        "kz",
        "ru",
        "uk",
        "de",
        "fr",
        "es",
        "it",
        "nl",
        "pl",
        "tr",
        "ua",
        "jp",
        "cn",
        "kr",
        "in",
        "au",
        "ca",
        "us",
        "eu",
        "gg",
        "tv",
    ];

    let unwrapped = token.trim_start_matches(|ch: char| !ch.is_alphanumeric());
    let has_scheme = unwrapped.split_once(':').is_some_and(|(scheme, _)| {
        SCHEMES
            .iter()
            .any(|known| scheme.eq_ignore_ascii_case(known))
    });
    let host = unwrapped
        .split(['/', '?', '#'])
        .next()
        .unwrap_or_default()
        .trim_end_matches(|ch: char| !ch.is_alphanumeric());
    let domain = host.rsplit_once('.').is_some_and(|(name, suffix)| {
        !name.is_empty()
            && name
                .chars()
                .all(|ch| ch.is_alphanumeric() || ".-".contains(ch))
            && (COMMON_TLDS
                .iter()
                .any(|tld| suffix.eq_ignore_ascii_case(tld))
                || suffix.chars().flat_map(char::to_lowercase).eq("рф".chars()))
    });

    token.chars().any(char::is_numeric)
        || token.contains('@')
        || token.contains("://")
        || host.eq_ignore_ascii_case("ISBN")
        || has_scheme
        || host
            .get(..4)
            .is_some_and(|prefix| prefix.eq_ignore_ascii_case("www."))
        || domain
}

/// An ordered collection of layout pairs.
#[derive(Clone, Debug)]
pub struct LayoutRegistry<'a> {
    pairs: Vec<LayoutPair<'a>>,
}

impl<'a> Default for LayoutRegistry<'a> {
    fn default() -> Self {
        Self {
            pairs: Vec::from([
                LayoutPair::new("us-ru", US_QWERTY, RUSSIAN, NumberRowPolicy::Preserve),
                LayoutPair::new("us-kk", US_QWERTY, KAZAKH, NumberRowPolicy::Guarded),
            ]),
        }
    }
}

impl<'a> LayoutRegistry<'a> {
    /// Creates an empty registry for explicit layout selection.
    #[must_use]
    pub const fn new() -> Self {
        Self { pairs: Vec::new() }
    }

    /// Appends a custom layout pair in candidate order.
    ///
    /// # Errors
    ///
    /// Returns an error when the ID is empty or already registered.
    pub fn register(&mut self, pair: LayoutPair<'a>) -> Result<(), LayoutError> {
        if pair.id.trim().is_empty() || self.pairs.iter().any(|other| other.id == pair.id) {
            return Err(LayoutError::InvalidPairId);
        }
        self.pairs.push(pair);
        Ok(())
    }

    /// Iterates over the registered pairs in insertion order.
    pub fn pairs(&self) -> impl Iterator<Item = LayoutPair<'a>> + '_ {
        self.pairs.iter().copied()
    }
}
