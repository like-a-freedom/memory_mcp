# Which updates survive source selection?

Local diagnostics, 27 December 2026. Use the same Memory MCP 3.5.0
executable as the [owner study](OWNER_FIRST.md#costs-and-verification).
These checks measure source selection. They do not grade actions or
change the [full run](DOLPHINBENCH_FULL_RESULTS.md).

**Decision.** Investigate how to keep related passages together when
the result list is already full. [New prose](#what-changed-on-new-prose)
lost complete support in two projects after a wording change. One lost a
correction. Both split handoffs lost the location even under literal
wording. [Offline E5](#what-the-extra-candidates-bought) displaced
useful evidence. At eight slots, filling vacancies helped only where every note fit.
The [full-run traces](#how-often-the-full-run-used-these-searches) give
little reason to prioritize relaxing a mandatory query with hints.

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

### What a shorter list hid

For E5 alone, cutting the list from eight to three raised the number
of old assignments visible without their replacement from 70 to 122.
Newest-first had the same total number of correct abstentions as E5
at eight, but it handled missing and disputed destinations differently.

The next table counts verified answers by write order (128 possible
per order), histories verified under both wordings and orders (64),
and old evidence without a replacement (192 variants). The final
columns count notes shown to the reader across all 320 variants.
A note counts once per appearance in a prefix.

| Order | Slots | Original / reversed | Stable | Old only | Draft / namesake / unrelated | All notes |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| L | 3 | 28 / 32 | 8 | 72 | 156 / 40 / 112 | 888 |
| E | 3 | 34 / 34 | 11 | 122 | 210 / 100 / 24 | 960 |
| R | 3 | 0 / 88 | 0 | 40 | 192 / 168 / 160 | 960 |
| LE | 3 | 29 / 33 | 8 | 62 | 156 / 70 / 136 | 960 |
| LR | 3 | 28 / 40 | 8 | 56 | 156 / 44 / 148 | 960 |
| F | 3 | 28 / 33 | 8 | 81 | 154 / 50 / 56 | 960 |
| L | 8 | 40 / 40 | 12 | 56 | 232 / 160 / 160 | 1848 |
| E | 8 | 87 / 87 | 42 | 70 | 318 / 180 / 178 | 2160 |
| R | 8 | 96 / 88 | 32 | 40 | 240 / 240 / 240 | 2160 |
| LE | 8 | 76 / 76 | 32 | 8 | 232 / 240 / 240 | 2160 |
| LR | 8 | 76 / 76 | 32 | 8 | 232 / 240 / 240 | 2160 |
| F | 8 | 76 / 76 | 32 | 8 | 232 / 240 / 240 | 2160 |

Correct abstentions are separate for missing destinations and
conflicting assignments, 32 variants each. Count an abstention on
any of the 256 answerable variants as unnecessary. These are
**one-read** checks. The [two-read result](OWNER_FIRST.md#results)
has a different budget.

| Order | Slots | Missing / 32 | Disputed / 32 | Unnecessary / 256 |
| --- | ---: | ---: | ---: | ---: |
| L | 3 | 24 | 24 | 124 |
| E | 3 | 8 | 8 | 66 |
| R | 3 | 24 | 24 | 128 |
| LE | 3 | 26 | 26 | 132 |
| LR | 3 | 28 | 28 | 132 |
| F | 3 | 19 | 19 | 114 |
| L | 8 | 24 | 24 | 120 |
| E | 8 | 20 | 20 | 12 |
| R | 8 | 24 | 16 | 32 |
| LE | 8 | 32 | 32 | 96 |
| LR | 8 | 32 | 32 | 96 |
| F | 8 | 32 | 32 | 96 |

### Was the missing evidence on the next page?

This extra check uses the archived [path ledger](owner-first/results.csv).
Keep the 128 crowded, answerable variants. Match letters as below.
Check for both required letters in `opening`, then also in `second`
**only when** `follow=cursor`. Count a remaining gap as absent only
if the original search was exhausted. A new search for a team leaves
the original cursor untested.

| Opening | Both on page one | Completed later | Incomplete at exhaustion | Unread cursor with a gap |
| --- | ---: | ---: | ---: | ---: |
| Page · two topic words | 32 | 32 | 64 | 0 |
| Role · one topic and role (L) | 24 | 16 | 40 | 48 |

For the 80 variants needing two separate notes, Page never had both
on the first page. It recovered 32 on the next page and still lacked
a link in 48. Both wordings made the same Page request. Grouping by
history, **eight of 20** recovered both links in both write orders.
Those were the two layouts where both updates repeated a topic word.
The other 12 histories never did. Role left 48 of the 80 cursors
unread and the other 32 exhausted without complete evidence. No
estimate of what those 48 cursors contained follows from this check.
These small histories fit below the selection bound. They separate
ordering from exclusion without measuring large-store effects.

### How to check the ranks

Use the [320 rows](owner-first/diagnostic-ranks.csv). Match history,
mirror and q to history, mirror and question in the Role rows of the
[path ledger](owner-first/results.csv). Exclude only the unspecified
and ambiguous layouts. L must equal `opening`. Letters name notes in
observation order as in the original study. Each letter in a ranking
is one note. R is reverse insertion order. For LE and LR keep the
first occurrence of each letter in the concatenation. For F sum
1/(60 + position) in L and E using one-based positions.

The link and dest columns locate the two required passages. If either
is empty there is no unique answer. The old column marks the original
assignment and address. The changes column lists update notes in
observation order, which can differ from revision order. The three
distractor columns are independent of selection. A split answer has
two distinct nonempty letters. For stale-only counts exclude Current,
Exception, Missing and Disputed. Check for old without link, or old
without dest in Destination.

We checked all eligible texts and the three exclusions per store
against the original journal. To rebuild the inputs use
[schedule](../../crates/eval-harness/participants/dolphinbench/binding/run.py)
with [owner_first](../../crates/eval-harness/participants/dolphinbench/binding/owner_first.py).
Use each story’s texts and join the request target and role_hints
with one space. These labels are weak. The 160 stores had 4–13 in-scope notes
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

### Evidence key before capture

[Projects](hint-prose/projects.json) are in author order. Both blocks
alternate languages. We requested ten chronological notes per project,
each naming the project, an initial team and location, incidental
discussion and confusing names. Authors chose the public wording and
wrote the prose. Both used short workplace questions. We specified
the six situation types and asked for some updates to omit topic
words. This deliberately tests a failure mechanism.

In the [key](hint-prose/evidence.csv), A–J identify complete notes
in chronological order. Each support string requires all its letters.
A vertical bar separates accepted alternatives. The target is a passage
linking the activity, current team and workplace. For missing locations,
require the transfer and explicit uncertainty, or one statement that
names the new team, its responsibility and uncertainty. For disputes
require both orders and evidence of equal authority or unresolved status.
A table reservation alone cannot prove a move. A note that repeats
the place without naming the activity cannot by itself prove the link.

Challenge letters mark explicit changes or warnings against relying
on the initial assignment. Count old evidence without a warning only
for changed or unresolved cases when A appears and no challenge does.
Noise letters mark incidental discussion and lookalikes. Other
contextual notes can still help. The labels are weak.

We kept all the proposed roles. Collection stewardship can cover more
than care, heat treatment more than firing, washing less than cleaning,
and seedling preparation can extend beyond growing. Report these four
broad pairs separately. The other eight are close in the stated contexts.
Shared words remain eligible. The questions are public context, only the
project, two topic words and supplied role terms enter the relevant calls.

### What changed on new prose

The two authors independently supplied six projects each. The rules
were fixed in `b4d5e436`, the complete texts and weak labels in
`cca88c98`. **Two of twelve projects lost complete evidence on changing
A to B. None gained it.** One loss in each block, both in Russian.
Only one was a correction. The other was a standing rule. These are
the results for the first page of each search.

| Search | Complete by block (of 6 each) | Close / 8 | Broad / 4 | Notes | Noise | Bytes | Median ms |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| T · topics | 0 + 0 | 0 | 0 | 47 | 41 | 21,920 | 64.4 |
| A · topics and original wording | 4 + 3 | 4 | 3 | 78 | 42 | 32,021 | 66.9 |
| B · topics and alternative wording | 3 + 2 | 2 | 3 | 67 | 42 | 28,017 | 66.3 |
| P · project alone | 6 + 6 | 8 | 4 | 120 | 65 | 40,743 | 51.3 |

* **Wording.** In Зарелика the change from lighting setup to lighting
  adjustment lost both the original room and its correction. In
  Лиорель the alternative for exhibition installation lost the standing
  rule. Neither B search returned anything beyond the topic discussion.
  Both A and B kept every T note in every project. B lost 11 notes
  relative to A and added none. Several alternatives shared words with
  the original role. This contrast tests the supplied wording, not
  specifically synonyms with zero lexical overlap.
* **Linked evidence.** In Pelunara and Тавериль both wordings found
  the transfer F, which mentions one topic. Neither found the location
  G, which names the new team but omits both topics and the role.
  Even the literal wording missed that second link in both languages.
* **Reasons to stop.** A and B each found explicit uncertainty with
  responsibility in Orvenza. In Невалис both found the transfer but
  missed the new team's unresolved location. Neither search covered
  the required passages for either dispute. In Миролесь A returned
  both orders without the priority rule or resolution status. B lost
  both orders. In Brumelle both wordings omitted that context.
* **Stale evidence.** None of the four searches showed the original
  assignment without a challenge in the ten changed or unresolved
  projects. A search that hides both also passes this narrow check.
  We did not measure what an agent would decide.

The two yes/no columns show complete support under the frozen key.
Lost letters are notes in A missing from B. Noise counts follow the
order T, A, B, P.

| Project | A complete | B complete | Lost letters | Noise by search |
| --- | --- | --- | --- | --- |
| Lumetra | yes | yes | — | 4 / 4 / 4 / 5 |
| Ветролия | yes | yes | — | 4 / 4 / 4 / 6 |
| Pelunara | no | no | — | 3 / 3 / 3 / 5 |
| Зарелика | yes | no | AEFJ | 4 / 4 / 4 / 5 |
| Orvenza | yes | yes | — | 4 / 4 / 4 / 5 |
| Миролесь | no | no | AFG | 2 / 2 / 2 / 3 |
| Лиорель | yes | no | AG | 4 / 4 / 4 / 6 |
| Vellun | yes | yes | — | 4 / 5 / 5 / 7 |
| Тавериль | no | no | A | 3 / 3 / 3 / 7 |
| Orvessa | yes | yes | A | 4 / 4 / 4 / 6 |
| Невалис | no | no | — | 3 / 3 / 3 / 5 |
| Brumelle | no | no | — | 2 / 2 / 2 / 5 |

Every [search](hint-prose/reads.csv) finished in one call. No missing
passage appeared later. No clipping, selection limit or unresolved
cursor occurred. All 120 notes matched their addressed texts and dates.
All 36 early, future or withdrawn controls were unavailable. P returned
all ten notes per project, including 23 more incidental notes in total
than A or B. These tiny projects all fit in one reply.

**Equal count check.** The [eight-item cap](../../crates/memory-mcp/src/memory/continuation/page.rs)
applies to searches with hints. An initial capture stopped on an
incorrect assertion that it applied to P too. We discarded that
attempt and repeated the panel with unchanged inputs. In a supplementary
comparison, the first eight P notes covered 10/12 projects, missing
both standing assignments under the frozen key. In Лиорель, G and J
together could suggest the answer. Neither explicitly assigns exhibition
work to the named team. The key requires A for that link.
Offline E5 at eight also covered 10/12 with
each wording. It kept the two standing assignments but missed the
separate destination in Тавериль and the explicit uncertainty in
Невалис. Both losses came from the second author. Of 96 notes, the P
prefix included 53 noise notes, E5 included 53 with A and 55 with B.
Neither policy dominates. P used newest observations first here.
This panel did not reverse the write order.

### How to check the prose rows

Use the [capture setup](../../crates/eval-harness/participants/dolphinbench/binding/capture.py)
with one isolated store per project. Set `texts` to the notes and
`control` to the project and both topics. For `withdrawn` append both
role strings to that control. Join terms with single spaces. Verify
the Feb 1–10 observations by ID at Feb 28 UTC, in the Feb 1 inclusive
to Apr 1 exclusive observation window of 2025. Also check the Jan 31,
Mar 1 and retracted Feb 19 exclusions. Use the resulting snapshot for
all four searches in the recorded order, cycling T A B P by zero-based
project index. Use `overview`. Keep the supplied forms including the
grammatical slip in the second Ветролия question. No question text
outside the search terms enters the request.

In reads.csv, first and later give the observed letters in order.
Each row reports search calls, compact UTF-8 bytes of structured
content and elapsed microseconds around the stdio tool call, excluding
setup and validation. Totals include any continuation. Four workers
completed capture in 66.64 seconds including setup. Single measurements
on this host cannot establish a latency improvement. Raw replies with
snapshot handles stay local. The SHA-256 of the concatenated JSON files
in project order was `652115fd6b7287dd01e8642017bca456b2bece2e251be95fe5817df5b3b4f1d0`.

For [offline orders](hint-prose/vectors.csv) use the same local E5
procedure as above on all ten verified notes and the project followed
by the exact hints for A or B. Take the first eight letters. The
120 passages and 24 queries were ranked without the key. Neither
offline ordering nor a prefix simulates an extra MCP call.

## How often the full run used these searches

The original 3.4.0 agent used a mandatory query with hints **22 times
across 18 of 596 graded tasks**. Twelve of those tasks failed. One of
the twelve used this combination only after the first request for a
required tool. Five had no such request, six used it before that request.
This counts opportunities on an unchanged trace. It cannot attribute
failures to word matching or predict a gain on a new run.

### Before the first request for a required tool

Among 119 failures with a prior read and incomplete primary links, only
**five** used that combination before the request. The rows overlap.
Count successful searches only. Each of these 231 searches had a
[direct read](dolphinbench-2026-12-25/visibility.csv) with an accessible
source for every required fact at the same scope and clocks.

| Selector | Searches | Tasks | All searches of this type empty | Some text but no listed primary link in any search of this type | Of those, at least one selection limit |
| --- | ---: | ---: | ---: | ---: | ---: |
| Query alone | 152 | 119 | 43 | 58 | 4 |
| Hints alone | 72 | 53 | 1 | 38 | 36 |
| Query with hints | 7 | 5 | 4 | 1 | 0 |

For hints alone, the 38 cases included 12 from Alex, 15 from Morgan and
11 from Riley. A selection limit means additional candidates existed.
It does not tell us whether the missing source was among them. An
unlisted source may still have helped the agent.

### Before the first required effect

The [optional opening replay](dolphinbench-2026-12-25/clue-depth.md)
uses a later cutoff when a required lookup precedes the effect. It also
has 119 failures with gaps. **Only 114 task keys overlap.** Do not add
the two samples. The table keeps the multi-fact subset with gaps and
includes passes as controls. Values count tasks for which the replay
added every missing primary link, cumulatively, alongside the original
evidence. The agent did not receive these additions.

| Outcome and source layout | Tasks | First page | Two pages | All selected pages | Also partitioned by date |
| --- | ---: | ---: | ---: | ---: | ---: |
| Failed, separate sources required | 46 | 4 | 7 | 20 | 31 |
| Failed, one source possible | 30 | 12 | 14 | 19 | 25 |
| Passed, separate sources required | 28 | 8 | 9 | 13 | 20 |
| Passed, one source possible | 11 | 6 | 7 | 9 | 9 |

The 46 failures with separate sources lacked 91 links. The first page
added 17, the second nine more, and later pages another 23. Splitting
by observation date added 21, leaving 21 unresolved. Across those 46
tasks, 44 hit the selection limit. Exhausting the unpartitioned searches
took 690 pages. Only two tasks had enough unused calls for their entire
chain. Neither of those two closed all gaps that way. A narrower date
range changes candidate competition as well as order. These figures
do not justify blindly paging or inferring a date from the answer key.

### Recount from public rows

Join by persona and task. In [tasks](dolphinbench-2026-12-25/tasks.csv)
take passed=0, prior_reads positive and prior_facts_with_source below
facts. Filter [reads](dolphinbench-2026-12-25/reads.csv) to when=before,
failed=0. Within task and selector, count any nonempty result with
maximum linked_facts zero, then any limited=1 in that group. Match the
direct reads by order as well. For the other cutoff, start separately
from [depth](dolphinbench-2026-12-25/depth.csv). Keep facts greater
than one and group by passed and shared_source. Compare missing with
the cumulative sum of first, second_added, later_added and window_added.
Compare pages with spare_calls only for the unpartitioned search.
