use std::{hint::black_box, time::Instant};

use oxiquery::{
    classify_script, fold,
    index::{IndexTerms, Projection, SynonymDirection, SynonymExpander, SynonymForm},
    layout::{Direction, LayoutRegistry},
    normalize,
    plan::QueryPlanner,
    stem::{BuiltInStemmer, Stemmer},
    tokenize,
    translit::{Locale, Transliterator},
};

const CORPUS: &[&str] = &[
    "Running through cafés near the river",
    "I\u{0307}stanbul Straße Æther office",
    "Ёлки расцвели у старой библиотеки",
    "Сказки северных городов",
    "Қалаларымыздағы кітапханалар мен мектептер",
    "Көктемгі жаңбырдан кейінгі ауыл",
    "Ghbdtn vbh",
    "f,fq ;jks 2026",
    "Café № 17, жаңа кітап",
    "  A\u{030a}ngstro\u{0308}m 🐾 search  ",
];

const WORDS: &[&str] = &[
    "running",
    "relational",
    "cafés",
    "машинами",
    "городов",
    "поющий",
    "кітаптарымыздың",
    "қалалардағы",
    "үйлерімізге",
];

const WARMUP_BATCHES: usize = 8;
const SAMPLES: usize = 128;
const PASSES_PER_SAMPLE: usize = 64;

fn measure<T>(label: &str, inputs: &[&str], mut operation: impl FnMut(&str) -> T) {
    let batch = |operation: &mut dyn FnMut(&str) -> T| {
        for _ in 0..PASSES_PER_SAMPLE {
            for &input in inputs {
                black_box(operation(black_box(input)));
            }
        }
    };

    for _ in 0..WARMUP_BATCHES {
        batch(&mut operation);
    }

    let mut samples = [0.0; SAMPLES];
    let calls_per_sample = PASSES_PER_SAMPLE * inputs.len();
    for sample in &mut samples {
        let start = Instant::now();
        batch(&mut operation);
        *sample = start.elapsed().as_secs_f64() * 1e9 / calls_per_sample as f64;
    }
    let average = samples.iter().sum::<f64>() / SAMPLES as f64;
    samples.sort_by(f64::total_cmp);
    let percentile = |rank: usize| samples[(rank * SAMPLES).div_ceil(100) - 1];
    let iterations = calls_per_sample * SAMPLES;
    let mean_input_bytes =
        inputs.iter().map(|input| input.len()).sum::<usize>() as f64 / inputs.len() as f64;
    let mb_per_second = 1_000.0 * mean_input_bytes / average;
    println!(
        "{label:<26} {iterations:>12} {average:>10.1} {mb_per_second:>10.1} {:>10.1} {:>10.1}",
        percentile(50),
        percentile(95)
    );
}

fn main() {
    println!(
        "{:<26} {:>12} {:>10} {:>10} {:>10} {:>10}",
        "operation", "iterations", "ns/op", "MB/s", "p50 ns", "p95 ns"
    );
    measure("normalize", CORPUS, normalize);
    measure("fold", CORPUS, fold);
    measure("classify_script", CORPUS, classify_script);
    measure("tokenize", CORPUS, |input| {
        for token in tokenize(input) {
            black_box(token);
        }
    });

    let layouts = LayoutRegistry::default();
    measure("layout_repair", &CORPUS[6..9], |input| {
        for pair in layouts.pairs() {
            for direction in [Direction::Forward, Direction::Reverse] {
                black_box(pair.repair(input, direction));
            }
        }
    });

    let russian = Transliterator::new(Locale::Russian);
    let kazakh = Transliterator::new(Locale::Kazakh);
    let latin = &["novaya kniga", "zhana kitap", "qazaq tili"];
    measure("transliterate_russian", latin, |input| {
        russian.transliterate(input)
    });
    measure("transliterate_kazakh", latin, |input| {
        kazakh.transliterate(input)
    });
    measure("stem_english", &WORDS[..3], |input| {
        black_box(BuiltInStemmer::EnglishPorter2.stem(input));
    });
    measure("stem_russian", &WORDS[3..6], |input| {
        black_box(BuiltInStemmer::RussianSnowball.stem(input));
    });
    measure("stem_kazakh", &WORDS[6..], |input| {
        black_box(BuiltInStemmer::KazakhNominal.stem(input));
    });
    measure("index_terms", CORPUS, |input| {
        IndexTerms::project(input, None, Projection::Both)
    });

    let mut synonyms = SynonymExpander::default();
    synonyms.register("coffee shop", "café", SynonymDirection::Both);
    synonyms.register("көк аспан", "көгілдір аспан", SynonymDirection::Both);
    measure(
        "synonyms",
        &["coffee shop", "CAFÉ", "көк аспан", "машинами"],
        |input| synonyms.expand(input, SynonymForm::Folded),
    );

    let planner = QueryPlanner::default().with_synonyms(&synonyms);
    measure("query_plan", CORPUS, |input| planner.plan(input));

    #[cfg(feature = "isbn")]
    measure(
        "isbn_parse",
        &[
            "ISBN-10: 0-8044-2957-X",
            "979-10-90636-07-1",
            "9785170900008",
            "ISBN: 978-0-13-110362-7",
        ],
        oxiquery::isbn::parse_isbn,
    );

    #[cfg(feature = "postgres")]
    {
        use oxiquery::postgres::{
            TsQueryMode, to_tsquery, to_tsquery_from_plan, trigram_query, tsvector_text,
        };

        measure(
            "postgres_tsquery",
            &[
                "Cafés | 'city' & !stores:*",
                "ҚАЛА & кітап(*)",
                "Ёлка\\! сад <-> парк",
                "wooden spoon ",
            ],
            |input| to_tsquery(input, TsQueryMode::PrefixLastAnd),
        );
        measure("postgres_plan_tsquery", CORPUS, |input| {
            to_tsquery_from_plan(&planner.plan(input))
        });
        measure("postgres_trigram", CORPUS, trigram_query);
        measure("postgres_tsvector", CORPUS, |input| {
            tsvector_text(&IndexTerms::project(input, None, Projection::Both))
        });
    }

    #[cfg(feature = "meilisearch")]
    {
        use oxiquery::meilisearch::{
            FederatedSearch, FederationOptions, IndexSettings, IndexUid, LaneQueryConfig,
        };
        let uid = IndexUid::new("sample-items").unwrap();
        measure("meili_federated_json", CORPUS, |input| {
            FederatedSearch::from_plan(
                &planner.plan(input),
                |_| Some(LaneQueryConfig::new(uid.clone())),
                FederationOptions {
                    offset: None,
                    limit: Some(20),
                    ..FederationOptions::default()
                },
            )
            .to_json()
            .unwrap()
        });
        let settings = IndexSettings {
            searchable_attributes: Some(vec!["title".into(), "summary".into()]),
            ..IndexSettings::default()
        }
        .with_synonym_expander(&synonyms);
        measure("meili_settings_jcs", CORPUS, |input| {
            IndexSettings {
                stop_words: Some(vec![input.into()]),
                ..settings.clone()
            }
            .to_canonical_json()
            .unwrap()
        });
    }

    #[cfg(feature = "wasm")]
    {
        use oxiquery::wasm::{
            wasm_fold, wasm_normalize, wasm_plan_queries, wasm_repair_layout, wasm_tokenize,
        };
        measure("wasm_fold_rust", CORPUS, wasm_fold);
        measure("wasm_normalize_rust", CORPUS, wasm_normalize);
        measure("wasm_tokenize_rust", CORPUS, wasm_tokenize);
        measure("wasm_repair_layout_rust", &CORPUS[6..9], wasm_repair_layout);
        measure("wasm_plan_queries_rust", CORPUS, wasm_plan_queries);
    }
}
