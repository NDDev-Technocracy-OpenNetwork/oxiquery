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

## Build and verify

Rust 1.88 or later is required. The default feature enables std. Disable default features for an alloc-only build and enable serde for serialization of query plans and index terms.

```sh
just check
just test
just verify
cargo check --no-default-features
```

To compare every word in the official English and Russian Snowball data, check out [snowball-data at 019921c](https://github.com/snowballstem/snowball-data/tree/019921c3a41c2b70063ee3feb215a00c8e594597) outside this repository and run:

```sh
cargo run --locked --example snowball -- /path/to/snowball-data
```

This compares 49,785 Russian and 42,649 English entries against their expected stems.

## Credits

Built by [NDDev](https://nddev.ai). The crate is Apache-2.0 licensed. See [NOTICE](NOTICE) for the Snowball license and attribution.
