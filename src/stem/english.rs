// English Snowball (Porter2). See NOTICE for the upstream license.
use alloc::{borrow::Cow, string::String};

fn vowel(ch: u8) -> bool {
    b"aeiouy".contains(&ch)
}

fn region(word: &str, start: usize) -> usize {
    word.as_bytes()[start..]
        .windows(2)
        .position(|pair| vowel(pair[0]) && !vowel(pair[1]))
        .map_or(word.len(), |i| start + i + 2)
}

fn short_syllable(word: &[u8]) -> bool {
    match word {
        [first, last] => vowel(*first) && !vowel(*last),
        [.., first, middle, last] => {
            word.ends_with(b"past")
                || !vowel(*first) && vowel(*middle) && !vowel(*last) && !b"wxY".contains(last)
        }
        _ => false,
    }
}

fn longest<'a>(word: &str, endings: &'a [&str]) -> Option<&'a str> {
    endings
        .iter()
        .copied()
        .filter(|ending| word.ends_with(ending))
        .max_by_key(|ending| ending.len())
}

fn step_1a(word: &mut String) {
    if let Some(ending) = longest(word, &["'s'", "'s", "'"]) {
        word.truncate(word.len() - ending.len());
    }
    if let Some(ending) = longest(word, &["sses", "ied", "ies", "us", "ss", "s"]) {
        let start = word.len() - ending.len();
        match ending {
            "sses" => word.truncate(word.len() - 2),
            "ied" | "ies" => word.truncate(word.len() - if start > 1 { 2 } else { 1 }),
            "s" if word.as_bytes()[..start.saturating_sub(1)]
                .iter()
                .copied()
                .any(vowel) =>
            {
                word.truncate(start);
            }
            _ => {}
        }
    }
}

fn step_1b(word: &mut String, r1: usize) {
    let Some(ending) = longest(word, &["eedly", "eed", "ingly", "edly", "ing", "ed"]) else {
        return;
    };
    let start = word.len() - ending.len();
    let prefix = &word[..start];
    if matches!(ending, "eed" | "eedly") {
        if start >= r1 && !matches!(prefix, "proc" | "exc" | "succ") {
            word.truncate(start + 2);
        }
        return;
    }
    if ending == "ing" {
        if matches!(prefix, "inn" | "out" | "cann" | "herr" | "earr" | "even") {
            return;
        }
        if let [first, b'y' | b'Y'] = prefix.as_bytes() {
            // The exceptional Snowball suffix is lowercase y.
            if !vowel(*first) && prefix.ends_with('y') {
                word.truncate(1);
                word.push_str("ie");
                return;
            }
        }
    }

    if !prefix.bytes().any(vowel) {
        return;
    }
    word.truncate(start);
    if word.ends_with("at")
        || word.ends_with("bl")
        || word.ends_with("iz")
        || start == r1 && short_syllable(word.as_bytes())
    {
        word.push('e');
    } else if let [.., left, right] = word.as_bytes()
        && left == right
        && b"bdfgmnprt".contains(right)
        && !matches!(word.as_bytes(), [b'a' | b'e' | b'o', _, _])
    {
        word.pop();
    }
}

fn step_2(word: &mut String, r1: usize) {
    const RULES: &[(&str, &str)] = &[
        ("tional", "tion"),
        ("enci", "ence"),
        ("anci", "ance"),
        ("abli", "able"),
        ("entli", "ent"),
        ("izer", "ize"),
        ("ization", "ize"),
        ("ational", "ate"),
        ("ation", "ate"),
        ("ator", "ate"),
        ("alism", "al"),
        ("aliti", "al"),
        ("alli", "al"),
        ("fulness", "ful"),
        ("ousli", "ous"),
        ("ousness", "ous"),
        ("iveness", "ive"),
        ("iviti", "ive"),
        ("biliti", "ble"),
        ("bli", "ble"),
        ("ogist", "og"),
        ("ogi", "og"),
        ("fulli", "ful"),
        ("lessli", "less"),
        ("li", ""),
    ];
    let Some(&(ending, output)) = RULES
        .iter()
        .filter(|(ending, _)| word.ends_with(ending))
        .max_by_key(|(ending, _)| ending.len())
    else {
        return;
    };
    let start = word.len() - ending.len();
    let prefix = &word[..start];
    if start >= r1
        && (ending != "ogi" || prefix.ends_with('l'))
        && (ending != "li" || prefix.ends_with(|ch| "cdeghkmnrt".contains(ch)))
    {
        word.truncate(start);
        word.push_str(output);
    }
}

fn step_3(word: &mut String, r1: usize, r2: usize) {
    const RULES: &[(&str, &str)] = &[
        ("tional", "tion"),
        ("ational", "ate"),
        ("alize", "al"),
        ("icate", "ic"),
        ("iciti", "ic"),
        ("ical", "ic"),
        ("ful", ""),
        ("ness", ""),
        ("ative", ""),
    ];
    if let Some(&(ending, output)) = RULES
        .iter()
        .filter(|(ending, _)| word.ends_with(ending))
        .max_by_key(|(ending, _)| ending.len())
    {
        let start = word.len() - ending.len();
        if start >= r1 && (ending != "ative" || start >= r2) {
            word.truncate(start);
            word.push_str(output);
        }
    }
}

fn step_4(word: &mut String, r2: usize) {
    if let Some(ending) = longest(
        word,
        &[
            "al", "ance", "ence", "er", "ic", "able", "ible", "ant", "ement", "ment", "ent", "ism",
            "ate", "iti", "ous", "ive", "ize", "ion",
        ],
    ) {
        let start = word.len() - ending.len();
        if start >= r2 && (ending != "ion" || word[..start].ends_with(['s', 't'])) {
            word.truncate(start);
        }
    }
}

pub(super) fn stem(input: &str) -> Cow<'_, str> {
    let exception = match input {
        "skis" => "ski",
        "skies" => "sky",
        "idly" => "idl",
        "gently" => "gentl",
        "ugly" => "ugli",
        "early" => "earli",
        "only" => "onli",
        "singly" => "singl",
        "sky" | "news" | "howe" | "atlas" | "cosmos" | "bias" | "andes" => input,
        _ => "",
    };
    if !exception.is_empty() {
        return Cow::Borrowed(exception);
    }
    if input.len() < 3
        || !input
            .bytes()
            .all(|ch| ch.is_ascii_lowercase() || ch == b'\'')
    {
        return Cow::Borrowed(input);
    }
    let input_word = input.strip_prefix('\'').unwrap_or(input);
    let mut word = String::with_capacity(input.len());
    let mut previous_vowel = true;
    for ch in input_word.bytes() {
        let marked = if ch == b'y' && previous_vowel {
            b'Y'
        } else {
            ch
        };
        word.push(char::from(marked));
        previous_vowel = vowel(marked);
    }
    let r1 = [
        "gener", "commun", "arsen", "past", "univers", "later", "emerg", "organ", "inter",
    ]
    .iter()
    .find(|&&prefix| word.starts_with(prefix))
    .map_or_else(|| region(&word, 0), |prefix| prefix.len());
    let r2 = region(&word, r1);

    step_1a(&mut word);
    step_1b(&mut word, r1);
    if let [_, .., before, b'y' | b'Y'] = word.as_bytes()
        && !vowel(*before)
    {
        word.pop();
        word.push('i');
    }
    step_2(&mut word, r1);
    step_3(&mut word, r1, r2);
    step_4(&mut word, r2);
    if let Some(prefix) = word.strip_suffix('e') {
        let end = prefix.len();
        if end >= r2 || end >= r1 && !short_syllable(prefix.as_bytes()) {
            word.truncate(end);
        }
    } else if word.ends_with("ll") && word.len() > r2 {
        word.pop();
    }

    if word.contains('Y') {
        word = word.replace('Y', "y");
    }
    if word == input {
        Cow::Borrowed(input)
    } else {
        Cow::Owned(word)
    }
}
