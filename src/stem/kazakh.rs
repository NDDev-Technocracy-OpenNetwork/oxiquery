use alloc::{borrow::Cow, string::String};

// Nominals attach plural, possessive, and case suffixes in that order.
// See section 3.1 of https://slaviccenters.duke.edu/sites/slaviccenters.duke.edu/files/file-attachments/kazakh-grammar.pdf.
const ALPHABET: &str = "аәбвгғдеёжзийкқлмнңоөпрстуұүфхһцчшщъыіьэюя";
const VOWELS: &str = "аәеёиіоөуұүыэюя";
const HARD_FINALS: &str = "пфкқтсшщхһцчбвгд";
const NASALS: &str = "мнң";

#[derive(Clone, Copy)]
enum After {
    Any,
    Vowel,
    Consonant,
    Hard,
    Soft,
    VowelOrNasal,
    VoicedConsonant,
    Nasal,
    ThirdPossessive,
}

impl After {
    fn accepts(self, base: &str) -> bool {
        let Some(last) = base.chars().next_back() else {
            return false;
        };
        match self {
            Self::Any => true,
            Self::Vowel => VOWELS.contains(last),
            Self::Consonant => !VOWELS.contains(last),
            Self::Hard => HARD_FINALS.contains(last),
            Self::Soft => !HARD_FINALS.contains(last),
            Self::VowelOrNasal => VOWELS.contains(last) || NASALS.contains(last),
            Self::VoicedConsonant => {
                !HARD_FINALS.contains(last) && !VOWELS.contains(last) && !NASALS.contains(last)
            }
            Self::Nasal => NASALS.contains(last),
            Self::ThirdPossessive => possessive(base, true).is_some() && base.ends_with(['ы', 'і']),
        }
    }
}

fn back_vowel(base: &str) -> Option<bool> {
    base.chars().rev().find_map(|ch| {
        if "аоұыя".contains(ch) {
            Some(true)
        } else if "әеіөүэ".contains(ch) {
            Some(false)
        } else {
            None
        }
    })
}

fn root(base: &str) -> bool {
    base.chars().count() >= 3 && base.contains(|ch| VOWELS.contains(ch))
}

type Endings<'a> = &'a [(&'a str, &'a str, After)];

fn strip<'a>(word: &'a str, endings: Endings<'_>) -> Option<(&'a str, bool)> {
    endings
        .iter()
        .flat_map(|&(back, front, after)| [(back, Some(true), after), (front, Some(false), after)])
        .filter_map(|(suffix, harmony, after)| {
            let base = word.strip_suffix(suffix)?;
            if root(base)
                && after.accepts(base)
                && (back_vowel(base).is_none() || back_vowel(base) == harmony)
            {
                Some((base, suffix.starts_with(['ы', 'і'])))
            } else {
                None
            }
        })
        .min_by_key(|(base, _)| base.len())
}

fn plural(word: &str) -> Option<&str> {
    [
        ("лар", "лер", "аәеёиіоөуұүыэюярй", 3),
        ("дар", "дер", "зжлмнң", 3),
        ("тар", "тер", HARD_FINALS, 4),
    ]
    .iter()
    .find_map(|&(back, front, finals, min_len)| {
        strip(word, &[(back, front, After::Any)])
            .map(|(base, _)| base)
            .filter(|base| {
                base.ends_with(|ch| finals.contains(ch)) && base.chars().nth(min_len - 1).is_some()
            })
    })
}

fn possessive(word: &str, after_case: bool) -> Option<(&str, bool)> {
    use After::{Consonant, Vowel};
    strip(
        word,
        &[
            ("ымыз", "іміз", Consonant),
            ("ыңыз", "іңіз", Consonant),
            ("мыз", "міз", Vowel),
            ("ңыз", "ңіз", Vowel),
            ("ым", "ім", Consonant),
            ("ың", "ің", Consonant),
            ("сы", "сі", Vowel),
        ],
    )
    .or_else(|| {
        let suffix = word.chars().next_back()?;
        let base = word.strip_suffix(suffix)?;
        let voiced_final = base.ends_with(['б', 'г', 'ғ']) && matches!(suffix, 'ы' | 'і');
        if !root(base) || !(after_case || voiced_final || plural(base).is_some()) {
            return None;
        }
        match suffix {
            'м' | 'ң' if Vowel.accepts(base) => Some((base, false)),
            'ы' if Consonant.accepts(base) && back_vowel(base) != Some(false) => {
                Some((base, true))
            }
            'і' if Consonant.accepts(base) && back_vowel(base) != Some(true) => Some((base, true)),
            _ => None,
        }
    })
}

fn case(word: &str) -> Option<(&str, bool)> {
    use After::{Hard, Nasal, Soft, ThirdPossessive, VoicedConsonant, Vowel, VowelOrNasal};
    if let Some((base, _)) = strip(
        word,
        &[
            ("на", "не", ThirdPossessive),
            ("нда", "нде", ThirdPossessive),
            ("нан", "нен", ThirdPossessive),
        ],
    ) {
        return Some((base, true));
    }
    if let Some(base) = word
        .strip_suffix('н')
        .filter(|base| ThirdPossessive.accepts(base))
    {
        return Some((base, true));
    }
    if let Some(base) = word.strip_suffix(['а', 'е']) {
        let back = word.ends_with('а');
        if base.ends_with(['м', 'ң'])
            && back_vowel(base).is_none_or(|harmony| harmony == back)
            && possessive(base, true).is_some()
        {
            return Some((base, true));
        }
    }
    strip(
        word,
        &[
            ("ның", "нің", VowelOrNasal),
            ("дың", "дің", VoicedConsonant),
            ("тың", "тің", Hard),
            ("ға", "ге", Soft),
            ("қа", "ке", Hard),
            ("ны", "ні", Vowel),
            ("ды", "ді", Soft),
            ("ты", "ті", Hard),
            ("да", "де", Soft),
            ("та", "те", Hard),
            ("нан", "нен", Nasal),
            ("дан", "ден", Soft),
            ("тан", "тен", Hard),
        ],
    )
    .map(|(base, _)| base)
    .or_else(|| {
        [("мен", Soft), ("бен", VoicedConsonant), ("пен", Hard)]
            .into_iter()
            .find_map(|(ending, after)| {
                word.strip_suffix(ending)
                    .filter(|base| root(base) && after.accepts(base))
            })
    })
    .map(|base| (base, false))
}

pub(super) fn stem(word: &str) -> Cow<'_, str> {
    if !word.chars().all(|ch| ALPHABET.contains(ch)) {
        return Cow::Borrowed(word);
    }

    let (after_case, marked_possessive) = case(word).unwrap_or((word, false));
    if let Some(base) = plural(after_case) {
        return Cow::Borrowed(base);
    }
    let (base, restore_final) =
        possessive(after_case, marked_possessive).unwrap_or((after_case, false));
    let base = plural(base).unwrap_or(base);
    if restore_final && let Some(last) = base.chars().next_back() {
        let restored = match last {
            'б' => 'п',
            'г' => 'к',
            'ғ' => 'қ',
            _ => return Cow::Borrowed(base),
        };
        let mut result = String::from(&base[..base.len() - last.len_utf8()]);
        result.push(restored);
        return Cow::Owned(result);
    }
    Cow::Borrowed(base)
}
