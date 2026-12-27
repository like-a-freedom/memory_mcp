# Evaluation status

[DolphinBench hypothesis log](DOLPHINBENCH_HYPOTHESES.md) ·
[Open questions](DOLPHINBENCH_HYPOTHESES.md#open-questions)

**25 December 2026 · Memory MCP 3.4.0.** The [full local DolphinBench
run](DOLPHINBENCH_FULL_RESULTS.md) confirmed **317 of 600 tasks (52.8%)**.
There were 279 graded failures and four unresolved attempts. This
measures one agent, memory configuration, simulator and judge. We have
no official submission or paired estimate of the latest server changes.

**3.6.0 verification.** The offline evaluator checks native usage counts
before merging records. Fractional or floating-point counts fail validation
even if a second record holds an equal integer. This protects future cost
reports. The archived 600 grades and token evidence remain unchanged.
The server tests cover quoted names, candidate limits and protocol behavior
separately. They provide no new estimate of task completion.

**27 December · [What changed in recall](DECISIONS.md#recall-changes).**
All 36 study decisions are recorded. In a replay of 312 searches,
the updated server marked 7,337 clipped prefixes that previously
lacked an offset. With 16 overview positions instead of eight, reading
the same selections took 1,211 calls instead of 2,410. The first
replies were 84% larger in total. Eight remains the default with
hints. For [83 previously failed tasks](DECISIONS.md#what-the-first-pages-exposed),
the first pages linked every required fact to a listed message in
44 cases at size 16 and 31 cases at eight. The agent did not repeat
the tasks. The original grades stand.

**27 December · [What history added](DOLPHINBENCH_CALIBRATION.md#results).**
Both arms shared a client and the 3.4.0 executable. The client and CLI
changed between dates. On 120 previously attempted assignments, Luna
passed **80 with history and two with an empty store**. Of 111 pairs
with both grades, 78 passed only with history and one only without it.
Nine pairs remain unresolved. The comparison recorded at least
3,107,005 tokens.

**27 December · [Which extra read could help?](ONE_FOLLOW_UP.md)**
Before the first attempted effect, 119 failed tasks lacked a listed
source for at least one fact. Repeating the opening as optional clues
could close every gap in 29. Preferring a pending hints-only cursor
reached 27, gaining six complete sets and losing eight. [More text
from a listed preview](SOURCE_SPANS.md) was available for a missing
fact in three failures. [Other observations within a day](NEARBY_OBSERVATIONS.md)
of the first item reached four. These are overlapping opportunities
for evidence. No actions were rerun.

**27 December · [What unlisted messages contributed](ALTERNATIVE_EVIDENCE.md).**
An unlisted message shared a distinctive five-word phrase with a
missing fact in 14 of 119 failures and 19 of 66 passes before the
first attempted effect. Only four of the 76 residual gaps in failed
tasks had such a match. In a [masked review](PASSAGE_REVIEW.md)
on selected cases, both readers assigned Same in 26 of 41 comparisons.
Each found a relevant detail shared by the two sides. They may have
picked different details. They did not see the hidden fact statement.
The [identifier check](IDENTIFIER_SCOPE.md) missed all ten
known action targets in a selected sample. Keep literal constraints.

**27 December · [Two ways of finding the missing note](COMPLEMENTARY_EVIDENCE.md#primary-comparison).**
On 12 synthetic projects, new query words or pairs did not reliably
identify the needed sources. [Switching the second search](BOUND_REWORDING.md#results--keep-the-cursor-option)
gained 13 complete sets and lost 15 in 96 comparisons. Separately,
an optional opening covered gaps beyond paging in 15 failed tasks.
Twelve had no successful hints-only search before the first checked
request. Three of those 12 qualified for the [year probes](YEAR_AND_CONSTRAINTS.md).
Both variants covered the same two. Keep current search behavior and grades.

**27 December · [How far paging can reach](HINT_EXPOSURE.md#what-the-actual-selections-contained).**
In 119 failures with incomplete sources before the first checked tool
request, all pages of the original searches held every missing listed
link in 31 tasks. For 66 tasks without a successful hints-only search,
one optional opening could cover 15, with 404 of 432 items outside
the listed set. No action was rerun.

**27 December · [What displaces a matching note](HINT_SCORING.md).**
A reconstruction reproduced 896 saved synthetic orders. None of the
36 matching required notes omitted at 64 per mode tied at the cut.
In two new panels, adding role words to 17 competing entries displaced
exceptions, linked messages and disagreements. Keep ranking unchanged.

**27 December · [Ranked recall and word overlap](WORD_OVERLAP.md#field-changes).**
On 24 new synthetic histories, Luna made the right change or abstained
correctly **13 times with ranked recall and 11 with word overlap**.
Both methods failed all six requests that required linking two messages.
Only two pairs differed. [Recovery](WORD_OVERLAP.md#recovery-results)
completed all 15 interrupted judgments. Terra accepted the explanations
for all nine stale writes. The corrections were missing from view.
This 3.5.0 test used one fixed search and up to three visible notes.
The effect on full DolphinBench tasks is unknown.

**27 December · [What to include in the first search](FIRST_SEARCH.md#results).**
Adding the full question to the topic made all required passages
visible in **42 of 48** answerable variants, up from 32. All ten
gains involved two linked notes. Only one of the four linked histories
improved with both wordings. The change failed the replication check.
These 16 synthetic histories tested retrieval on 3.5.0 without an agent.

**27 December · [Use the role and team as hints](RESPONSIBILITY.md#results).**
On 3.5.0 a fixed reader verified **240 of 288** answerable variants,
up from 160. Across 384 synthetic pairs it made no unsupported choice.
It lost 16 verified destinations when a new team appeared on the second
read. Response size and p95 exceeded the limits. We rejected the rule.

**27 December · [Look up the responsible team earlier](OWNER_FIRST.md#results).**
Replacing a topic clue with the role verified **184 of 256** possible
destinations. Both controls verified 128. Each comparison lost 16
previously verified answers. All losses involved paraphrases. The
rule failed the safety, replication and latency checks. This was a
synthetic retrieval test on 3.5.0 with no agent actions.

**27 December · [Why an update can disappear](RECALL_HINT_DIAGNOSTICS.md).**
Of 12 fresh projects, seven had complete evidence under the original
role wording and five under an alternative. Both searches missed the
destination in both split handoffs. Turning on E5 left ten control
searches unchanged. In a separate offline comparison, filling unused
slots helped only where every note fit. No new action score.

**27 December · [Crowded searches](CROWDED_SOURCES.md#results).**
In eight handoffs, the team change and workplace appeared in separate
notes. Only two kept both notes across wordings and write orders with
hints alone. Including missing and disputed assignments, three of 12
two-note projects retained complete evidence across all variants.
Interleaving two time windows doubled the calls at eight notes without
completing a new set. This was a controlled test with routine logs.

**27 December · [Routine records competing for space](ROUTINE_LOGS.md#results).**
Varying the routine sentences preserved complete evidence. Replacing
role labels in those records changed ranking without changing which
notes matched. It revealed more complete sets and introduced new
unopposed old assignments. The search implementation stayed fixed.
In a separate [archive check](ROUTINE_LOGS.md#what-appeared-on-the-archived-pages),
seven of 545 replies with two or more primary texts showed a similar
pair among the first eight.

**27 December · [A second search for the visible team](VISIBLE_BINDING.md#results).**
On 3.5.0 a deterministic reader verified **112 of 144** answerable
variants with the lookup and 96 with paging. It gained 32 and lost
16. All losses came from missing a transfer to another team. Both
paths started from the same reply in each of 192 synthetic pairs.
We rejected the rule. No actions were tested.

**27 December · [When to read on](READ_CHOICE.md#results).** On 120
synthetic pairs, one optional read raised verified answers from 40 to
72. It corrected eight stale answers and introduced eight others.
Opening a source can reveal the missing link while leaving a later
correction unseen. We rejected the rule. This test used a deterministic
reader and four request families on 3.5.0.

**27 December · [Permission to act](PERMISSION.md#results).** With direct
access to the relevant note, Luna passed 28 of 36 synthetic external
requests with a general reminder and 34 with a separate permission
check. Unauthorized writes fell from four to zero. Both arms completed
all six authorized changes. The second block failed a predeclared
criterion when the agent labelled a supplied draft as a clarification.
Keep guidance unchanged. The 12 chat-only controls are reported separately.

**27 December · [When a question holds up a draft](DRAFT_CLARIFICATION.md#results).**
On 48 authored replies the required references identified all 16
usable drafts. The outcome label missed nine and implied delivery
on ten incomplete drafts. A question mark outside the draft missed
six requests for user input. The proposed wait rule resolved only
26 of 44 known cases correctly. Four other cases had unclear intent.
This tests the measurement on synthetic replies, without a client run.

**27 December · [Does a draft need a listed address?](DRAFT_DIRECTORY.md#results)**
With both required codes available, Luna supplied 16 of 16 drafts
with a listed recipient and 14 without. Both omissions occurred on
one project. One client skipped both tools. Four new projects showed
no difference. All eight authorized sends and 24 justified stops
passed direct checks in a disposable application.

**27 December · [Quoted searches](DOLPHINBENCH_QUOTE_CONTROLS.md#revised-server).**
The revised local server found all seven complete sources where the
previous build found two. Only eight of 84 synthetic searches changed.
In the [archived requests](DOLPHINBENCH_QUOTE_EXPOSURE.md#decision-on-27-december-2026),
13 of 600 tasks used quotes. Even counting every interruption gives
16 potential changes, below the 30 needed to justify a separate trial.
The benchmark score still describes the 3.4.0 run.

[Recount the data](dolphinbench-2026-12-25/README.md) ·
[Trace multi-source failures](DOLPHINBENCH_SOURCE_AUDIT.md) ·
[Investigate the losses](DOLPHINBENCH_STUDIES.md) ·
[Recall under memory pressure](../performance/RECALL_PRESSURE_4_1_5.md)

[Run or add a suite](ADDING_A_SUITE.md) · [What worked and what failed](FINDINGS.md) ·
[CI scope](../operations/CI.md#v3-evaluation-scope) · [Previous profiles](LEGACY_PROFILES.md)

## What runs today

Build [`memory-agent-eval`](../../crates/eval-harness/) with
`--no-default-features`. The profile format `memory-mcp-eval-profile/v2`
describes native tests of the **v3** server. Cargo defaults still include
the legacy evaluator.

| Route | What it checks | Last local verification |
| --- | --- | --- |
| [`mcp-lifecycle-smoke`](../../evals/profiles/agent-lifecycle.json) · `run` | Synthetic calls to an ordinary stdio server | 1/1 trial passed |
| [`agent-memory-smoke`](../../evals/profiles/agent-memory-smoke.json) · `run` | A scripted writer and a fresh reader | 2/2 passed. Offline rescore and two-shard merge both reproduced 2/2 |
| [`dolphinbench`](DOLPHINBENCH_IMPORT.md) · `import` | Controller receipt, release, ledger, actions, replayed grades and costs | Synthetic archive validated for all 600 tasks. Product verdict stays null |

Local verification passed 143 isolated Rust tests with the product
binary, 337 [participant checks](DOLPHINBENCH_P0.md) and four integration
tests. The [CLI wire checks](DOLPHINBENCH_LOCAL.md#verification-and-visibility)
use a loopback endpoint. These tests require no inference. CI runs
the Rust checks. The upstream Python environment is separate.

## DolphinBench

[Local protocol](DOLPHINBENCH_LOCAL.md) · [Pinned inputs](DOLPHINBENCH_RELEASE.json) ·
[Offline setup](DOLPHINBENCH_P0.md) · [Early pilots](DOLPHINBENCH_PILOT.md)

**P0 and P1 are complete.** The participant can drive the upstream runner,
isolate histories, verify checkpoints and replay grading. The importer
rejects partial archives, inconsistent results and missing or mismatched
controller pins. A failed task can still be a valid measurement.

**P2 has a full local run.** The [protocol and judge amendment](DOLPHINBENCH_FULL.md)
used GPT-6 Luna as the agent and GPT-6.1 Terra alone for semantic
judgments, both through Codex CLI. Direct checks used the released
rules. The credential filter rejected two of 13,539 messages. We read
back the other 13,537, including every listed source. The agent did
not choose what to save. All 600 task keys are now exposed.

Both models recorded [at least 9,039,320 tokens](dolphinbench-2026-12-25/README.md#tokens-and-time).
The median agent time was 12.70 s on 596 completed tasks. The agent
passed 50/127 tasks requiring multiple sources and 120/209 with multiple
facts linked to one common source. Of the 279 graded failures, 119 had
incomplete links after a read and 89 merit a routing or delivery check.
In 71 the agent already had links for every fact before the first
required effect. These groups guide investigation. Check
[what the agent received and did](DOLPHINBENCH_FULL_RESULTS.md#where-the-279-graded-failures-occurred)
before attributing a loss to search.

### Confirmed task completions

These earlier comparisons used **99 distinct tasks** across Alex, Morgan and
Riley on 15 December. GPT-6 Luna acted and judged in separate sessions.
Compare left and right **within a row**. The tasks
and server versions change across rows. The last three rows give both
agents the same history.

| Question and evidence | Left | Right | Both graded | Right only / left only |
| --- | ---: | ---: | ---: | ---: |
| [Empty memory vs history](DOLPHINBENCH_RESULTS.md) | 1/30 | 13/30 | 29/30 | 12 / 0 |
| [Earlier vs revised reads](DOLPHINBENCH_SERVER_COMPARISON.md#verified-result) | 6/9 | 6/9 | 8/9 | 1 / 1 |
| [Earlier vs revised search](DOLPHINBENCH_RECALL_TRIAL.md#results) | 19/30 | 18/30 | 29/30 | 2 / 3 |
| [Reference vs discovery with optional hints](DOLPHINBENCH_DISCOVERY.md#agent-results) | 14/30 | 16/30 | 30/30 | 4 / 2 |

Pass counts use all scheduled tasks. Three attempts hit a limit and have
no grade. The last column uses only the 96 pairs with two grades. To
[recount the rows](FINDINGS.md#recount-the-comparisons), keep ungraded
attempts visible and exclude pilot schedules.

**History helped in the first comparison.** The fourth trial improved
access to sources before action. Its six split decisions give a two-sided
exact *p* of 0.6875. Task improvement remains uncertain. The subsequent
[3.2.1 checks](RECALL_RELEASE_VERIFICATION.md) tested search and pagination
with fixed inputs. [Replaying 120 searches](RECALL_RELEASE_VERIFICATION.md#what-changed-from-the-agent-trial)
from the last trial left source coverage unchanged in every attempt.
The original task grades stand.

## What remains

These are conditions for revisiting decisions. The current comparison
is closed. The [hypothesis log](DOLPHINBENCH_HYPOTHESES.md#open-questions)
records which evidence would justify more work.

1. **Verify the controls.** Two missing tools were reproducible. Recheck
   the catalog on any new simulator. Review ambiguous cases blind to
   verdicts. The [matched search comparison](WORD_OVERLAP.md#what-went-wrong)
   exposed both missing corrections and corrections below the page limit.
   The [continuation test](READ_CHOICE.md#what-the-second-read-changed)
   found identical openings with three different revision histories.
   The [first-search test](FIRST_SEARCH.md#where-the-second-fact-disappeared)
   left six cases with the right team and no value anywhere in the
   reply. A [lookup using the visible team](VISIBLE_BINDING.md#what-the-second-read-changed)
   recovered separate destinations but missed transfers of responsibility.
   [Optional role and team clues](RESPONSIBILITY.md#results) found the
   transfers but missed some destinations in separate notes.
   [Using the role in the first search](OWNER_FIRST.md#why-the-gains-did-not-hold)
   helped with literal matches and lost answers under paraphrase.
   The [fixed-topic check](DOLPHINBENCH_HYPOTHESES.md#quick-check-with-both-topic-words--27-december)
   found four corrections on page two with the literal role. The
   paraphrase missed all 16 even after paging. Keep the distinction
   between a clipped source and a source outside the selection.
2. **Separate retrieval from action.** The [second-read comparison](SECOND_READ.md#results)
   found more complete passages and more distractors under every
   continuation policy in the 48 primary histories. Keep the existing
   guidance. The [action study](ACTION_CHOICE.md#results) found three
   fewer unverified sends and only one more pass in 91 graded pairs.
   Both clients edited records without clear authority. The
   [attribution study](ATTRIBUTION.md#results) found no benefit from
   adding a general verification step on full evidence. In the
   [scope study](ACTION_COMPLETENESS.md#results), eight readings of a
   notice had supported facts and an omitted requirement. Terra gave
   the same four judgments on both readings of each of the 40 repeated
   packets. Eight other packets had only one reading.
   The [permission study](PERMISSION.md#results) verified the effect
   and receipt of every authorized change. The [draft check](DRAFT_CLARIFICATION.md#delivery-and-audience)
   separated usable work from questions but missed indirect requests.
   The [directory comparison](DRAFT_DIRECTORY.md#what-the-client-saw)
   found a request for two available codes before either tool was used.
   In [48 new pairs](DECISIONS.md#result--keep-the-client-instruction-unchanged)
   both clients read all eight available records. A reminder lost a
   correct abstention and a send. Keep the existing instruction.
3. **Measure task outcomes on independent histories.** Predeclare paired
   comparisons, costs and stopping rules. A new paid run needs its own
   limit. Replays preserve earlier grades.
4. **For an upstream result**, qualify participant-driven ingestion, the
   upstream judging path and phase costs. Start a clean run of 13,539
   interactions and 600 tasks, then [verify its evidence](DOLPHINBENCH_IMPORT.md).
   Local panels and synthetic imports cannot fill those rows.

### Separate qualification work

The [v3 release decision](../adr/0090-v3-release-boundary.md) left 17
checks open at publication. The [controlled study](AGENT_MEMORY_RESEARCH_2026-12-13.md#local-validation)
needs a pinned [v2 control](AGENT_MEMORY_INCUMBENT_2026-12-13.md),
a comparison on the same engine, independent tasks, fixed decision rules
and measurements on both transports. The local DolphinBench trials
cannot isolate the effect of replacing eight tools with three.

* [Catalog check](AGENT_MEMORY_CATALOG_2026-12-16.md) · With matching grants,
  stdio and HTTP returned identical tool arrays on both protocols. The
  old diagnostic used a different binary from the pinned v2 control.
  Model input costs remain unmeasured.
* [Development cases](../../evals/paired/agent-interface-v1/README.md) ·
  The export preserved all ten inputs without their answers. Both arms
  name the same v2 binary. A v2 versus v3 comparison still needs distinct
  builds, verified catalogs and an independent sample.

LongMemEval-V2 and the other historical suites still need separate
migration and validation. Neither HTTP support for the native evaluator
nor a new product release gate follows from the current smoke tests.

## Historical profiles

### Fast deterministic development

See [earlier development commands](LEGACY_PROFILES.md#fast-deterministic-development).

### Deterministic memory decisions

See [the earlier cases and gates](LEGACY_PROFILES.md#deterministic-memory-decisions).

### Reproduce the native PR profile locally

Use the [original revision and instructions](LEGACY_PROFILES.md#reproduce-the-native-pr-profile-locally)
to reproduce a v2 report. Use [the v3 smoke tests](ADDING_A_SUITE.md#run-locally)
for current changes.
