# Independent quotation controls

On 27 December 2026, straight double quotes in a search hid five of seven
complete sources on both original builds. The [revised server](#revised-server)
found all seven in English and Russian. These local checks exercised
public memory tools without a simulator or language model. The effect on
completed tasks remains unknown.

## Reproduce

```sh
PY=target/dolphin-p0/venv/bin/python
P=crates/eval-harness/participants/dolphinbench
"$PY" -B "$P/quote_probe.py" --plan
"$PY" -B "$P/quote_probe.py" --binary target/debug/memory_mcp \
  --output target/quote-controls-current
```

The output directory must be new. The diagnostic uses the existing bounded
stdio MCP transport, clears the child environment, disables embeddings,
selects regex extraction and creates a new temporary embedded database.
It does not read an existing database or use models, paid APIs or benchmark
history. Temporary database files are removed after the process closes.
`plan.json`, `tools.json`, `receipts.json`, `visibility.json` and
`results.jsonl` retain the synthetic design, tool schemas, receipts,
addressed reads and complete first/repeated search pages.

| Local executable | SHA-256 |
|---|---|
| 3.4.0 before the version bump | `98b7e743a04d991858a234bc253e8cd9dcfbe0475453be50a886bed6c2bef75c` |
| 3.5.0 before the fix | `a109b80d0055e6a757b14d705f1e0956fe1d775d88717445812ed217fd5fb44b` |
| 3.5.0 with the fix, `37973292` | `84e1347ea1d27ec77c7550d3f02f9c9c95d32ed425a3b81cc9a557e73cd7b826` |

These are local debug builds. The earlier executable is distinct from
the one frozen for the December 25 full run.

## Design and observations

The two original builds agreed on membership and order in all 84 cases.
The following table describes those builds.

The original six-source check used `West orchard fence lighting permit.`
in four variants with plain, straight, curly and guillemet delimiters
around `fence lighting`. Two copies of `Lighting south of the orchard fence
needs a permit.` differed only in straight quotes around `orchard`.
In both fields, `orchard "fence lighting" permit` matched just the two
sources containing straight quotes. Curly quotes or guillemets in the
request matched all six. The expanded check below uses new text.

The 46 new English and Russian sources cover complete
prose, three one-term omissions, reordered prose, repetition, identifiers
and five separate negation markers. Every source was read back by ID and
matched its original content exactly before search. One snapshot pins all
84 search cases (21 cases × two languages × `query`/`hints`). We repeated
each search, following all cursors. This required 176 search page calls.
All 84 repeated selections had identical membership and order. The two
languages had identical membership patterns after removing the language
prefix. Counts below are per language, including all pages.

| Search | `query` hits | `hints` hits | Observed selection |
|---|---:|---:|---|
| Plain four-term prose | 7 | 10 | All complete variants plus three omissions for hints |
| Straight paired prose quotes | 2 | 2 | Straight-quoted phrase and reordered source quoting another word |
| Curly or guillemet paired prose quotes | 7 | 7 | Exactly the seven complete variants |
| Repeated plain term | 7 | 10 | Same membership as plain with one occurrence |
| Repeated term inside straight quotes | 2 | 2 | A single occurrence still suffices |
| Straight quoted phrase containing an absent token | 0 | 0 | No silently optional missing term |
| Unbalanced straight quote, either end | 2 | 2 | Accepted with the same selection as paired straight quotes |
| Unbalanced curly/guillemet quote, either end | 7 | 7 | Accepted with the same selection as the respective paired style |
| Exact code, plain or outer fullwidth brackets | 3 | 7 | Only hints returns four additional wrong codes |
| Straight quoted code | 3 | 3 | All correct code boundary variants, no wrong codes |
| Each tested negative marker | 1 | 1 | Only its own negative control |

English prose is `lagoon crane inspection checklist`. Russian is
`лагуна кран осмотр журнал`. Source variants quote `crane inspection` /
`кран осмотр`. One reordered variant quotes only `lagoon` / `лагуна`.
Thus a straight quote elsewhere in a source changes selection even when
it does not enclose the requested phrase. Plain and other quote styles
admit reordered clauses. Quotation gives no ordered-phrase guarantee.

The code is `QZ-7(3)`. Correct forms include the bare code,
`model:(QZ-7(3)),ready` and `reading="QZ-7(3)",ready`.
Negative controls are `QZ-7(3)0`, `QZ-7(3)/B`, `QZ-8(3)` and `QZ-7(4)`.
Quoted codes therefore behave differently from quoted prose in this corpus.
Plain hints are optional discovery clues. Returning wrong-code leads there
does not establish a literal-match defect. Required identifiers belong in
`query`, followed by verification of the returned text.

Negative markers are `not`, `no`, `never`, `without`, `except` and
`не`, `нет`, `никогда`, `без`, `кроме`. These minimal lexical controls show
preservation of the marker. They leave negation scope, indirect speech
and logical equivalence untested. Every hints page carries `search_hints`.
Verify each condition against the text. `unversioned_sources` limits every
selection.

## Attribution and contract decisions

The straight-prose quotation difference reproduces through public memory
tools without a simulator or generated client. It cannot be attributed
solely to either. This does not identify which historical task losses it
caused. Confusing optional hints with a mandatory identifier is a distinct
caller error. The required-code controls here did preserve boundaries.

The [contract](../superpowers/specs/2026-12-13-agent-memory-interface-design.md)
requires all terms for double quotes and does not promise phrase order.
The [recall skill](../../skills/memory-recall/SKILL.md) explains when to
use plain hints and when to require every term. Check the original text
before inferring the scope of an exclusion.

## Revised server

The original 3.5.0 evidence and the revised binary used the same 46
sources and 84 cases. The probe checked each stored text by ID, pinned
the time boundaries and followed all cursors twice. Each build used 176
search page calls. Repeated reads preserved order and membership.

| Comparison with the original 3.5.0 build | Cases | Result |
|---|---:|---|
| Straight pairs with or without a repeated word | 8 | Two hits became seven. All seven matched the typographic controls in order |
| All other searches | 76 | Identical membership and order, including unmatched marks, omitted terms, codes, plain hints and negatives |

The index treated a straight quote anywhere in the source as a required
term. The change removes balanced, word-bounded straight delimiters from
the index input. The original terms still govern literal checks and
partial matching. The server uses the same queries, limits and visibility
rules. No wider fallback or extra read is needed.

The [MCP regression tests](../../crates/memory-mcp/tests/agent_contract/quoted_prose.rs)
also cover whole-field quotes around an alias, a leading mention marker,
Unicode expansion inside a name, exact separators after that name,
optional hints beside a required query and explicit partial expansion.
Withdrawing a source between pages invalidated its cursor.

### Mixed conditions

We ran a second matrix on both 3.5.0 binaries. Each used a fresh database,
26 sources, direct text checks by ID and 54 searches, repeated on one
snapshot. The test compared each complete set of returned IDs with the
expected set. Both builds used 108 search pages. Every hints page carried
`search_hints`.

| Measure | Before | Revised |
|---|---:|---:|
| Searches with exactly the expected sources | 36/54 | 54/54 |
| Expected source appearances returned | 212/288 | 288/288 |
| Unexpected source appearances | 0 | 0 |

Only the 18 straight-quote searches changed. Each source can contribute
to several searches. The 76 recovered appearances are repeated retrievals.

To reconstruct the matrix, store these English texts, each ending in a
period. Repeat in Russian by replacing `mesa valve service roster not
delayed ready type` word for word with `плато клапан сервис реестр не
задержан готов тип`. Keep the code and punctuation.

| ID | Text before the final period |
|---|---|
| a | `mesa valve service roster PV-6(2)` |
| b–d | As in a, with `valve service` inside straight, curly or guillemet quotes respectively |
| e | `service "mesa" valve roster PV-6(2)` |
| f | `mesa valve service roster type:(PV-6(2)),ready` |
| g–i | As in a, omitting `service`, `roster` or the code respectively |
| j | As in a with `PV-6(2)/C` in place of the code |
| k | `mesa not valve service roster PV-6(2)` |
| l | `mesa valve service not delayed; roster PV-6(2) ready` |
| m | As in k, omitting `service` |

Run each row in both languages and all three quote styles. For the first
four rows send the string once as `query` and once as `hints`. For the last
row supply both fields together. Use `detail: "full"` throughout.

| Search | Expected IDs in the selected language |
|---|---|
| `mesa "valve service PV-6(2)" roster` | a–f, k, l |
| `mesa "valve service" "roster PV-6(2)"` | a–f, k, l |
| `mesa "not valve service" roster PV-6(2)` | k, l |
| `mesa not "valve service PV-6(2)" roster` | k, l |
| `query` = `PV-6(2)`, `hints` = `mesa "valve service" roster` | a–f, k, l |

Both k and l contain the negative marker. In l it modifies a different
word. A lexical hit alone cannot tell an agent which action is permitted.
These controls leave large histories, performance, concurrency, temporal
reasoning and task completion unmeasured. Historical grades stand.
