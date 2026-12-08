//! Locale-aware expansion from Latin text to Cyrillic.
use alloc::string::String;

use crate::{layout::protected_token, normalize, text::is_latin};

/// Built-in transliteration and morphology locales.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum Locale {
    /// English.
    English,
    /// Russian.
    Russian,
    /// Kazakh.
    Kazakh,
}

/// A lower-case Latin source sequence and its Cyrillic replacement.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Rule<'a> {
    /// A sequence of one or more normalized Latin letters.
    pub latin: &'a str,
    /// The replacement to emit.
    pub cyrillic: &'a str,
}

const DIGRAPHS: &[(&str, &str)] = &[
    ("shch", "щ"),
    ("zh", "ж"),
    ("kh", "х"),
    ("ch", "ч"),
    ("sh", "ш"),
    ("ts", "ц"),
    ("yu", "ю"),
    ("ya", "я"),
    ("yo", "ё"),
];

/// A locale plus optional caller-supplied transliteration rules.
#[derive(Clone, Copy, Debug)]
pub struct Transliterator<'a> {
    locale: Locale,
    rules: &'a [Rule<'a>],
}

impl<'a> Transliterator<'a> {
    /// Creates a transliterator using the built-in table.
    #[must_use]
    pub const fn new(locale: Locale) -> Self {
        Self { locale, rules: &[] }
    }

    /// Adds rules that override an equally long built-in match.
    /// The longest source match wins, and ties between custom rules use slice order.
    #[must_use]
    pub const fn with_rules(mut self, rules: &'a [Rule<'a>]) -> Self {
        self.rules = rules;
        self
    }

    /// Expands Latin text to Cyrillic, keeping protected tokens and whitespace.
    /// The result is normalized to NFC and converted letters are lower-case.
    #[must_use]
    pub fn transliterate(self, input: &str) -> String {
        let mut output = String::with_capacity(input.len());
        for part in input.split_inclusive(char::is_whitespace) {
            let token = part.trim_end_matches(char::is_whitespace);
            if protected_token(token) {
                output.push_str(token);
            } else {
                let normalized = normalize(token);
                let mut lower = String::with_capacity(normalized.len());
                for ch in normalized.chars() {
                    if self.locale == Locale::Kazakh && ch == 'I' {
                        lower.push('ı');
                    } else if ch == 'İ' {
                        lower.push('i');
                    } else if is_latin(ch) {
                        lower.extend(ch.to_lowercase());
                    } else {
                        lower.push(ch);
                    }
                }
                let mut remaining = lower.as_str();
                let mut last = None;
                while let Some(ch) = remaining.chars().next() {
                    let rest = &remaining[ch.len_utf8()..];
                    let custom = self
                        .rules
                        .iter()
                        .filter(|rule| !rule.latin.is_empty() && remaining.starts_with(rule.latin))
                        .fold(None::<&Rule<'_>>, |best, rule| {
                            if best.is_none_or(|best| rule.latin.len() > best.latin.len()) {
                                Some(rule)
                            } else {
                                best
                            }
                        });
                    let builtin = DIGRAPHS
                        .iter()
                        .find(|(latin, _)| remaining.starts_with(latin))
                        .filter(|_| self.locale != Locale::English);
                    if let Some(rule) = custom.filter(|rule| {
                        builtin.is_none_or(|(latin, _)| rule.latin.len() >= latin.len())
                    }) {
                        output.push_str(rule.cyrillic);
                        remaining = &remaining[rule.latin.len()..];
                        last = rule.latin.chars().next_back();
                    } else if let Some(&(latin, cyrillic)) = builtin {
                        output.push_str(cyrillic);
                        remaining = &remaining[latin.len()..];
                        last = latin.chars().next_back();
                    } else {
                        let final_i = ch == 'i'
                            && last.is_some_and(|last| "aeouyäöūü".contains(last))
                            && !rest.starts_with(is_latin);
                        output.push(single(ch, self.locale, final_i));
                        remaining = rest;
                        last = Some(ch);
                    }
                }
            }
            output.push_str(&part[token.len()..]);
        }
        output
    }
}

fn single(ch: char, locale: Locale, final_i: bool) -> char {
    if locale == Locale::English {
        return ch;
    }
    if locale == Locale::Kazakh {
        match ch {
            'ä' => return 'ә',
            'ğ' => return 'ғ',
            'ñ' | 'ŋ' => return 'ң',
            'ö' => return 'ө',
            'ū' => return 'ұ',
            'ü' => return 'ү',
            'ş' => return 'ш',
            'ı' => return 'і',
            'q' => return 'қ',
            'h' => return 'һ',
            'w' => return 'у',
            _ => {}
        }
    }
    match ch {
        'a' => 'а',
        'b' => 'б',
        'c' => 'ц',
        'd' => 'д',
        'e' => 'е',
        'f' => 'ф',
        'g' => 'г',
        'h' => 'х',
        'i' if final_i => 'й',
        'i' => 'и',
        'j' => 'ж',
        'k' | 'q' => 'к',
        'l' => 'л',
        'm' => 'м',
        'n' => 'н',
        'o' => 'о',
        'p' => 'п',
        'r' => 'р',
        's' => 'с',
        't' => 'т',
        'u' => 'у',
        'v' | 'w' => 'в',
        'y' => 'ы',
        'z' => 'з',
        _ => ch,
    }
}
