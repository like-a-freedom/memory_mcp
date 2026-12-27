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
