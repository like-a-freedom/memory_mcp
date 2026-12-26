# Independent quotation controls

On 27 December 2026, both local builds returned the same sources in the
same order in all 84 synthetic cases. Straight prose quotes reduced
the selection from seven complete sources to two. The simulator and
language model were absent. This isolates a server behavior but gives no
estimate of its effect on task completion.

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
| 3.5.0 built from master | `a109b80d0055e6a757b14d705f1e0956fe1d775d88717445812ed217fd5fb44b` |

These are local debug builds. The earlier executable is distinct from
the one frozen for the December 25 full run.

## Design and observations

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
The [skill](../../skills/memory-recall/SKILL.md) already warns about straight
quotes matching punctuation elsewhere. Keep the existing unordered all-term
contract. The proposed change treats paired prose quotes as delimiters
regardless of the source's punctuation. Keep strict matching for unmatched
delimiters until separate examples establish a safe change.

A future punctuation change must pass the controls on its own pinned
binary. Require consistent English and Russian prose results across all
three styles, no new omitted term, unchanged required-code boundaries and
no reversed exclusions. Preserve internal code punctuation. This diagnostic
leaves performance, large histories, temporal selection, withdrawal,
concurrency and task completion untested.
