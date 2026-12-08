// Russian Snowball. See NOTICE for the upstream license.
use alloc::borrow::Cow;

fn vowel(ch: char) -> bool {
    "аеиоуыэюя".contains(ch)
}

fn after_vowel(word: &str, start: usize) -> usize {
    word[start..]
        .char_indices()
        .find(|&(_, ch)| vowel(ch))
        .map_or(word.len(), |(i, ch)| start + i + ch.len_utf8())
}

fn after_consonant(word: &str, start: usize) -> usize {
    word[start..]
        .char_indices()
        .find(|&(_, ch)| !vowel(ch))
        .map_or(word.len(), |(i, ch)| start + i + ch.len_utf8())
}

fn longest(word: &str, endings: &[&str]) -> Option<usize> {
    endings
        .iter()
        .filter(|&&ending| word.ends_with(ending))
        .map(|ending| ending.len())
        .max()
}

fn strip<'a>(word: &'a str, unconditional: &[&str], after_a: &[&str]) -> Option<&'a str> {
    let direct = longest(word, unconditional);
    let conditional = longest(word, after_a);
    if conditional > direct {
        let prefix = &word[..word.len() - conditional?];
        return prefix.ends_with(['а', 'я']).then_some(prefix);
    }
    direct.map(|n| &word[..word.len() - n])
}

fn inflection(word: &str) -> &str {
    if let Some(stem) = strip(
        word,
        &["ив", "ивши", "ившись", "ыв", "ывши", "ывшись"],
        &["в", "вши", "вшись"],
    ) {
        return stem;
    }

    let word = strip(word, &["ся", "сь"], &[]).unwrap_or(word);
    if let Some(stem) = strip(
        word,
        &[
            "ее", "ие", "ые", "ое", "ими", "ыми", "ей", "ий", "ый", "ой", "ем", "им", "ым", "ом",
            "его", "ого", "ему", "ому", "их", "ых", "ую", "юю", "ая", "яя", "ою", "ею",
        ],
        &[],
    ) {
        return strip(stem, &["ивш", "ывш", "ующ"], &["ем", "нн", "вш", "ющ", "щ"]).unwrap_or(stem);
    }

    strip(
        word,
        &[
            "ила", "ыла", "ена", "ейте", "уйте", "ите", "или", "ыли", "ей", "уй", "ил", "ыл", "им",
            "ым", "ен", "ило", "ыло", "ено", "ят", "ует", "уют", "ит", "ыт", "ены", "ить", "ыть",
            "ишь", "ую", "ю",
        ],
        &[
            "ла", "на", "ете", "йте", "ли", "й", "л", "ем", "н", "ло", "но", "ет", "ют", "ны",
            "ть", "ешь", "нно",
        ],
    )
    .or_else(|| {
        strip(
            word,
            &[
                "а", "ев", "ов", "ие", "ье", "е", "иями", "ями", "ами", "еи", "ии", "и", "ией",
                "ей", "ой", "ий", "й", "иям", "ям", "ием", "ем", "ам", "ом", "о", "у", "ах", "иях",
                "ях", "ы", "ь", "ию", "ью", "ю", "ия", "ья", "я",
            ],
            &[],
        )
    })
    .unwrap_or(word)
}

fn stem_end(word: &str) -> usize {
    let rv = after_vowel(word, 0);
    let r1 = after_consonant(word, rv);
    let r2 = after_consonant(word, after_vowel(word, r1));
    let tail = inflection(&word[rv..]);
    let mut tail = tail.strip_suffix('и').unwrap_or(tail);
    if let Some(prefix) = tail
        .strip_suffix("ость")
        .or_else(|| tail.strip_suffix("ост"))
        .filter(|prefix| rv + prefix.len() >= r2)
    {
        tail = prefix;
    }
    tail = if let Some(prefix) = tail
        .strip_suffix("ейше")
        .or_else(|| tail.strip_suffix("ейш"))
    {
        prefix
            .strip_suffix("нн")
            .map_or(prefix, |_| &prefix[..prefix.len() - 'н'.len_utf8()])
    } else if let Some(prefix) = tail.strip_suffix("нн") {
        &tail[..prefix.len() + 'н'.len_utf8()]
    } else {
        tail.strip_suffix('ь').unwrap_or(tail)
    };
    rv + tail.len()
}

pub(super) fn stem(word: &str) -> Cow<'_, str> {
    if word.contains('ё') {
        let mut normalized = word.replace('ё', "е");
        normalized.truncate(stem_end(&normalized));
        Cow::Owned(normalized)
    } else {
        Cow::Borrowed(&word[..stem_end(word)])
    }
}
