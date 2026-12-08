use oxiquery::{
    Script, classify_script, fold,
    index::{
        IndexTerms, Projection, SynonymDirection, SynonymExpander, SynonymForm, SynonymLimits,
    },
    layout::{
        Direction, KAZAKH, KAZAKH_MAC, KeyboardLayout, LayoutError, LayoutPair, LayoutRegistry,
        NumberRowPolicy, RUSSIAN, RUSSIAN_MAC, US_QWERTY,
    },
    normalize,
    plan::{
        LaneKind, LaneReason, MatchPolicy, PlanStatus, QueryGuard, QueryLane, QueryPlanner,
        QueryPlannerConfig,
    },
    stem::{BuiltInStemmer, Stemmer},
    tokenize,
    translit::{Locale, Rule, Transliterator},
};
use proptest::prelude::*;

#[test]
fn unicode_text_transforms() {
    assert_eq!(normalize("u\u{0308}"), "ü");
    assert_eq!(
        fold("Élite İstanbul ı Straße ǽ ǿ ﬁ ŁÓDŹ"),
        "elite istanbul i strasse ae o fi lodz"
    );
    assert_eq!(fold("ЁЭ Й ӘҒҚҢӨҰҮҺІ"), "ее й агкноуухи");
    assert_eq!(fold("Γάτα मछली"), "γάτα मछली");
    assert_eq!(classify_script("β3"), Script::Other);
    assert_eq!(classify_script("aβ"), Script::Mixed);
    assert_eq!(classify_script("ү3"), Script::Cyrillic);
    assert_eq!(classify_script("9 \u{345}"), Script::None);
    assert_eq!(
        tokenize("\u{301}a\u{308}-2026,山!\u{301}").collect::<Vec<_>>(),
        ["a\u{308}", "2026", "山"]
    );
}

#[test]
fn builtin_keyboard_repair_and_protected_tokens() {
    let pair = LayoutPair::new("kk", US_QWERTY, KAZAKH, NumberRowPolicy::Guarded);
    let candidate = pair.repair(
        "F,fq\t;jks 2026-12-08 2 978-1-2345-6789-7 ISBN user@host.dev https://x.test/?q=1 пример.рф data:text/plain,x",
        Direction::Forward,
    ).unwrap();
    assert_eq!(
        candidate.text,
        "Абай\tжолы 2026-12-08 2 978-1-2345-6789-7 ISBN user@host.dev https://x.test/?q=1 пример.рф data:text/plain,x"
    );
    assert_eq!(candidate.changed_tokens, 2);
    assert_eq!(candidate.suppressed_tokens, 8);
    assert_eq!(candidate.pair_id, "kk");
    assert_eq!(candidate.direction, Direction::Forward);
    assert_eq!(
        pair.repair("қаз 2026", Direction::Reverse).unwrap().text,
        "0fp 2026"
    );
    assert!(
        pair.repair("ISBN 0-306-40615-2", Direction::Forward)
            .is_none()
    );

    let ru = LayoutPair::new("ru", US_QWERTY, RUSSIAN, NumberRowPolicy::Preserve);
    let ru_mac = LayoutPair::new("ru-mac", US_QWERTY, RUSSIAN_MAC, NumberRowPolicy::Preserve);
    let kk_mac = LayoutPair::new("kk-mac", US_QWERTY, KAZAKH_MAC, NumberRowPolicy::Guarded);
    assert_eq!(
        ru.repair("Ghbdtn`", Direction::Forward).unwrap().text,
        "Приветё"
    );
    assert_eq!(
        ru_mac.repair("Ghbdtn\\", Direction::Forward).unwrap().text,
        "Приветё"
    );
    assert_eq!(
        kk_mac.repair("c\\p", Direction::Forward).unwrap().text,
        "сёз"
    );
    assert_eq!(
        pair.repair("c\\p", Direction::Forward).unwrap().text,
        "с\\з"
    );
}

#[test]
fn domain_and_scheme_guards_allow_keyboard_punctuation() {
    let pairs = [
        LayoutPair::new("ru", US_QWERTY, RUSSIAN, NumberRowPolicy::Preserve),
        LayoutPair::new("kk", US_QWERTY, KAZAKH, NumberRowPolicy::Guarded),
    ];
    for pair in pairs {
        for (input, expected) in [
            ("k.lb", "люди"),
            ("rk.xb", "ключи"),
            ("y.fyc", "нюанс"),
            ("gk.cs", "плюсы"),
            ("dm.uf", "вьюга"),
            ("gj:fh", "поЖар"),
            ("VJ:YJ", "МОЖНО"),
        ] {
            let candidate = pair
                .repair(input, Direction::Forward)
                .unwrap_or_else(|| panic!("{input}"));
            assert_eq!(candidate.text, expected);
        }
        let protected = "user@host.dev https://x.test/?q=1 пример.РФ data:text/plain,x www.example.org WWW.EXAMPLE.ORG host.DEV/path urn:example ftp:archive";
        let input = format!("ghbdtn {protected}");
        let candidate = pair.repair(&input, Direction::Forward).unwrap();
        assert_eq!(candidate.text, format!("привет {protected}"));
        assert_eq!(candidate.suppressed_tokens, 9);
    }
}

#[test]
fn custom_keymap_registration() {
    const BASE: &str = "ё1234567890-=йцукенгшщзхъ\\фывапролджэячсмитьбю.";
    const SHIFT: &str = "Ё!\"№;%:?*()_+ЙЦУКЕНГШЩЗХЪ/ФЫВАПРОЛДЖЭЯЧСМИТЬБЮ,";
    let map = KeyboardLayout::new(BASE, SHIFT, Script::Cyrillic).unwrap();
    assert!(matches!(
        KeyboardLayout::new("abc", SHIFT, Script::Latin),
        Err(LayoutError::InvalidLayer)
    ));
    assert!(matches!(
        KeyboardLayout::new(BASE, SHIFT, Script::Mixed),
        Err(LayoutError::InvalidScript)
    ));
    let mut layouts = LayoutRegistry::new();
    let pair = LayoutPair::new("custom", US_QWERTY, map, NumberRowPolicy::Preserve);
    layouts.register(pair).unwrap();
    assert_eq!(layouts.register(pair), Err(LayoutError::InvalidPairId));
    assert_eq!(
        layouts
            .pairs()
            .next()
            .unwrap()
            .repair("ghbdtn", Direction::Forward)
            .unwrap()
            .text,
        "привет"
    );
}

#[test]
fn transliteration_prefers_longest_rules_and_respects_locale() {
    let ru = Transliterator::new(Locale::Russian);
    assert_eq!(ru.transliterate("Shchuka zhai khan tch"), "щука жай хан тч");
    assert_eq!(
        ru.transliterate("hit 2026 user@test.dev"),
        "хит 2026 user@test.dev"
    );
    let kk = Transliterator::new(Locale::Kazakh);
    assert_eq!(
        kk.transliterate("ÄĞÑ ÖŪÜ Ş Q qh mai ılım"),
        "әғң өұү ш қ қх май ылым"
    );
    assert_eq!(kk.transliterate("A\u{308}i"), "әй");
    assert_eq!(kk.transliterate("ğılım"), "ғылым");
    assert_eq!(kk.transliterate("I İ"), "ы и");
    assert_eq!(kk.transliterate("Qazaqstan tarihy"), "қазақстан тарихы");
    assert_eq!(kk.transliterate("text"), "текст");
    assert_eq!(ru.transliterate("text"), "текст");
    assert_eq!(ru.transliterate("Привет mir"), "Привет мир");
    let rules = [
        Rule {
            latin: "shch",
            cyrillic: "шч",
        },
        Rule {
            latin: "",
            cyrillic: "а",
        },
    ];
    assert_eq!(ru.with_rules(&rules).transliterate("shchuka"), "шчука");
}

#[test]
fn official_algorithm_examples() {
    let english = BuiltInStemmer::EnglishPorter2;
    for (input, expected) in [
        ("skies", "sky"),
        ("inning", "inning"),
        ("dying", "die"),
        ("speed", "speed"),
        ("relational", "relat"),
        ("running", "run"),
        ("communal", "communal"),
        ("'s", "'s"),
        ("buying", "buy"),
        ("pasted", "paste"),
    ] {
        assert_eq!(english.stem(input), expected, "{input}");
    }
    let russian = BuiltInStemmer::RussianSnowball;
    for (input, expected) in [
        ("машины", "машин"),
        ("съёмках", "съемк"),
        ("странностью", "странност"),
        ("быстрейше", "быстр"),
        ("читавшись", "чита"),
        ("время", "врем"),
    ] {
        assert_eq!(russian.stem(input), expected, "{input}");
    }
}

#[test]
fn kazakh_nominal_suffix_sequences() {
    let kazakh = BuiltInStemmer::KazakhNominal;
    for (input, expected) in [
        ("балалар", "бала"),
        ("қағаздар", "қағаз"),
        ("күректер", "күрек"),
        ("мектептерімізден", "мектеп"),
        ("қаламдарымнан", "қалам"),
        ("кітаптарында", "кітап"),
        ("жолынан", "жол"),
        ("кітабынан", "кітап"),
        ("қаласынан", "қала"),
        ("әжесінен", "әже"),
        ("орманға", "орман"),
        ("дәптеріме", "дәптер"),
        ("дәптер", "дәптер"),
        ("тілдер", "тіл"),
        ("қалама", "қала"),
        ("тамақтың", "тамақ"),
        ("қаламды", "қалам"),
        ("кітабы", "кітап"),
        ("әжесі", "әже"),
        ("дала", "дала"),
        ("ат", "ат"),
        ("балықлер", "балықлер"),
        ("қаладар", "қаладар"),
        ("бір2", "бір2"),
    ] {
        assert_eq!(kazakh.stem(input), expected, "{input}");
    }
}

#[test]
fn index_twins_and_one_hop_synonyms() {
    let terms = IndexTerms::project("Running cafés running lake", None, Projection::Both);
    assert_eq!(
        terms.positional,
        ["running", "run", "cafes", "cafe", "running", "run", "lake"]
    );
    assert_eq!(terms.differing, ["cafe", "cafes", "run"]);
    let terms = IndexTerms::project("кітаптарында", Some(Locale::Kazakh), Projection::Differing);
    assert!(terms.positional.is_empty());
    assert_eq!(terms.differing, ["китап", "китаптарында"]);
    let terms = IndexTerms::project("кітаптарында", Some(Locale::Kazakh), Projection::Positional);
    assert_eq!(terms.positional, ["китаптарында", "китап"]);
    assert!(terms.differing.is_empty());

    for (indexed, query, locale) in [
        ("cafés", "cafes ", None),
        ("кітаптарында", "китаптарында ", Some(Locale::Kazakh)),
    ] {
        let terms = IndexTerms::project(indexed, locale, Projection::Both);
        let plan = QueryPlanner::default().plan(query);
        assert_eq!(plan.lanes[0].matching, MatchPolicy::WholeTokens);
        assert!(terms.positional.contains(&plan.lanes[0].text));
        assert!(terms.differing.contains(&plan.lanes[0].text));
    }

    let mut synonyms = SynonymExpander::new(
        None,
        SynonymLimits {
            per_term: 1,
            words: 2,
        },
    );
    assert!(synonyms.register("Café", "coffee shop", SynonymDirection::Both));
    assert!(synonyms.register("Café", "bistro", SynonymDirection::Forward));
    assert!(synonyms.register("coffee shop", "espresso", SynonymDirection::Forward));
    assert!(!synonyms.register("a long source", "short", SynonymDirection::Both));
    assert_eq!(synonyms.expand("Café", SynonymForm::Exact), ["coffee shop"]);
    assert_eq!(
        synonyms.expand("CAFÉ", SynonymForm::Folded),
        ["coffee shop"]
    );
    assert_eq!(
        synonyms.expand("cafés", SynonymForm::Stemmed),
        ["coffee shop"]
    );
    assert_eq!(synonyms.expand("coffee shop", SynonymForm::Exact), ["Café"]);
    assert!(synonyms.expand("bistro", SynonymForm::Exact).is_empty());
}

struct Guard;
impl QueryGuard for Guard {
    fn allow_query(&self, input: &str) -> bool {
        input != "blocked"
    }
    fn allow_lane(&self, _input: &str, lane: &QueryLane) -> bool {
        lane.kind != LaneKind::Layout
    }
}

#[test]
fn planner_lanes_caps_guards_and_whole_tokens() {
    let planner = QueryPlanner::default().with_guard(&Guard);
    assert_eq!(planner.plan("blocked").status, PlanStatus::Rejected);
    assert_eq!(planner.plan(" ").status, PlanStatus::Empty);
    let plan = planner.plan("Running ");
    assert_eq!(plan.lanes[0].kind, LaneKind::Exact);
    assert!(
        plan.lanes
            .iter()
            .all(|lane| lane.matching == MatchPolicy::WholeTokens && lane.kind != LaneKind::Layout)
    );
    assert!(
        plan.lanes
            .iter()
            .any(|lane| lane.kind == LaneKind::Morphology && lane.text == "run")
    );
    assert!(
        plan.lanes
            .iter()
            .any(|lane| lane.kind == LaneKind::CrossScript)
    );
    let identifier = planner.plan("ISBN 978-1-2345-6789-7");
    assert_eq!(identifier.lanes.len(), 1);
    assert_eq!(identifier.lanes[0].kind, LaneKind::Identifier);
    assert_eq!(identifier.lanes[0].matching, MatchPolicy::WholeTokens);

    let mut config = QueryPlannerConfig::default();
    config.weights.identifier = 0;
    let fallback = QueryPlanner::new(config).plan("ISBN 978-1-2345-6789-7");
    assert_eq!(fallback.lanes.len(), 1);
    assert_eq!(fallback.lanes[0].kind, LaneKind::Exact);
    assert_eq!(fallback.lanes[0].matching, MatchPolicy::PrefixLast);
    assert_eq!(
        planner.plan("word").lanes[0].matching,
        MatchPolicy::PrefixLast
    );
    let capped = QueryPlanner::new(QueryPlannerConfig {
        max_bytes: 10,
        max_tokens: 2,
        max_lanes: 1,
        ..QueryPlannerConfig::default()
    });
    assert_eq!(capped.plan("a b c").status, PlanStatus::LimitExceeded);
    assert_eq!(
        capped.plan("long long text").status,
        PlanStatus::LimitExceeded
    );
    assert_eq!(capped.plan("Hello").lanes.len(), 1);
    let custom = QueryLane {
        kind: LaneKind::Entity,
        text: String::from("entity"),
        weight: 80,
        matching: MatchPolicy::WholeTokens,
        reason: LaneReason::Caller,
    };
    assert!(
        planner
            .plan_with_lanes("name", [custom])
            .lanes
            .iter()
            .any(|lane| lane.kind == LaneKind::Entity)
    );
}

#[test]
fn rejected_lanes_do_not_consume_output_capacity() {
    let planner = QueryPlanner::new(QueryPlannerConfig {
        max_lanes: 2,
        ..QueryPlannerConfig::default()
    })
    .with_guard(&Guard);
    let make = |text: &str| QueryLane {
        kind: LaneKind::Entity,
        text: String::from(text),
        weight: 80,
        matching: MatchPolicy::WholeTokens,
        reason: LaneReason::Caller,
    };
    let plan = planner.plan_with_lanes("山", [make(""), make(" "), make("entity")]);
    assert_eq!(plan.lanes[1].text, "entity");
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(512))]

    #[test]
    fn unicode_core_is_total_and_deterministic(chars in prop::collection::vec(any::<char>(), 0..128)) {
        let input: String = chars.into_iter().collect();
        let folded = fold(&input);
        prop_assert_eq!(fold(&folded), folded);
        let planner = QueryPlanner::default();
        let plan = planner.plan(&input);
        prop_assert_eq!(&plan, &planner.plan(&input));
        for (i, lane) in plan.lanes.iter().enumerate() {
            prop_assert!(!plan.lanes[..i].iter().any(|other| lane.text == other.text && lane.matching == other.matching));
        }
        for stemmer in [BuiltInStemmer::EnglishPorter2, BuiltInStemmer::RussianSnowball, BuiltInStemmer::KazakhNominal] {
            prop_assert_eq!(stemmer.stem(&input), stemmer.stem(&input));
        }
    }

    #[test]
    fn layout_preserves_numbers_and_isbn_tokens(
        year in 1000u16..=9999,
        digits in prop::array::uniform10(0u8..10),
        separator in prop_oneof![Just('-'), Just('\u{2010}'), Just('\u{2013}'), Just(' ')],
    ) {
        let value = digits.map(|digit| char::from(b'0' + digit)).iter().collect::<String>();
        let isbn = format!("ISBN 978{separator}{}{separator}{}", &value[..4], &value[4..]);
        let protected = format!("{year}\t{isbn} user@host.dev https://host.dev/search?q={year}");
        let pair = LayoutPair::new("kk", US_QWERTY, KAZAKH, NumberRowPolicy::Guarded);
        for (direction, typo) in [(Direction::Forward, "ghbdtn"), (Direction::Reverse, "қаз")] {
            let query = format!("{typo} {protected}");
            let text = pair.repair(&query, direction).unwrap().text;
            prop_assert!(text.ends_with(&protected));
        }
    }
}
