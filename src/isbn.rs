//! Checksum validation and canonical ISBN-13 conversion.
use alloc::string::String;
use core::{fmt, str::FromStr};

use thiserror::Error;

/// A validated 13-digit Bookland identifier.
#[derive(Clone, Debug, Eq, Hash, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(try_from = "String"))]
pub struct Isbn(String);

impl Isbn {
    /// Returns the canonical 13 ASCII digits.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Returns the corresponding ISBN-10 for a 978 identifier.
    #[must_use]
    pub fn isbn10(&self) -> Option<String> {
        let body = self.0.strip_prefix("978")?.get(..9)?;
        let mut isbn = String::with_capacity(10);
        isbn.push_str(body);
        isbn.push(match check10(body.bytes().map(|byte| byte - b'0')) {
            10 => 'X',
            digit => char::from(b'0' + digit),
        });
        Some(isbn)
    }
}

impl fmt::Display for Isbn {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

impl FromStr for Isbn {
    type Err = IsbnError;

    fn from_str(input: &str) -> Result<Self, Self::Err> {
        parse_isbn(input)
    }
}

impl TryFrom<String> for Isbn {
    type Error = IsbnError;

    fn try_from(input: String) -> Result<Self, Self::Error> {
        parse_isbn(&input)
    }
}

/// Reasons an ISBN cannot be parsed.
#[derive(Clone, Copy, Debug, Eq, Error, Hash, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum IsbnError {
    /// The input contains an unsupported character or a misplaced X.
    #[error("invalid character in ISBN")]
    InvalidCharacter,
    /// The digit count is invalid or disagrees with the ISBN label.
    #[error("expected 10 or 13 digits matching the ISBN label")]
    InvalidLength,
    /// A 13-digit number has a prefix outside Bookland.
    #[error("ISBN-13 must begin with 978 or 979")]
    InvalidPrefix,
    /// The final digit fails the ISBN checksum.
    #[error("invalid ISBN check digit")]
    InvalidChecksum,
}

/// Parses an ISBN-10 or ISBN-13 and returns its canonical ISBN-13.
///
/// Accepts case-insensitive ISBN, ISBN-10, and ISBN-13 labels and ignores
/// whitespace and hyphen variants around the digits.
///
/// # Errors
///
/// Returns an [IsbnError] for a malformed identifier or incorrect checksum.
pub fn parse_isbn(input: &str) -> Result<Isbn, IsbnError> {
    let (input, expected) = strip_label(input.trim_start());
    let mut digits = [0; 13];
    let mut count = 0;
    for character in input.chars() {
        let digit = match character {
            '0'..='9' => character as u8 - b'0',
            'X' | 'x' if count == 9 => 10,
            '-' | '\u{2010}'..='\u{2015}' => continue,
            character if character.is_whitespace() => continue,
            _ => return Err(IsbnError::InvalidCharacter),
        };
        *digits.get_mut(count).ok_or(IsbnError::InvalidLength)? = digit;
        count += 1;
    }
    if expected.is_some_and(|length| count != length) {
        return Err(IsbnError::InvalidLength);
    }

    match count {
        10 => {
            if check10(digits[..9].iter().copied()) != digits[9] {
                return Err(IsbnError::InvalidChecksum);
            }
            digits.copy_within(..9, 3);
            digits[..3].copy_from_slice(&[9, 7, 8]);
            digits[12] = check13(&digits[..12]);
        }
        13 => {
            if digits.contains(&10) {
                return Err(IsbnError::InvalidCharacter);
            }
            if !matches!(digits[..3], [9, 7, 8 | 9]) {
                return Err(IsbnError::InvalidPrefix);
            }
            if check13(&digits[..12]) != digits[12] {
                return Err(IsbnError::InvalidChecksum);
            }
        }
        _ => return Err(IsbnError::InvalidLength),
    }

    Ok(Isbn(
        digits
            .into_iter()
            .map(|digit| char::from(b'0' + digit))
            .collect(),
    ))
}

fn strip_label(input: &str) -> (&str, Option<usize>) {
    for (label, length) in [("ISBN-10", Some(10)), ("ISBN-13", Some(13)), ("ISBN", None)] {
        if input
            .get(..label.len())
            .is_some_and(|prefix| prefix.eq_ignore_ascii_case(label))
        {
            let rest = input[label.len()..].trim_start();
            return (rest.strip_prefix(':').unwrap_or(rest), length);
        }
    }
    (input, None)
}

fn check10(digits: impl Iterator<Item = u8>) -> u8 {
    let sum: u16 = (2..=10)
        .rev()
        .zip(digits)
        .map(|(factor, digit)| factor * u16::from(digit))
        .sum();
    ((11 - sum % 11) % 11) as u8
}

fn check13(digits: &[u8]) -> u8 {
    let sum: u16 = [1, 3]
        .into_iter()
        .cycle()
        .zip(digits)
        .map(|(factor, digit)| factor * u16::from(*digit))
        .sum();
    ((10 - sum % 10) % 10) as u8
}

/// Returns only the canonical digits, or None for an invalid ISBN.
#[must_use]
pub fn normalize_isbn(input: &str) -> Option<String> {
    parse_isbn(input).ok().map(|isbn| isbn.0)
}

/// Recognizes a query consisting entirely of one ISBN and its optional label.
#[must_use]
pub fn extract_isbn_query(input: &str) -> Option<Isbn> {
    parse_isbn(input).ok()
}
