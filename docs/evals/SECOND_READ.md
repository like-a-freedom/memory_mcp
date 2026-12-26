# Which second read supplies a missing condition?

## Registration · 27 December 2026

This local diagnostic uses [six independent requests](second-read/requests.json).
Each names two requirements and an anchor. Freeze these before writing
queries. One author writes the synthetic notes, decisive passages,
obsolete values and wrong targets. A different author writes queries
from the requests alone. Neither sees the other's work. Freeze both
before the first search. No released task, model, answer key or search
score supplies input to either author.

Use the ordinary 3.5.0 stdio server with regex extraction and embeddings
off. Build a disposable store per history. Check exact addressed readback
under a read-only grant outside the comparison. Hold observation scope
fixed. Never use a source handle, hidden date or expected value to find
a passage. Never show labels to the server or search policy.

### Factorial controls

For each request, put the rule and condition together, split them,
replace the second note with an independent restatement, or omit the
condition entirely. Repeat with short and extended prose. Keep a
confusable target and an inapplicable alternative in every history.
Use a regular detail limit of 300 Unicode scalars (`brief`). In the
combined long note place the condition after the supporting prose.
Record actual cursor availability, never infer it from length.
Reverse the order of the two needs on the split histories as a separate
diagnostic. This gives 48 main comparisons and 12 reversals on the
same six requests. These are dependent examples, not population samples.

### Fixed policies

Use one common strict opening for the first need. The next need is
known from the request before reading. Compare stopping immediately,
refining with the required anchor and optional clues for the next need,
a strict paraphrase of the whole request and following the offered
cursor alone. Without a cursor the last policy stops. For a reversal
start with the condition and look for the rule. All search terms come
from the public requests or their paraphrases. Never relax the anchor.
No scoring label determines whether to read, which query to send or
how to filter results. Always include empty and already complete openings.

Each path may receive two replies and at most 16,384 UTF-8 bytes of
compact, unescaped-Unicode `structuredContent` in total, including
metadata and repeated text. Reject the entire experiment on overflow,
refusal, scope drift or unverifiable excerpts. Preserve the opening
snapshot and clocks. Rotate the order of second reads and report
observed bytes and elapsed time. The common opening counts on every path.

### Outcomes fixed in advance

At the cutoff before any action, check the exact annotated passages
against visible Unicode ranges, including previews. Combine contiguous
or overlapping ranges only within the same source. Count each need
once, including equivalent evidence. Report both needs visible,
newly complete evidence, missing conditions, empty openings, and
exposure to wrong targets or inapplicable alternatives. Break out
absent conditions by actual cursor availability. Keep old results in
the evidence set. Never infer a decision from a match. No agent selects
an answer or acts, so wrong actions and abstentions are unmeasured.

An approach worth testing on new tasks should recover more complete
evidence than stopping without newly exposing wrong targets or stale
alternatives. A mixed result warrants a narrower investigation. Do not
change retrieval, prompts or built-in guidance from this diagnostic.

### Additional controls before execution

After freezing the two authors' files, inspection showed that all six
wrong-target notes omit the required anchor. Keep them and add a second
wrong target sharing the anchor, authored without access to queries.
Score both as a wrong-target exposure. Report any visible passage from
either wrong target or the inapplicable alternative, even a fragment.

The whole-request paraphrase changes both the topic and which words
are required. Add a strict search for the next need with the **same**
words as the optional clues, still requiring the anchor. This separates
the choice of words from making them optional. Report all five paths,
including stopping. Do not select or rewrite any query after inspection.

## Sensitivity checks registered during execution

Static review identified two confounders before we inspected outcomes.
Preserve the original arm names and all original responses. In the
[recall contract](../superpowers/specs/2026-12-13-agent-memory-interface-design.md)
`query` can return related text when the strict selection is empty,
even with `include_partial: false`. Consequently `strict` and `whole`
mean **query-only requests** in the raw rows, including the opening.
They cannot by themselves isolate term optionality.

Recount evidence under a strict acceptance rule, ignoring every
`partial_match` item or preview before combining ranges, from either
read. Keep the original calls, bytes, times and returned distractors
for exposure. Separately count any partial results and pages marked
`partial_matches_only`. This measures what a caller could accept under
that rule. It cannot predict how the server might have filled vacated slots.

The original write order puts distractors first. Mirror the entire order
for every history. Add a negative control for split histories in both
orders by replacing just the qualifier with an independently authored,
unrelated detail on the same target, at equal Unicode and UTF-8 length.
Preserve context, queries and limits. Compare like histories by family,
length and order. The original absent histories have one fewer note and
cannot by themselves isolate absence. Keep all supplemental results
separate. Run supplemental stores concurrently for correctness checks
only. Do not pool their times with the serial run.
