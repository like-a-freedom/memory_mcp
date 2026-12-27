# Can one page cover different parts of a request without losing the correction?
Type: task
Label: wayfinder:task
Status: resolved
Assignee: like-a-freedom
Blocked by: 25

## Question

[Existing selections](25-archive-ranking.md) sometimes contained a
missing link. The [score decomposition](24-hint-scoring.md) found
competition from repeated matches. Does a page that covers different
parts of a request expose more complete evidence under the same limit?

## First, check whether the signal exists

Use new synthetic inputs, with the original retrieval path and no new
policy. Separate requests containing two distinct clauses from one
broad phrase. In an isolated store count how often later eligible
sources add a query term or adjacent pair missing from the first page.
Track whether the missing evidence adds such a clue, only repeats an
already covered clue, or introduces words absent from the request.
Use the same count for distractors. If there is no repeatable way to
distinguish useful additions from noise on both languages, stop there.

## Only if the signal survives

Before any comparison freeze one deterministic ordering against
the current score order. Both must share the same 64 candidates,
first source, access, explicit terms, observation window, snapshot,
call count and text budget. Use compact matching statistics, never
a second hydration of the entire pool. Never select by labels.

Use independently written fresh histories, including corrections that
differ by one number, a late import of an obsolete note, an essential
phrase, misleading rare words, a split handoff, an exception and a
dispute. Include no-answer controls. Require better verified evidence
in both languages and both write orders. Reject any lost verified
link, new unsupported choice or old value without its correction.
Report time, bytes and calls. Do not mix this with widening eligibility
or issuing another search. Any client or agent trial is separate.

## Answer

**Stop before reordering.** Only one project per language met the
[signal criterion](../../../docs/evals/COMPLEMENTARY_EVIDENCE.md#primary-comparison).
The archive did not support relying on the signal either. Keep the
existing order. No variant was chosen from these outcomes.
