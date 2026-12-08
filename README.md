# oxiquery

Multilingual search query normalization, keyboard-layout repair, transliteration, and stemming for Rust. The same text transforms can prepare both indexed fields and query candidates.

- NFC normalization, Latin diacritic folding, and selected Cyrillic letter folding.
- US QWERTY, Russian ЙЦУКЕН, and Kazakh Cyrillic keymaps with custom layout registration.
- Locale-aware Latin-to-Cyrillic expansion, English Porter2, Russian Snowball, and Kazakh nominal stemming.
- Positional and compact index terms, directed synonym expansion, and weighted query lanes with configurable limits.

## Query and index preparation

```rust
use oxiquery::{
    index::{IndexTerms, Projection},
    plan::{LaneKind, QueryPlanner},
};

let planner = QueryPlanner::default();
let plan = planner.plan("Ghbdtn 2026 ");
assert!(plan.lanes.iter().any(|lane| {
    lane.kind == LaneKind::Layout && lane.text == "Привет 2026"
}));

let short = IndexTerms::project("Running cafés", None, Projection::Positional);
assert_eq!(short.positional, ["running", "run", "cafes", "cafe"]);

let long = IndexTerms::project("Running cafés running lake", None, Projection::Differing);
assert_eq!(long.differing, ["cafe", "cafes", "run"]);
```

The positional projection emits each folded word followed by its distinct stem. The differing projection keeps unique variants that differ from the lowercase original, so whole-word matches such as cafés to cafes remain available.

Pass a Kazakh locale hint when Cyrillic words share spelling with Russian. The Kazakh stemmer removes nominal suffixes using vowel harmony and consonant agreement, with a minimum of three root letters, raised to four for the plural pair -тар/-тер to reduce false matches. Dictionary lookup can complement it for short and ambiguous forms.

Query candidates carry a relative weight and a matching policy. The final token uses prefix matching by default. With trailing whitespace it uses whole-token matching. An identifier-only query uses a single whole-token identifier lane when enabled. Other queries start with the exact text. A caller guard can reject the input or any candidate, and a caller can supply entity and custom lanes. Synonyms are one-hop lookups with explicit directions.

## Keyboard coverage

The physical tables cover the printable US-position keys with base and Shift layers. The default registry uses the Windows/Linux Russian and Kazakh tables. Register pairs using the supplied macOS tables when the input source uses Apple's punctuation arrangement.

| Input source | Base and Shift differences |
| --- | --- |
| Windows Kazakh and Linux XKB Kazakh | Positions 2, 3, 4, 5, 8, 9, 0, minus, and equals carry ә, і, ң, ғ, ү, ұ, қ, ө, and һ. Keys 6 and 7 carry comma/semicolon and period/colon. The key left of 1 carries parentheses. The US slash key carries № and ?. |
| macOS Kazakh | The nine letter positions match the Windows/Linux Kazakh number row. The ISO key left of 1 carries ] and [. The 1 key carries an opening double quote and !. The US backslash key carries ё/Ё, and the US slash key carries / and ?. |
| Windows Russian and Linux XKB Russian | The key left of 1 carries ё/Ё. The US slash key carries period and comma. Shift+4 through Shift+8 produce ;, %, :, ?, and *. |
| macOS Russian | The US backslash key carries ё/Ё. The US slash key carries / and ?. Shift+4 through Shift+8 produce %, :, comma, period, and ;. The key left of 1 carries ] and [. macOS Russian PC shares the Windows punctuation positions. On ANSI hardware its Shift+grave emits Latin Ë. |

Sources for the tables are the [Windows Kazakh driver keymap](https://kbdlayout.info/KBDKAZ/overview%2Bscancodes), [Windows Russian driver keymap](https://kbdlayout.info/KBDRU/overview%2Bscancodes), XKB [Kazakh](https://iso.netbsd.org/pub/NetBSD/NetBSD-current/xsrc/external/mit/xkeyboard-config/dist/symbols/kz) and [Russian](https://iso.netbsd.org/pub/NetBSD/NetBSD-current/xsrc/external/mit/xkeyboard-config/dist/symbols/ru), and the macOS [Kazakh keymap](https://commons.wikimedia.org/wiki/File:Kazakh_macOS_layout.svg) and [Russian key translation tables](https://orsolabs.dev/mochi-type/guides/mac-russian-keyboard-layouts-which-to-learn/).

Repair preserves whitespace and protects tokens containing digits, email addresses, URLs, and ISBN labels. For bare domains it recognizes common top-level domains. A Kazakh letter on the number row can map back to its source key. Number-row digits and operators in the input stay unchanged. Repairs are additional candidates for the search engine to rank.

## Features

| Feature | What it enables | `no_std` + `alloc` | Additional dependencies |
| --- | --- | --- | --- |
| `std` (default) | Standard-library support in enabled dependencies | No | None |
| `serde` | Serialization for query plans, index terms, and ISBNs when enabled | Yes | `serde` |
| `isbn` | ISBN-10 and ISBN-13 validation and conversion | Yes | None |
| `postgres` | PostgreSQL full-text and trigram query inputs | Yes | None |
| `meilisearch` | Federated search payloads, canonical index settings, and index compaction | No | `serde`, `serde_json`, `serde_json_canonicalizer` |
| `wasm` | JavaScript bindings for text and query transforms | Yes | `wasm-bindgen` |

The core uses `unicode-normalization` and `thiserror`. Disable default features for an alloc-only build.

## Non-goals

Applications own HTTP requests, database connections, and async execution. The library ships without an HTTP client, SQL driver, required runtime, bundled ML models, or `unsafe` code.

## Serde

Enable `serde` to serialize query plans and index terms with a Serde serializer. This example uses `serde_json` in the application.

```rust
use oxiquery::plan::{QueryPlan, QueryPlanner};

let plan = QueryPlanner::default().plan("Café");
let json = serde_json::to_string(&plan).unwrap();
let decoded: QueryPlan = serde_json::from_str(&json).unwrap();
assert_eq!(decoded, plan);
```

## ISBN

Enable `isbn`. Check for a validated identifier before passing other queries to `QueryPlanner`.

```rust
use oxiquery::{isbn::extract_isbn_query, plan::QueryPlanner};

let query = "ISBN-10: 0-201-63361-2";
if let Some(isbn) = extract_isbn_query(query) {
    assert_eq!(isbn.as_str(), "9780201633610");
    assert_eq!(isbn.isbn10().as_deref(), Some("0201633612"));
} else {
    let _plan = QueryPlanner::default().plan(query);
}
```

## PostgreSQL

Enable `postgres`. Bind the returned values as parameters in calls like `to_tsquery('simple', $1)`, `to_tsvector('simple', $1)`, and `similarity(search_text, $1)`. The planner adapter combines distinct lane expressions with OR.

```rust
use oxiquery::{
    index::{IndexTerms, Projection},
    plan::QueryPlanner,
    postgres::{TsQueryMode, to_tsquery, to_tsquery_from_plan, trigram_query, tsvector_text},
};

let query = to_tsquery("Cafés & !book", TsQueryMode::PrefixLastAnd);
assert_eq!(query.as_deref(), Some("cafes & book:*"));

let plan = QueryPlanner::default().plan("Cafés");
assert!(to_tsquery_from_plan(&plan).is_some());
assert_eq!(trigram_query("  Cafés \t near me "), "cafes near me");

let terms = IndexTerms::project("Running cafés", None, Projection::Positional);
assert_eq!(tsvector_text(&terms), "running run cafes cafe");
```

## Meilisearch

Enable `meilisearch` for Meilisearch v1.15 and later. `IndexUid` accepts 1 to 400 ASCII letters, digits, hyphens, or underscores. Send the federated JSON body to `POST /multi-search` using your HTTP client. A lane mapper can select an index and options or return `None` to skip the lane. Set `FederationOptions::facets_by_index` to request facet fields by index.

```rust
use oxiquery::{
    index::{SynonymDirection, SynonymExpander},
    meilisearch::{FederatedSearch, FederationOptions, IndexSettings, LaneQueryConfig},
    plan::QueryPlanner,
};

let plan = QueryPlanner::default().plan("Cafés");
let route = LaneQueryConfig {
    attributes_to_search_on: vec!["title".into()],
    ..LaneQueryConfig::new("items".parse().unwrap())
};
let request = FederatedSearch::from_plan(
    &plan,
    |_| Some(route.clone()),
    FederationOptions { limit: Some(10), ..FederationOptions::default() },
);
let body = request.to_json().unwrap();
assert!(body.contains("\"indexUid\":\"items\""));

let mut synonyms = SynonymExpander::default();
synonyms.register("mug", "cup", SynonymDirection::Both);
let settings = IndexSettings {
    searchable_attributes: Some(vec!["title".into()]),
    ..IndexSettings::default()
}.with_synonym_expander(&synonyms);
let canonical = settings.to_canonical_json().unwrap();
assert_eq!(canonical, r#"{"searchableAttributes":["title"],"synonyms":{"cup":["mug"],"mug":["cup"]}}"#);
```

Send settings to `PATCH /indexes/{indexUid}/settings`. The canonical JSON can also be passed to a caller-selected hash function. Synonyms exported from the expander retain their direction and use phrases of up to three words.

Implement `IndexCompaction` on your backend to supply the index build, write fence, catch-up, swap, finish, and fence release operations. `finish` completes the successful swap and releases the fence. On a returned error once fencing starts, `compact` calls `release_fence`, preserves both errors if cleanup also fails, and leaves index lifetime to the backend.

```rust
use oxiquery::meilisearch::{CompactionError, IndexCompaction, IndexUid};

async fn rebuild<C: IndexCompaction>(
    backend: &C,
    live: &IndexUid,
    candidate: &IndexUid,
) -> Result<C::Report, CompactionError<C::Error>> {
    backend.compact(live, candidate).await
}
```

## WebAssembly

Enable `wasm` for JavaScript bindings. The library compiles with `no_std` + `alloc`. Build the standalone browser artifact with the default `std` feature for the allocator and panic handler. Use the `wasm-bindgen` CLI version that matches the crate in `Cargo.lock`.

```sh
rustup target add wasm32-unknown-unknown
cargo install wasm-bindgen-cli --version 0.2.130 --locked
cargo rustc --locked --target wasm32-unknown-unknown --release --features wasm --crate-type cdylib
wasm-bindgen --target web --out-dir pkg target/wasm32-unknown-unknown/release/oxiquery.wasm
```

Serve this module from the same HTTP origin as the generated `pkg` directory.

```html
<script type="module">
  import init, { fold, normalize, tokenize, repairLayout, planQueries } from './pkg/oxiquery.js';
  await init();

  console.log(fold('Cafés Қала'));       // cafes кала
  console.log(normalize('Cafe\u0301'));  // Café
  console.log(tokenize('Café, Қала'));    // ['Café', 'Қала']
  console.log(repairLayout('Ghbdtn'));    // Привет
  console.log(planQueries('Running'));   // Ordered query lane text
</script>
```

## Build and verify

Rust 1.88 or later is required. Install the WebAssembly target before running the full verification recipes.

```sh
rustup target add wasm32-unknown-unknown
just check
just test
just verify
cargo check --locked --no-default-features
```

Run the microbenchmarks in release mode. The harness reports measured calls, mean nanoseconds per call, input MB/s, and the p50 and p95 of batch averages. WASM rows time the Rust functions on the host.

```sh
cargo run --locked --release --example bench --all-features
```

To compare every word in the official English and Russian Snowball data, check out [snowball-data at 019921c](https://github.com/snowballstem/snowball-data/tree/019921c3a41c2b70063ee3feb215a00c8e594597) outside this repository and run:

```sh
cargo run --locked --example snowball -- /path/to/snowball-data
```

This compares 49,785 Russian and 42,649 English entries against their expected stems.

## Credits

Built by [NDDev](https://nddev.ai). If you use oxiquery, credit NDDev and link to the [repository](https://github.com/NDDev-Technocracy-OpenNetwork/oxiquery). The crate is Apache-2.0 licensed. See [NOTICE](NOTICE) for the Snowball license and attribution.
