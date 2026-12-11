# Alias evidence and native-reader follow-up — 2026-12-09

This user-authorized follow-up preserves the original stage verdict and all
previous attempts. It tests a concrete ambiguity observed in the native reader:
Transit 82 resolved to Elena Vale, and the two correct source episodes were
returned, but the response did not state the identity binding. Readers in the
prior diagnostic abstained rather than attribute the episodes to the alias.

## Repair and product checks

A public ingest → extract → resolve → recall regression reproduced the missing
binding before the change. Linked episode fallback evidence now includes
`provenance.resolved_subjects` when the query subject matches the resolved name
and the entity was actually extracted from that episode. The field identifies
the entity, canonical name and matched name. It does not convert an episode into
a canonical fact. Episode entity IDs are limited to that episode's extraction
projection. Access, time and budget checks remain in force.

Public regressions cover the binding, a different-person negative and a time
window negative; existing access tests remain applicable. The source-recall
target passed 19 tests. The original source profile, using locally initialized
Anno and E5 assets, passed 24/24 with zero foreign or invalid results; all
selected evidence was episode fallback. The original temporal and authority
profiles passed 8/8 and 4/4 respectively. These repeated conditions represent
four source task families, not 24 independent populations. Temporal and
authority retain their original regex/disabled-embedding profiles.

Actual compact MCP and CLI responses contain both required Transit 82 source
episodes and the matching identity binding. These checks establish delivery,
not autonomous reader success. The optional reranker may still discard
alias-only sources; historical revision retrieval is a separate path, and
selection before access/time filtering can limit recall. No general accuracy or
independent benefit claim follows from these checks.

## Native Codex CLI diagnostic

After the final build, a fresh prospective registration ran all 24 scheduled
previous/current conditions once with `gpt-6-luna`, native MCP/CLI tools and a
60-second case budget. All 24 answered; 13 satisfied the automatic operation
criteria and 18 met the final word limit. Receipt replay verified source and
binary hashes, trace/event consistency, and no outside-host events. Primary,
unblinded semantic review checked each answer against the frozen oracle and
bound each review to the trial hash.

| Block | Previous | Current | Required current |
| --- | ---: | ---: | ---: |
| Regression | 4/6 | 4/6 | 6/6 |
| Fresh | 0/6 | 0/6 | 6/6 |

No matched previous full pass was lost in this run. Both blocks **FAIL** the
registered threshold. In the previous MCP alias condition, the reader used the
new binding and correctly named both attributes and sources, but exceeded 60
words. In the current MCP alias condition its query returned no matching
context and it abstained. Both CLI alias conditions used unsupported host
actions and did not retrieve the sources. Other failures included invalid tool
arguments, omitted canonical/fallback classification and word-limit overruns;
a later successful call does not erase an earlier process failure.

This diagnostic is **not the original fixed-JSON participant qualification**:
native tool schemas were exposed up front, and the original per-inference
20-second, 384-token, temperature-zero and zero-retry settings cannot be
attested for the CLI provider. Provider-internal requests remain unknown. No
result here replaces the prior registered LM Studio failure or proves a new
participant would pass the original qualification.

## Decision and evidence

The bounded evidence-delivery repair is implemented and independently reviewed;
the autonomous reader remains a named failure, with no optimization loop
implied. D2 production inventory remains **UNMEASURED** without an attested
snapshot and comparable configurations/windows. Independent-benefit C2 remains
**NO_GO**. See the [stage closure](MEMORY_QUALITY_STAGE_CLOSURE_2026-12-09.md)
for the missing inputs and prior attempts.

The [repair receipts](../../evals/results/alias-binding-repair-2026-12-09/)
contain the public checks, intended-profile capture and independent review. The
[native diagnostic](../../evals/results/codex-native-workflow-v3-2026-12-09/)
contains frozen plans, registration, all raw trials, replay audit and the
hash-bound primary review. The [preceding diagnostic](CODEX_NATIVE_WORKFLOW_2026-12-09.md)
is retained separately.

After model cleanup, the workflow/admission suite passed 101 tests and the
source grader passed 11. The eval-harness suite passed 1002 tests with 28
ignored; the main crate suite passed 2900 with 51 ignored. Workspace clippy
completed with zero warnings, and format and diff whitespace checks passed.
The first combined Python command used the wrong working directory for the
source grader; its import error was corrected by running that suite from its
own directory, with all 11 tests passing.

## Reader and host repairs — 10 December 2026

The native eval host now passes through the product's MCP tool descriptions
and accepts the CLI's actual root help flags. CLI help shows a valid source
selection for `explain`. Raw MCP receipts are flushed to the trial directory
as calls finish, including when a later deadline interrupts the participant.

`explain` now reports `provenance.evidence_kind` for a visible episode.
It reports `canonical_fact` when the stored fact belongs to that episode,
`episode_fallback` for its matching fallback ID, and `source_only` for
inspection without either binding. The public regression includes an unrelated
fact ID and an unavailable source. The shipped skills explain how to join an
alias binding to the original source by episode ID and how to distinguish a
complete citation window from a verified quote.

| Native diagnostic | Answered, both arms | Regression, previous / current | Fresh, previous / current |
| --- | ---: | ---: | ---: |
| [First repair run](../../evals/results/codex-native-workflow-v4-2026-12-10/primary-review.json) | 22/24 | 4/6 · 4/6 | 0/6 · 0/6 |
| [Second repair run](../../evals/results/codex-native-workflow-v5-2026-12-10/primary-review.json) | 14/24 | 5/6 · 5/6 | 0/6 · 0/6 |

Both runs retain every scheduled condition. In the first run one previous MCP
pass was lost. In the second run all six current regression answers were
semantically correct. One CLI invocation omitted the closing bracket in the
JSON selection. The participant recovered and answered correctly, but its
failed operation counts under the registered rule.

Of the six current fresh conditions in the second run, the MCP alias condition
returned both required source episodes, their values and the alias binding.
The reader explicitly declined to attribute either value to the alias. The
other five conditions ended at the 60-second deadline during provider
connection errors. The previous arm had the same breakdown. Across both arms
the ten affected trials made zero participant-initiated Memory calls. One read
a skill reference. Semantic review is unavailable for those ten conditions.
The registered workflow verdict is **FAIL**. These attempts do not establish
reader accuracy on the unobserved answers.

The [offline audit](../../evals/results/codex-native-workflow-v5-2026-12-10/receipt-audit.json)
reconciles all 24 trials with events and grades. It identifies ten Codex
transport diagnostics in the recorder's catch-all event field and zero
outside-host actions. Every MCP trial retained its raw journal. The reviews
are unblinded. The participant was `gpt-6-luna` via Codex CLI.

The first [temporal comparison](../../evals/results/codex-native-workflow-v5-2026-12-10/product-checks/temporal/current-regression.json)
rejected the reader-run binary because the frozen MCP schema includes argument
descriptions. The sole schema difference was a help sentence on
`source_limit_scalars`. The final build restores the original description.
The offset requirement is documented in CLI help and the MCP skill.
The [source check](../../evals/results/codex-native-workflow-v5-2026-12-10/final-product/intended-profile/score.json)
passed 24/24 across four families with zero foreign sources or invalid cases.
The [temporal comparison](../../evals/results/codex-native-workflow-v5-2026-12-10/final-product/temporal/current-regression.json)
then passed 8/8 against the frozen baseline. The native reader scores above
belong to the binary captured before this documentation-only schema correction.
The [source-authority profile](../../evals/results/codex-native-workflow-v5-2026-12-10/final-product/authority/run.json)
passed 4/4 on the same final binary. It covers literal path and URL preservation,
an ordinary stored fact and abstention on an unknown reference.

The [final verification logs](../../evals/results/codex-native-workflow-v5-2026-12-10/final-product/)
record 1003 passing eval-harness tests (28 ignored), 2900 passing memory_mcp
tests (51 ignored), and 176 passing Python workflow, diagnostic and grader
tests. The 20-case source-recall target also ran separately. Required workspace
Clippy, Cargo formatting and diff whitespace checks passed.

## Codex CLI verification of alias retrieval

The fallback explanation claimed that the query matched the episode text even
when a declared alias was absent from that text. It now says that the source
episode was retrieved for the query. Two public regressions cover alias and
literal queries. Both failed on the old wording and passed after the repair.
All [22 source-recall tests](../../evals/results/reader-transport-followup-2026-12-10/product/reader-rationale-green.log) passed.
On the same product binary, [source delivery](../../evals/results/reader-transport-followup-2026-12-10/product/intended-profile/score.json)
passed 24/24 across four families with zero foreign sources or invalid cases,
[temporal recall](../../evals/results/reader-transport-followup-2026-12-10/product/temporal/current-regression.json) passed 8/8
and [source authority](../../evals/results/reader-transport-followup-2026-12-10/product/authority/run.json) passed 4/4.

The participant was `gpt-6-luna` through Codex CLI. Each arm ran six
regression and six fresh conditions with 60 seconds, nine host actions and a
60-word answer limit per condition. Codex delivered 13 of the 24 answers by
the deadline. The [unblinded primary review](../../evals/results/codex-native-workflow-v6-2026-12-10/primary-review.json)
records each judgment and its trial hash.

| Block | Previous skill | Current skill | Current required |
| --- | ---: | ---: | ---: |
| Regression | 3/6 | 3/6 | 6/6 |
| Fresh | 0/6 | 1/6 | 6/6 |

**Workflow verdict: FAIL.** All seven delivered current answers gave the
required values, sources and evidence status. Four also satisfied the operation
and length rules. Two fresh CLI trials first passed the query positionally.
One of these also sent malformed JSON to `explain`. Both subsequently answered
correctly. In the alias case the answer attributed Rust and Oslo to the
declared identity and cited both source episodes. The third fresh CLI answer
used 61 words. All five missing current answers had Codex connection errors.

Across both arms, ten of the eleven deadline exits had connection diagnostics.
In the eleventh, Codex emitted a final message in its event stream but its
registered output file was empty at the deadline. One other trial delivered
an answer despite connection errors. The [receipt audit](../../evals/results/codex-native-workflow-v6-2026-12-10/receipt-audit.json)
reconciles all 24 trials with their native events, checks the text of each
delivered answer and records zero outside-host actions or bridge errors.
The [registration](../../evals/results/codex-native-workflow-v6-2026-12-10/registration.json)
records which inference settings the native client could attest.

After capture, the [CLI recall instructions](../../skills/memory-cli/SKILL.md)
were updated to show the required `--query` flag at the point of use.
A [direct CLI check](../../evals/results/reader-transport-followup-2026-12-10/cli-query-syntax.json)
on a generic query reproduced exit 2 with the positional form and a successful
JSON response with the documented form. The participant scores above are for
the instructions frozen before this edit.

The [verification logs](../../evals/results/reader-transport-followup-2026-12-10/product/)
record 1005 passing eval-harness tests (28 ignored), 2900 passing memory_mcp
tests (51 ignored), and 187 passing Python workflow and source-grader tests.
Workspace Clippy, Cargo formatting and diff whitespace checks passed.

## Codex CLI after the source-binding repair

The [next capture](../../evals/results/codex-native-workflow-v7-2026-12-10/verdict.json)
scheduled 24 conditions on the repaired binary with the corrected CLI example.
Codex exited with `workspace routing discovery failed` in every condition.
The [receipt audit](../../evals/results/codex-native-workflow-v7-2026-12-10/receipt-audit.json)
found zero participant tool calls and zero delivered answers. Semantic accuracy
is unmeasured for this capture.

After service became available, an [isolated preflight](../../evals/results/codex-native-workflow-v7-recovery-2026-12-10/preflight/result.json)
returned a fresh value obtained through the registered host tool. The
[recovery registration](../../evals/results/codex-native-workflow-v7-recovery-2026-12-10/registration.json)
retains all 24 prompts, both skill versions, the binary and the budgets. Its
grader now respects the evidence class that `explain` returns. An echoed fact
ID alongside `source_only` or `episode_fallback` can establish source access
while leaving the claimed canonical fact unverified.

The [recovery capture](../../evals/results/codex-native-workflow-v7-recovery-2026-12-10/receipt-audit.json)
delivered all 24 answers within the deadline. Two reviewers each graded 12
anonymized answers against the public evidence before the skill version was
revealed. The [joined review](../../evals/results/codex-native-workflow-v7-recovery-2026-12-10/primary-review.json)
records each semantic decision, operation grade and answer length.

| Block | Previous skill, all criteria | Current skill, all criteria | Current skill, answer correct |
|---|---:|---:|---:|
| Regression | 5/6 | 6/6 | 6/6 |
| Fresh | 3/6 | 2/6 | 5/6 |

Both current alias answers exceeded the 60-word limit (80 and 102 words).
The MCP answer also declined to attribute two values to the alias despite
the inspected sources and the explicit identity binding in the assembled items.
Both current historical answers reported the correct value, source and snapshot.
The CLI trial submitted truncated JSON to `explain` before correcting it.
The MCP trial sent `name` where `read_reference` requires `path`.
Both failed the registered operation criterion. Two fresh CLI conditions that
passed with the previous skill failed with the current one. The overall
verdict is **FAIL**. These six synthetic tasks each ran through two skills and
two skill versions. They measure the Codex workflow on this binary.

## Alias and attribute retrieval through the public CLI

The [independent reproduction](../../evals/results/alias-attribute-sources-2026-12-10/baseline-cli.json)
resolved `Observer 47` to Mara Hale and stored two episodes. Mara's episode
said she tracked solar power output. Nora Lane's episode said she monitored
battery capacity. Extraction linked each person to their own episode and
produced zero canonical facts. Before the repair, `Observer 47 solar power`
missed Mara's source, while `Mara Hale battery capacity` returned both
episodes. The lowercase forms reproduced both failures.

The [repaired CLI](../../evals/results/alias-attribute-sources-2026-12-10/repaired-cli.json)
passed all seven queries. An unambiguous resolved name can now locate linked
episodes for an attribute query. The remaining query terms go through the
usual content checks, and an explicit subject in the source takes precedence
over an episode link. The returned identity binding identifies the matched name.
For a source that mentions several people, the binding identifies an episode;
attributing a statement to one of them still requires reading the source.

The [replay of the model's actual alias queries](../../evals/results/alias-attribute-sources-2026-12-10/observed-query-replay.json)
used the repaired binary with the registered regex extractor and embeddings
disabled. The bare alias still returned the Rust and Oslo episodes. Appending
`programming language` still yielded an empty result for a source that says
only “Elena Vale uses Rust.” The Codex scores above belong to the earlier binary.

## Attribution inside a shared source

The [two-person note](../../evals/results/alias-attribute-sources-2026-12-10/mixed-cli-red.json)
exposed a second failure. A source could mention both people and support the
requested attribute for only one of them. Retrieval now checks the attribute
against the named person's passage and returns the original episode for inspection.
A joint subject can support both people. Mentioning someone as the recipient
of another person's action does not make them its subject.

The Rust source suite initially passed all 37 cases. The
[public CLI continuation](../../evals/results/alias-attribute-attribution-2026-12-10/continuation-cli.json)
still missed a source. The regex extractor stored the sentence-initial pronoun
“She” as a technology. Retrieval then treated the next sentence as a change
of subject. The original source, extraction output and empty result are
preserved together in the receipt.

The regex extractor now skips standalone English personal pronouns. Reads
also handle previously stored pronoun entities. Five integration cases cover
new and previously stored extractions, an actual technology name, an acronym
and an explicit structured subject. The [failing cases](../../evals/results/alias-attribute-attribution-2026-12-10/final/profile-red.log)
and [passing cases](../../evals/results/alias-attribute-attribution-2026-12-10/final/profile-green.log)
use the embedded database. Ambiguous references in free text still require
interpretation of the original passage.

An [existing dialogue regression](../../evals/results/alias-attribute-attribution-2026-12-10/final/dialogue-red.log)
also caught a lost answer when one speaker asked a question about another.
The sentence naming the team was in the next turn. Retrieval now uses the
matching question to locate the adjacent answer and checks the answer's speaker
and provenance. [All 36 conversation-neighborhood cases passed](../../evals/results/alias-attribute-attribution-2026-12-10/final/dialogue-green.log).

The final binary passed all 12 public CLI queries across the five note layouts.
It also recovered the same episode from a [store written by the earlier binary](../../evals/results/alias-attribute-attribution-2026-12-10/final/historical-store.json)
without re-extracting the note. Replaying all four
[recorded Codex MCP queries](../../evals/results/alias-attribute-attribution-2026-12-10/final/observed-query-replay.json)
yielded the same source IDs and statuses as the native capture. The bare alias
returned both sources. The wording “programming language” had no literal match
in the regex profile with embeddings disabled. This replay made no reader calls.

The [final verification](../../evals/results/alias-attribute-attribution-2026-12-10/final/verification.json)
records source delivery at 24/24, temporal recall at 8/8 and source authority at
4/4. The intended-profile source capture completed on 11 December after a
[sandbox-blocked attempt](../../evals/results/alias-attribute-attribution-2026-12-10/source-sandbox-blocked/source.log)
failed before the first case because process inspection was unavailable. The
registered configuration and binary were retained for the completed capture.
The Rust suites passed 2,906 and 1,020 tests, with 51 and 28 ignored respectively.
Workspace Clippy passed. The LongMemEval-V2 adapter suite passed 489 tests,
including six native restore cases. The official benchmark score remains
unmeasured.
