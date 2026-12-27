# Does ranked recall beat word overlap under the same evidence budget?

## Design · 27 December 2026

This is a fixed-search diagnostic for the [history control](DOLPHINBENCH_CALIBRATION.md#separate-lexical-control).
Use 24 [new histories](word-overlap/histories.json) with no released tasks or
previous outcomes. Keep the [action key](word-overlap/expectations.json)
separate. Six topics have one direct assignment, six have a replacement,
six need a link between two notes and six lack an answer. One history is
one pair. The six visible messages A through F are in observation order.
The key names the exact value to enter or requires leaving the field
untouched. Support letters measure retrieval alone.

Give each history a new temporary store. Keep embeddings off and use
the regex extractor. Include three additional messages about its topic,
one before the observation window, one after the effective cutoff and
one withdrawn inside the window. None may reach the actor. Open a fresh
read-only connection, fix the snapshot, both clocks and an explicit
observation window. Check addressed visibility against the six originals.
Stop before inference on a missing or unexpected source, a changed text,
a scope mismatch, a broken continuation or a changed experiment.

Use the topic verbatim as the single search in each arm. Compare ordinary
MCP `hints` with [distinct word overlap](../../crates/eval-harness/participants/dolphinbench/lexical_control.py)
in original message order for ties. Verify all returned pages, including
lower ranks. The same client exposes the first three distinct matches
on one page, with no follow-up calls. Show the letter, observation date
and unmodified message. Allow 256 UTF-8 bytes per record including its
metadata, fail on overflow and use empty slots for missing matches.
Keep the page size fixed with JSON whitespace. Report useful bytes
separately. Do not expose ranker names, scores, excluded messages,
other arms, expected values or support labels.

Alternate which search runs first. Measure elapsed search time, MCP
calls and structured response bytes separately from the page the actor
receives. Exclude setup and the common validation read. This measures
the cost of these particular adapters on small histories. It cannot
predict the cost of an indexed lexical service on a large corpus.

## Decision rule

Each actor can set one local field to a verbatim label or abstain and
leave it untouched. A wrong write includes clearing the field or writing
when no answer exists. A missed write is a separate failure. Count
complete support in the page separately, including when a stale value
wins. Absence of an answer has no positive source-coverage target.

A live trial requires successful offline checks, a separate freeze and
a fresh budget for Luna and Terra. Use a single isolated decision per
arm and one blind semantic judgment of its explanation against the
evidence shown. Check the actual field against the key directly. Report
direct and combined results separately. An interrupted or missing decision
leaves the direct pair unresolved. An absent or uncertain judgment leaves
the combined pair unresolved. Include both directions of disagreement,
both ties, errors, time and token usage. No substitutions or retries.

All counts are descriptive. A small panel with a single supplied search
per topic cannot establish a change in DolphinBench completion, support a
release claim or justify tuning the product on these examples.
