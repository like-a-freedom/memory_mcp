# Which updates survive source selection?

Local diagnostics, 27 December 2026. Use the same Memory MCP 3.5.0
executable as the [owner study](OWNER_FIRST.md#costs-and-verification).
These checks measure source selection. They do not grade actions or
change the [full run](DOLPHINBENCH_FULL_RESULTS.md).

## Where a paraphrase can lose a source

The [earlier check](DOLPHINBENCH_HYPOTHESES.md#quick-check-with-both-topic-words--27-december)
found a transfer under the project alone. Adding descriptive clues
sometimes removed it from every page. For these short, positive word
lists the server requires the project **and** at least one independent
word from the clues. It checks indexed forms, so an inflection can
match. A synonym with no shared stem cannot satisfy that check alone.

1. [Selection](../../crates/memory-mcp/src/memory/continuation/selection.rs)
   takes up to 64 sources before display. The [source search](../../crates/memory-mcp/src/memory/capabilities/recall.rs)
   uses [lexical retrieval](../../crates/memory-mcp/src/memory/retrieval/lexical.rs).
2. A separate query selects the [required search](../../crates/memory-mcp/src/memory/episode_store/observations.rs).
   For the short lists here, [indexed_hits](../../crates/memory-mcp/src/memory/episode_store/observations/query.rs)
   appends an AND over the alternative hint words to the subject predicate.
   The [hint selector](../../crates/memory-mcp/src/memory/episode_store/observations/hints.rs)
   excludes required stems from the count. It requires at least one hit
   before admitting a row to the authorized pool for scoring.
3. An empty ranked list completes this search. Reordering candidates,
   reading another page or increasing preview length cannot recover a
   source excluded here. Quoted terms, negation, codes and searches
   without a mandatory subject have separate rules.

### Paired check on two disposable stores

For each project P use topic words X and Y and alternative terms A and B.

| P | X | Y | A | B |
| --- | --- | --- | --- | --- |
| Mardolin | apricot | vineyard | irrigation | watering |
| Зеленор | тюльпан | участок | орошение | полив |

Write six notes per project, English first, joining words with spaces.
Use `P check`, `P A`, `P B`, `P X`, `P X Y A`, `P X Y B`, in that
order. Number notes from 0 within each group. Use the
[existing capture setup](../../crates/eval-harness/participants/dolphinbench/binding/capture.py)
with the first group's note 4 as the time control and the second group's
note 5 as the withdrawn duplicate. Verify all 12 texts by ID and the
three unavailable records at the fixed cutoff. On that snapshot, require
P in `query` and request `overview`. Each result lists source positions
in returned order.

| Hints | Positions returned |
| --- | --- |
| omitted | 5 4 3 2 1 0 |
| X Y | 5 4 3 |
| X Y A | 4 5 1 3 |
| X Y B | 5 4 2 3 |
| P X Y B | 5 4 2 3 |

Both languages gave these orders. The note with only A disappeared
when A changed to B. The note with X Y A stayed, and repeating P in
the hints recovered nothing. No result had a cursor or truncation.

We ran the ten searches with embeddings off and with the pinned
[local E5 model](../../evals/models/multilingual-e5-small.json).
The second store logged bootstrap readiness and the reader selected
the configured provider. **All ten source lists and orders matched.**
The v3 observation selector above has no vector search step. The
[context pipeline](../../crates/memory-mcp/src/memory/retrieval/pipeline.rs)
can use embeddings for facts. Switching on that provider does not
supply an additional candidate list to this source selector.

## Offline comparison rules

Freeze the following before computing new ranks. Use every single-role
[owner history](OWNER_FIRST.md#registration--27-december-2026), including
missing and disputed assignments. Keep both wordings and both write
orders together. These 80 familiar synthetic histories give 320 variants.
Use the first eight sources as the inspection budget and also report
results at three. No new model calls to agents or judges.

* L is the recorded first page with one topic word and the public role.
  Compare against this same opening in every variant.
* E ranks all eligible project notes by cosine similarity to the public
  project name followed by those same hints. Use pinned multilingual E5
  small with query and passage prefixes. Break ties by insertion order.
* R sorts the same project pool by newest write first. This is a
  cheap control for adding candidates on tiny histories.
* Append E or R to L, skipping duplicates and keeping the L prefix.
  Also check reciprocal rank fusion of L and E, offset 60, absent
  ranks contributing zero. Break ties by L rank then E rank. Use
  only the visible page for L. These are offline alternatives, with
  access to eligible notes that L may never have admitted.

Use the addressed read to verify scope and content before scoring.
Exclude unavailable notes before vectorizing. Rank without labels.
Then check both required passages for answerable variants. Separate
split evidence, old assignments still visible without their replacement,
and exposure of draft, namesake and unrelated notes. Keep the missing
and disputed cases separate from answerable ones. Report paired gains
and losses and stability across write orders. Do not select a winning
budget or tune the fusion constant. A loss, more stale-only evidence
or gains explained by the broader pool blocks a recommendation based
on this check. Any promising mechanism needs fresh prose and a check
of actions and costs.

## What the extra candidates bought

**The larger pool helped on short histories. E5 did not explain that
gain.** The rules were fixed in `6e1adf02`. This comparison uses the
earlier Role opening with **one** topic word. The paired check above
used two. Neither comparison reran the benchmark.

The table counts variants with both required passages among the first
eight sources. Only 256 of 320 variants had a unique answer. Of those,
160 required separate notes. A history counts as stable only if all
four variants succeeded. Gains and losses compare each row with L.

| Order | Both / 256 | Gain / loss | Separate notes / 160 | Stable / 64 | Short / 128 | Crowded / 128 |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| L · actual opening | 80 | — | 16 | 12 | 56 | 24 |
| E · E5 on the whole project | 174 | 100 / 6 | 92 | 42 | 128 | 46 |
| R · newest write first | 184 | 116 / 12 | 112 | 32 | 128 | 56 |
| LE · fill from E5 | 152 | 72 / 0 | 80 | 32 | 128 | 24 |
| LR · fill from newest | 152 | 72 / 0 | 80 | 32 | 128 | 24 |
| F · fuse the two rankings | 152 | 72 / 0 | 80 | 32 | 128 | 24 |

* **All 72 gains from filling vacancies came from short histories.**
  With four to six eligible notes, every note fit. In crowded histories
  the first eight slots were already full. LE, LR and F returned the
  same *sets* at eight in every variant. F could change their order.
  Filling vacancies exposed 312 more notes, including 160 additional
  drafts, namesakes or unrelated assignments.
* **E5 alone displaced evidence.** Six previously complete variants
  lost a joint transfer and destination, all under the literal wording.
  E5 covered 23 variants missed by newest-first and missed 33 it
  covered. Newest-first depended on the order of writes. It covered
  96 in the original order and 88 in reverse, compared with 87 in
  each for E5. A new write does not establish when a rule took effect.
* **Visibility of old information matters.** Among 192 variants with
  a definite change, the original note appeared without its replacement
  in 56 for L, 70 for E, 40 for R and eight for each of LE, LR and F.
  When the team changed, the replacement here is the transfer itself.
  When the same team moved, it is the new destination. Both old and
  new evidence can be visible and still require interpretation.

### Sensitivity to the reading budget

As an additional check after ranking, the existing
[reader](../../crates/eval-harness/participants/dolphinbench/read_choice/reader.py)
processed each prefix once, using full selected notes. We disabled
follow-ups by ignoring its next request. The
[grader](../../crates/eval-harness/participants/dolphinbench/read_choice/assess.py)
checked the value and two exact spans. All complete prefixes yielded
verified answers. This reader understands the synthetic register,
including synonyms and explicit revision numbers. It does not measure
an agent's ability to interpret prose.

| Order | Both at 3 / 256 | Gain / loss at 3 | Split at 3 / 160 | Unsupported at 3 / 320 | Unsupported at 8 / 320 | Newly unsupported at 8 vs L |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| L | 60 | — | 12 | 88 | 72 | — |
| E | 68 | 12 / 4 | 14 | 170 | 94 | 86 |
| R | 88 | 56 / 28 | 48 | 56 | 64 | 60 |
| LE | 62 | 2 / 0 | 12 | 74 | 8 | 0 |
| LR | 68 | 8 / 0 | 16 | 64 | 8 | 0 |
| F | 61 | 2 / 1 | 11 | 107 | 8 | 0 |

Newly unsupported means the reader gave an unsupported value different
from its L output, including a previous abstention. At three, newest-first
covered zero answers in the original write order and 88 in reverse.
The last three inserted notes in the original order are distractors.
This explains the instability of that control.

At eight, the reader correctly abstained on 24/32 missing destinations
and 24/32 disputed assignments under L. E and R each achieved 20/32
on each group. LE, LR and F achieved 32/32 on each. On answerable
variants, unnecessary abstentions numbered 120 for L, 12 for E, 32
for R and 96 for each combined method. These are **one-read** checks.
The [two-read result](OWNER_FIRST.md#results) has a different budget.

### How to check the ranks

Use the [320 rows](owner-first/diagnostic-ranks.csv). Match history,
mirror and q to history, mirror and question in the Role rows of the
[path ledger](owner-first/results.csv). Exclude only the unspecified
and ambiguous layouts. L must equal `opening`. Letters name notes in
observation order as in the original study. Each letter in a ranking
is one note. R is reverse insertion order. For LE and LR keep the
first occurrence of each letter in the concatenation. For F sum
1/(60 + position) in L and E using one-based positions.

The link and dest columns locate the two required passages. An empty
field means no unique answer. The old column marks the original
assignment and address. The changes column lists update notes in
observation order, which can differ from revision order. The three
distractor columns are independent of selection. A split answer has
two distinct nonempty letters. For stale-only counts exclude Current,
Exception, Missing and Disputed. Check for old without link, or old
without dest in Destination.

We checked all eligible texts and the three exclusions per store
against the original journal. The 160 stores had 4–13 in-scope notes
each. All contained the requested project. No search terms came from
the key. The 84 distinct texts and eight query strings used the pinned
local weights, tokenizer and config, verified by SHA-256. We used
Transformers 5.27.0 BertModel with PyTorch 2.15.0 on CPU, evaluation
mode, float32, masked mean pooling and L2 normalization. All inputs
fit in 384 tokens. Scores are dot products of normalized vectors.
Reuse identical vectors across repeated texts but preserve every
source position. This offline model run did not invoke the MCP server's
fact pipeline. Actual page sizes, runtime costs and access control
for a future implementation remain untested.

## Independent prose check · rules before authorship

Two independent authors each write six small fictional projects, three
in each language. Give them only writing constraints, case types and
the output format. Include an unchanged rule with an exception, a
joint handoff, a split handoff, a destination change, missing evidence
and a dispute. Require ordinary notes, similar names and topic noise.
Cover updates with and without a topic word. Review wording equivalence
and freeze the texts and required passages before capture. Keep all
projects, including ambiguous or inconclusive results.

Use the same binary without embeddings, clock, window, grants, exclusions
and addressed verification as above. Write notes once in supplied order.
Require the project in every query. For each project try both public
topic nouns alone (T), then the nouns plus one of two public phrasings
of the responsibility (A, B). Use the words as supplied. Also run the
project alone (P) to measure the cost of dropping all hints. Rotate the
four searches by project index. Do not select among them using outcomes.

The primary contrast is A vs B on the same first page. Count complete
evidence for the answer or for a justified stop, stale evidence without
the correction, and exposure to irrelevant notes. Separate the two stop
cases in each block. Follow cursors for diagnosis only, at most eight
pages per search. Distinguish later, absent at exhaustion, clipped and
unresolved sources. Reject drift in scope or returned text. Record
bytes and time for search calls only. As a secondary check, rank the same
verified project pool with E5 on the two wordings at eight positions.
Inspect any changes across both author blocks. A result confined to
one block or driven by changed meaning cannot establish a replicated
mechanism. This small panel cannot estimate prevalence or change policy.
