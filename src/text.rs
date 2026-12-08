use alloc::string::String;

use unicode_normalization::{UnicodeNormalization, char::is_combining_mark};

/// The alphabetic scripts present in a string. Digits, marks, and punctuation do not vote.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum Script {
    /// Latin letters only.
    Latin,
    /// Cyrillic letters only.
    Cyrillic,
    /// Letters outside Latin and Cyrillic.
    Other,
    /// Letters from more than one recognized script category.
    Mixed,
    /// No alphabetic characters.
    None,
}

pub(crate) fn is_latin(ch: char) -> bool {
    ch.is_alphabetic()
        && matches!(ch,
            'A'..='Z' | 'a'..='z' | '\u{00c0}'..='\u{02af}' | '\u{1d00}'..='\u{1dbf}'
            | '\u{1e00}'..='\u{1eff}' | '\u{2c60}'..='\u{2c7f}' | '\u{a720}'..='\u{a7ff}'
            | '\u{ab30}'..='\u{ab6f}' | '\u{fb00}'..='\u{fb06}'
            | '\u{ff21}'..='\u{ff3a}' | '\u{ff41}'..='\u{ff5a}' | '\u{10780}'..='\u{107bf}'
            | '\u{1df00}'..='\u{1dfff}'
        )
}

fn is_cyrillic(ch: char) -> bool {
    ch.is_alphabetic()
        && matches!(ch,
            '\u{0400}'..='\u{052f}' | '\u{1c80}'..='\u{1c8f}' | '\u{2de0}'..='\u{2dff}'
            | '\u{a640}'..='\u{a69f}' | '\u{1e030}'..='\u{1e08f}'
        )
}

pub(crate) fn has_kazakh_letters(text: &str) -> bool {
    text.chars()
        .any(|ch| matches!(ch, 'ә' | 'ғ' | 'қ' | 'ң' | 'ө' | 'ұ' | 'ү' | 'һ' | 'і'))
}

/// Classifies the alphabetic characters in the input.
#[must_use]
pub fn classify_script(text: &str) -> Script {
    let mut script = Script::None;
    for ch in text
        .chars()
        .filter(|ch| ch.is_alphabetic() && !is_combining_mark(*ch))
    {
        let next = if is_latin(ch) {
            Script::Latin
        } else if is_cyrillic(ch) {
            Script::Cyrillic
        } else {
            Script::Other
        };
        if script != Script::None && script != next {
            return Script::Mixed;
        }
        script = next;
    }
    script
}

/// Returns NFC text without altering its case or spacing.
#[must_use]
pub fn normalize(text: &str) -> String {
    text.nfc().collect()
}

/// Lowercases and folds Latin diacritics and selected Cyrillic letters for search.
/// Combining marks attached to letters outside Latin are preserved.
#[must_use]
pub fn fold(text: &str) -> String {
    let mut result = String::with_capacity(text.len());
    let mut latin = false;
    for ch in text.nfc() {
        if is_combining_mark(ch) {
            if !latin {
                result.push(ch);
            }
            continue;
        }
        latin = is_latin(ch);
        if latin {
            for lower in ch.to_lowercase().nfd().filter(|ch| !is_combining_mark(*ch)) {
                push_folded(&mut result, lower);
            }
        } else {
            for lower in ch.to_lowercase() {
                push_folded(&mut result, lower);
            }
        }
    }
    result.nfc().collect()
}

fn push_folded(result: &mut String, lower: char) {
    match lower {
        'ё' | 'э' => result.push('е'),
        'ә' => result.push('а'),
        'ғ' => result.push('г'),
        'қ' => result.push('к'),
        'ң' => result.push('н'),
        'ө' => result.push('о'),
        'ұ' | 'ү' => result.push('у'),
        'һ' => result.push('х'),
        'і' => result.push('и'),
        'ß' => result.push_str("ss"),
        'æ' => result.push_str("ae"),
        'œ' => result.push_str("oe"),
        'ı' => result.push('i'),
        'ł' => result.push('l'),
        'đ' | 'ð' => result.push('d'),
        'ø' => result.push('o'),
        'ħ' => result.push('h'),
        'ŋ' => result.push('n'),
        'þ' => result.push_str("th"),
        'ﬀ' => result.push_str("ff"),
        'ﬁ' => result.push_str("fi"),
        'ﬂ' => result.push_str("fl"),
        'ﬃ' => result.push_str("ffi"),
        'ﬄ' => result.push_str("ffl"),
        'ﬅ' | 'ﬆ' => result.push_str("st"),
        _ => result.push(lower),
    }
}

/// Iterates over alphanumeric tokens, borrowing each slice from the input.
/// A combining mark can continue an existing token.
pub fn tokenize(text: &str) -> impl Iterator<Item = &str> {
    text.split(|ch: char| !ch.is_alphanumeric() && !is_combining_mark(ch))
        .map(|part| part.trim_start_matches(is_combining_mark))
        .filter(|part| !part.is_empty())
}

pub(crate) fn lowercase(text: &str) -> String {
    text.nfc().flat_map(char::to_lowercase).nfc().collect()
}
