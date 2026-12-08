#[cfg(feature = "isbn")]
mod isbn {
    use oxiquery::isbn::{IsbnError, extract_isbn_query, normalize_isbn, parse_isbn};
    use proptest::prelude::*;

    #[test]
    fn parses_labels_and_validates_bookland_numbers() {
        let cases = [
            (
                "ISBN: 978-0-13-110362-7",
                "9780131103627",
                Some("0131103628"),
            ),
            ("0-201-63361-2", "9780201633610", Some("0201633612")),
            (
                "iSbN-10: 0\u{2013}8044\u{2014}2957\u{00a0}x",
                "9780804429573",
                Some("080442957X"),
            ),
            ("ISBN-13\t979-10-90636-07-1", "9791090636071", None),
            ("9785170900008", "9785170900008", Some("5170900007")),
        ];
        for (text, canonical, isbn10) in cases {
            let isbn = extract_isbn_query(text).expect(text);
            assert_eq!(isbn.as_str(), canonical);
            assert_eq!(isbn.to_string(), canonical);
            assert_eq!(isbn.isbn10().as_deref(), isbn10);
            assert_eq!(normalize_isbn(text).as_deref(), Some(canonical));
        }
    }

    #[test]
    fn rejects_invalid_numbers_and_non_identifier_queries() {
        for text in [
            "",
            "ISBN:",
            "ISBN-12: 9785170900008",
            "ISBN-10: 9785170900008",
            "ISBN-13: 0201633612",
            "look up 9785170900008",
            "0201633612 9785170900008",
            "ISBN::9785170900008",
            "9785170900008!",
            "978517090x008",
            "0123456788",
        ] {
            assert!(extract_isbn_query(text).is_none(), "{text}");
        }
        assert_eq!(parse_isbn("4006381333931"), Err(IsbnError::InvalidPrefix));
        assert_eq!(parse_isbn("9785170900009"), Err(IsbnError::InvalidChecksum));
        assert_eq!(parse_isbn("0-8044-2957-0"), Err(IsbnError::InvalidChecksum));
    }

    proptest! {
        #[test]
        fn isbn10_round_trips_and_single_digit_changes_fail(
            body in proptest::array::uniform9(0_u8..=9),
            position in 0_usize..13,
            increment in 1_u8..=9,
        ) {
            let weighted: u32 = body.iter().enumerate()
                .map(|(index, &digit)| (10 - index as u32) * u32::from(digit))
                .sum();
            let check = b"0123456789X"[((11 - weighted % 11) % 11) as usize];
            let original: String = body.into_iter().map(|digit| char::from(b'0' + digit))
                .chain([char::from(check)]).collect();
            let canonical = parse_isbn(&original).unwrap();
            prop_assert_eq!(canonical.isbn10(), Some(original.clone()));
            prop_assert_eq!(parse_isbn(canonical.as_str()).unwrap(), canonical.clone());

            let mut corrupt13 = canonical.as_str().as_bytes().to_vec();
            corrupt13[position] = b'0' + (corrupt13[position] - b'0' + increment) % 10;
            prop_assert!(parse_isbn(core::str::from_utf8(&corrupt13).unwrap()).is_err());

            let mut corrupt10 = original.into_bytes();
            let digit = &mut corrupt10[position % 10];
            *digit = if *digit == b'X' { b'0' } else { b'0' + (*digit - b'0' + increment) % 10 };
            prop_assert!(parse_isbn(core::str::from_utf8(&corrupt10).unwrap()).is_err());
        }
    }
}

#[cfg(feature = "postgres")]
mod postgres {
    use oxiquery::{
        index::{IndexTerms, Projection},
        plan::{LaneKind, LaneReason, MatchPolicy, PlanStatus, QueryLane, QueryPlan},
        postgres::{
            TsQueryMode, sanitize_tsquery_lexeme, to_tsquery, to_tsquery_from_plan, trigram_query,
            tsvector_text,
        },
    };
    use proptest::prelude::*;

    #[test]
    fn strips_syntax_and_respects_matching_modes() {
        let input = "Cafés | ('ҚАЛА' & !Ёлка):* <-> 🐾";
        assert_eq!(
            to_tsquery(input, TsQueryMode::And).as_deref(),
            Some("cafes & кала & елка")
        );
        assert_eq!(
            to_tsquery(input, TsQueryMode::Or).as_deref(),
            Some("cafes | кала | елка")
        );
        assert_eq!(
            to_tsquery(input, TsQueryMode::PrefixAnd).as_deref(),
            Some("cafes:* & кала:* & елка:*")
        );
        assert_eq!(
            to_tsquery(input, TsQueryMode::PrefixLastAnd).as_deref(),
            Some("cafes & кала & елка:*")
        );
        assert_eq!(
            to_tsquery(&format!("{input}\u{00a0}"), TsQueryMode::PrefixLastAnd),
            to_tsquery(input, TsQueryMode::And)
        );
        assert_eq!(
            sanitize_tsquery_lexeme("a|!b:(*c)\\<>'d,;\0"),
            Some("abcd".into())
        );
        assert_eq!(to_tsquery("!:* & |\t🐾", TsQueryMode::And), None);
        assert_eq!(to_tsquery(&"a".repeat(2048), TsQueryMode::And), None);
        assert_eq!(trigram_query("  Cafés \t ҚАЛА "), "cafes кала");
    }

    #[test]
    fn tsvector_preserves_positions_and_appends_only_new_terms() {
        for (projection, expected) in [
            (Projection::Positional, "running run cafes cafe"),
            (Projection::Differing, "cafe cafes run"),
            (Projection::Both, "running run cafes cafe"),
        ] {
            let terms = IndexTerms::project("Running cafés", None, projection);
            assert_eq!(tsvector_text(&terms), expected, "{projection:?}");
        }
        let terms = IndexTerms {
            positional: vec!["run".into(), "cafe".into(), "run".into()],
            differing: vec!["cafes".into(), "run".into(), "coffee".into()],
        };
        assert_eq!(tsvector_text(&terms), "run cafe run cafes coffee");
    }

    #[test]
    fn joins_distinct_lanes_using_their_matching_policy() {
        let lane = |text: &str, matching| QueryLane {
            kind: LaneKind::Custom,
            text: text.into(),
            weight: 100,
            matching,
            reason: LaneReason::Caller,
        };
        let mut plan = QueryPlan {
            status: PlanStatus::Planned,
            lanes: vec![
                lane("Cafés book", MatchPolicy::WholeTokens),
                lane("cafes book", MatchPolicy::WholeTokens),
                lane("cafés", MatchPolicy::PrefixLast),
                lane("!*", MatchPolicy::WholeTokens),
            ],
        };
        assert_eq!(
            to_tsquery_from_plan(&plan).as_deref(),
            Some("(cafes & book) | (cafes:*)")
        );
        plan.lanes.truncate(2);
        assert_eq!(to_tsquery_from_plan(&plan).as_deref(), Some("cafes & book"));
    }

    proptest! {
        #[test]
        fn arbitrary_text_contributes_only_lexemes_and_generated_operators(
            left in proptest::collection::vec(any::<char>(), 0..128),
            right in proptest::collection::vec(any::<char>(), 0..128),
        ) {
            let left: String = left.into_iter().collect();
            let right: String = right.into_iter().collect();
            let input = format!("{left} !|&():*'\\<>'); DROP TABLE example;\0 {right}");
            for (mode, separator) in [
                (TsQueryMode::And, " & "),
                (TsQueryMode::Or, " | "),
                (TsQueryMode::PrefixAnd, " & "),
                (TsQueryMode::PrefixLastAnd, " & "),
            ] {
                if let Some(query) = to_tsquery(&input, mode) {
                    let terms: Vec<_> = query.split(separator).collect();
                    for (index, term) in terms.iter().enumerate() {
                        let prefix = mode == TsQueryMode::PrefixAnd
                            || (mode == TsQueryMode::PrefixLastAnd && index + 1 == terms.len()
                                && !input.ends_with(char::is_whitespace));
                        let lexeme = if prefix { term.strip_suffix(":*").unwrap() } else { term };
                        prop_assert!(!lexeme.is_empty());
                        prop_assert!(lexeme.chars().all(char::is_alphanumeric));
                    }
                }
            }
        }
    }
}

#[cfg(feature = "meilisearch")]
mod meilisearch {
    use std::{
        collections::BTreeMap,
        future::{Future, ready},
        pin::pin,
        sync::Mutex,
        task::{Context, Poll, Waker},
    };

    use oxiquery::{
        index::{SynonymDirection, SynonymExpander},
        meilisearch::{
            CompactionError, FederatedSearch, FederationOptions, FilterFeatures,
            FilterableAttribute, FilterableFeatures, IndexCompaction, IndexSettings, IndexUid,
            LaneQueryConfig, MatchingStrategy, MeilisearchError, MinWordSizeForTypos, PrefixSearch,
            ProximityPrecision, TypoTolerance,
        },
        plan::{LaneKind, LaneReason, MatchPolicy, PlanStatus, QueryLane, QueryPlan},
    };
    use proptest::prelude::*;
    use serde_json::{json, to_value};

    #[test]
    fn validates_index_names_on_construction_and_deserialization() {
        for valid in ["items-2026".to_owned(), "X".repeat(400)] {
            let uid: IndexUid = valid.parse().unwrap();
            assert_eq!(uid.as_ref(), valid);
            assert_eq!(to_value(&uid).unwrap(), json!(valid));
            assert_eq!(
                serde_json::from_value::<IndexUid>(json!(valid)).unwrap(),
                uid
            );
        }
        for invalid in [String::new(), "a/b".into(), "a б".into(), "x".repeat(401)] {
            assert!(IndexUid::new(&invalid).is_err());
            assert!(serde_json::from_value::<IndexUid>(json!(invalid)).is_err());
        }
    }

    #[test]
    fn builds_the_federated_wire_shape_and_keeps_best_duplicates() {
        let lane = |text: &str, weight| QueryLane {
            kind: LaneKind::Custom,
            text: text.to_owned(),
            weight,
            matching: MatchPolicy::WholeTokens,
            reason: LaneReason::Caller,
        };
        let plan = QueryPlan {
            status: PlanStatus::Planned,
            lanes: vec![
                lane("cup", 25),
                lane("mug", 90),
                lane("cup", 55),
                lane("cup", 60),
                lane("cup", 55),
                lane(" ", 100),
                lane("skip", 75),
                lane("off", 0),
            ],
        };
        let request = FederatedSearch::from_plan(
            &plan,
            |lane| {
                if lane.text == "skip" {
                    return None;
                }
                let mut config = LaneQueryConfig::new("products".parse().unwrap());
                if lane.weight == 60 {
                    config.attributes_to_search_on = vec!["description".into()];
                } else if lane.text == "cup" {
                    config.attributes_to_search_on = vec!["title".into()];
                    config.filter = Some(format!("priority = {}", lane.weight));
                    config.matching_strategy = Some(MatchingStrategy::All);
                    config.show_ranking_score = Some(false);
                    config.ranking_score_threshold = Some(0.75);
                }
                Some(config)
            },
            FederationOptions {
                offset: Some(0),
                limit: Some(10),
                facets_by_index: BTreeMap::from([(
                    IndexUid::new("products").unwrap(),
                    vec!["color".into()],
                )]),
            },
        );
        let encoded = to_value(&request).unwrap();
        assert_eq!(
            encoded,
            json!({
                "federation": {"offset": 0, "limit": 10, "facetsByIndex": {"products": ["color"]}},
                "queries": [
                    {"indexUid": "products", "q": "cup", "attributesToSearchOn": ["title"],
                     "filter": "priority = 55", "matchingStrategy": "all",
                     "showRankingScore": false, "rankingScoreThreshold": 0.75,
                     "federationOptions": {"weight": 55}},
                    {"indexUid": "products", "q": "mug", "federationOptions": {"weight": 90}},
                    {"indexUid": "products", "q": "cup", "attributesToSearchOn": ["description"],
                     "federationOptions": {"weight": 60}},
                ],
            })
        );
        let decoded = serde_json::from_str(&request.to_json().unwrap()).unwrap();
        assert_eq!(request, decoded);
        assert_eq!(to_value(FederationOptions::default()).unwrap(), json!({}));
        assert!(
            encoded["queries"]
                .as_array()
                .unwrap()
                .iter()
                .all(|query| query.get("facets").is_none())
        );
        let empty = FederatedSearch::from_plan(&plan, |_| None, FederationOptions::default());
        assert!(matches!(empty.to_json(), Err(MeilisearchError::EmptyQuery)));
    }

    #[test]
    fn validates_ranking_score_threshold_before_serializing() {
        let plan = oxiquery::plan::QueryPlanner::default().plan("cup");
        let mut request = FederatedSearch::from_plan(
            &plan,
            |_| Some(LaneQueryConfig::new(IndexUid::new("products").unwrap())),
            FederationOptions::default(),
        );
        for threshold in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, -0.1, 1.5] {
            request.queries[0].config.ranking_score_threshold = Some(threshold);
            assert!(
                matches!(
                    request.to_json(),
                    Err(MeilisearchError::InvalidRankingScoreThreshold)
                ),
                "{threshold}"
            );
        }
        for threshold in [0.0, 0.75, 1.0] {
            request.queries[0].config.ranking_score_threshold = Some(threshold);
            let json: serde_json::Value =
                serde_json::from_str(&request.to_json().unwrap()).unwrap();
            assert_eq!(
                json["queries"][0]["rankingScoreThreshold"],
                json!(threshold)
            );
        }
    }

    #[test]
    fn settings_use_the_engine_schema_and_export_directed_synonyms() {
        let mut expander = SynonymExpander::default();
        assert!(expander.register("coffee", "café drink", SynonymDirection::Forward));
        assert!(expander.register("coffee", "a four word phrase", SynonymDirection::Both));
        let settings = IndexSettings {
            filterable_attributes: Some(vec![
                FilterableAttribute::Field("category".into()),
                FilterableAttribute::Pattern {
                    attribute_patterns: vec!["specs.*".into()],
                    features: FilterableFeatures {
                        facet_search: true,
                        filter: FilterFeatures {
                            equality: true,
                            comparison: false,
                        },
                    },
                },
            ]),
            typo_tolerance: Some(TypoTolerance {
                min_word_size_for_typos: Some(MinWordSizeForTypos {
                    one_typo: Some(5),
                    two_typos: Some(9),
                }),
                disable_on_numbers: Some(true),
                ..TypoTolerance::default()
            }),
            proximity_precision: Some(ProximityPrecision::ByAttribute),
            prefix_search: Some(PrefixSearch::IndexingTime),
            ..IndexSettings::default()
        }
        .with_synonym_expander(&expander);
        assert_eq!(
            to_value(&settings).unwrap(),
            json!({
                "filterableAttributes": [
                    "category",
                    {"attributePatterns": ["specs.*"], "features": {"facetSearch": true, "filter": {"equality": true, "comparison": false}}},
                ],
                "synonyms": {"coffee": ["café drink"]},
                "typoTolerance": {"minWordSizeForTypos": {"oneTypo": 5, "twoTypos": 9}, "disableOnNumbers": true},
                "proximityPrecision": "byAttribute",
                "prefixSearch": "indexingTime",
            })
        );
        assert_eq!(IndexSettings::default().to_canonical_json().unwrap(), "{}");
        let unicode = IndexSettings {
            synonyms: BTreeMap::from([
                ("\u{e000}".into(), vec!["bmp".into()]),
                ("\u{10000}".into(), vec!["supplementary".into()]),
            ]),
            ..IndexSettings::default()
        };
        assert_eq!(
            unicode.to_canonical_json().unwrap(),
            "{\"synonyms\":{\"\u{10000}\":[\"supplementary\"],\"\u{e000}\":[\"bmp\"]}}"
        );
    }

    proptest! {
        #[test]
        fn canonical_settings_ignore_map_insertion_order(
            entries in proptest::collection::btree_map("[a-z]{1,8}", proptest::collection::vec("[a-z]{1,8}", 1..4), 0..12),
        ) {
            let settings = |synonyms| IndexSettings { synonyms, ..IndexSettings::default() };
            let reversed = entries.iter().rev().map(|(key, value)| (key.clone(), value.clone())).collect();
            prop_assert_eq!(settings(entries).to_canonical_json().unwrap(), settings(reversed).to_canonical_json().unwrap());
        }
    }

    #[cfg(feature = "isbn")]
    #[test]
    fn isbn_deserialization_cannot_bypass_checksums() {
        use oxiquery::isbn::Isbn;

        let isbn: Isbn = serde_json::from_str("\"9780131103627\"").unwrap();
        assert_eq!(serde_json::to_value(isbn).unwrap(), json!("9780131103627"));
        assert!(serde_json::from_str::<Isbn>("\"9780131103628\"").is_err());
    }

    struct Compactor {
        calls: Mutex<Vec<&'static str>>,
        failures: &'static [&'static str],
    }

    impl Compactor {
        fn step(&self, name: &'static str) -> Result<(), &'static str> {
            self.calls.lock().unwrap().push(name);
            if self.failures.contains(&name) {
                Err(name)
            } else {
                Ok(())
            }
        }
    }

    impl IndexCompaction for Compactor {
        type Error = &'static str;
        type Report = &'static str;

        fn build_candidate(
            &self,
            _: &IndexUid,
            _: &IndexUid,
        ) -> impl Future<Output = Result<(), Self::Error>> + Send {
            ready(self.step("build"))
        }
        fn fence_and_catch_up(
            &self,
            _: &IndexUid,
            _: &IndexUid,
        ) -> impl Future<Output = Result<(), Self::Error>> + Send {
            ready(self.step("fence"))
        }
        fn swap_indexes(
            &self,
            _: &IndexUid,
            _: &IndexUid,
        ) -> impl Future<Output = Result<(), Self::Error>> + Send {
            ready(self.step("swap"))
        }
        fn finish(
            &self,
            _: &IndexUid,
            _: &IndexUid,
        ) -> impl Future<Output = Result<Self::Report, Self::Error>> + Send {
            ready(self.step("finish").map(|()| "complete"))
        }
        fn release_fence(
            &self,
            _: &IndexUid,
        ) -> impl Future<Output = Result<(), Self::Error>> + Send {
            ready(self.step("release"))
        }
    }

    #[test]
    fn compaction_rejects_the_same_index_before_backend_calls() {
        let live = IndexUid::new("products").unwrap();
        let compactor = Compactor {
            calls: Mutex::default(),
            failures: &[],
        };
        let mut task = pin!(compactor.compact(&live, &live));
        let result = task.as_mut().poll(&mut Context::from_waker(Waker::noop()));
        assert_eq!(result, Poll::Ready(Err(CompactionError::SameIndexUid)));
        assert!(compactor.calls.lock().unwrap().is_empty());
    }

    #[test]
    fn compaction_releases_after_fencing_failures_and_keeps_both_errors() {
        let live = IndexUid::new("products").unwrap();
        let candidate = IndexUid::new("candidate").unwrap();
        type Case = (
            &'static [&'static str],
            &'static [&'static str],
            Result<&'static str, CompactionError<&'static str>>,
        );
        let cases: &[Case] = &[
            (&[], &["build", "fence", "swap", "finish"], Ok("complete")),
            (
                &["build"],
                &["build"],
                Err(CompactionError::Failed("build")),
            ),
            (
                &["fence"],
                &["build", "fence", "release"],
                Err(CompactionError::Failed("fence")),
            ),
            (
                &["swap"],
                &["build", "fence", "swap", "release"],
                Err(CompactionError::Failed("swap")),
            ),
            (
                &["finish"],
                &["build", "fence", "swap", "finish", "release"],
                Err(CompactionError::Failed("finish")),
            ),
            (
                &["swap", "release"],
                &["build", "fence", "swap", "release"],
                Err(CompactionError::ReleaseFailed {
                    primary: "swap",
                    release: "release",
                }),
            ),
        ];
        for (failures, expected_calls, expected) in cases {
            let compactor = Compactor {
                calls: Mutex::default(),
                failures,
            };
            let mut task = pin!(compactor.compact(&live, &candidate));
            let Poll::Ready(result) = task.as_mut().poll(&mut Context::from_waker(Waker::noop()))
            else {
                panic!("in-memory operation should complete on first poll");
            };
            assert_eq!(&result, expected);
            assert_eq!(&*compactor.calls.lock().unwrap(), expected_calls);
        }
    }
}

#[cfg(feature = "wasm")]
#[test]
fn wasm_rust_bindings_return_core_results_in_plan_order() {
    use oxiquery::{fold, normalize, plan::QueryPlanner, wasm::*};

    let input = "Ghbdtn Cafe\u{0301}";
    assert_eq!(wasm_fold(input), fold(input));
    assert_eq!(wasm_normalize(input), normalize(input));
    assert_eq!(wasm_tokenize(input), ["Ghbdtn", "Cafe\u{0301}"]);
    assert_eq!(wasm_repair_layout("Ghbdtn").as_deref(), Some("Привет"));
    assert!(wasm_repair_layout("9785170900008").is_none());
    assert_eq!(
        wasm_plan_queries(input),
        QueryPlanner::default()
            .plan(input)
            .lanes
            .into_iter()
            .map(|lane| lane.text)
            .collect::<Vec<_>>()
    );
}
