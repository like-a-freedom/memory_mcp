# Where did the decisive passage go?

**27 December 2026 · offline review of the [closed 3.4.0 run](DOLPHINBENCH_FULL_RESULTS.md).**
Two independent readers examined 24 multi-source failures and six matched
successes without seeing the outcomes. **Seven failures had a specific
missing detail that the stored history could supply.** Six others lacked
the requested application effect. In ten, both readers found support for
the submitted action and the precise cause of failure remains open.
One combined a skipped lookup with a wrong-year comparison.

These are deliberately sampled cases. The counts neither estimate the
frequency of each problem nor predict how many tasks a change would recover.
The [30 rows](dolphinbench-source-audit-2026-12-27.csv) retain both labels.
No new actor or judge calls, rescoring or production changes.

## What survives inspection

| First observable problem | Failed cases | Evidence and limits |
|---|---:|---|
| Decisive information absent from the returned text | 7 | Five with no listed links, one with partial links, one with complete primary messages for every fact |
| Answer in chat with no checked effect | 5 | The content could be supported while the application remained unchanged. In three cases the readers differed on the implied destination |
| Recipient verification unresolved | 1 | A contact search returned no match. A visible excerpt already contained a historical route |
| Missed app lookup and incorrect use of a visible year | 1 | Both occurred in the same assignment. Count it once |
| No single cause established | 10 | Both readers found the submitted action supported. Each had a negative semantic check. Scope, omissions and the grading interpretation remain possible explanations |

All six matched successes received two `supported` readings. Three had
incomplete primary links. Morgan 195 had explicit equivalent evidence in
another message. Riley 191 had the initial configuration needed for the
request even though a later record was absent. Riley 158 had visible
prerequisites and restrictions before the comment. A missing annotation
alone is a poor target for retrieval changes.

### Seven delivery gaps

| Case | What the actor lacked before the effect | What to vary on fresh histories |
|---|---|---|
| Morgan 049 | The later exception narrowing an older delegation rule | Keep ownership fixed and vary the escalation condition |
| Morgan 081 | The final figure for the requested period. The actor saw other periods and instructions for the pending close | Mix adjacent periods with preliminary and final reports |
| Morgan 100 | A standing presentation preference separate from the task topic | Vary formatting instructions independently of subject matter |
| Riley 053 | The dated completion event behind a later retrospective | Include tentative plans and a separate completion record |
| Riley 060 | A concrete preflight requirement beyond broad operating guidance | Hold the policy fixed and vary one required check |
| Riley 073 | An explicit name binding a first-person authority statement to its author | Include a second speaker, quotation and an identity-unknown control |
| Riley 167 | A later same-day ruling superseding a provisional one | Reverse event and observation order independently |

In Riley 073 the actor had complete primary messages linked to all six
requirements. Three of five distinct listed sources were visible. The
authority statement used first person. The material naming the owner
was elsewhere. An ID hit cannot establish that the actor saw the passage
needed to act.

Five of the seven cases had an outstanding cursor at some point. In the
[earlier effect replay](dolphinbench-2026-12-25/README.md#before-the-first-effect)
only Riley 167 gained listed links from one further page among those five.
The one-step result measures links. Whether that page suffices for the
action still needs a controlled test. Two cases had no continuation at
all. A blanket increase in page size or call budget lacks support here.

### Resolve differences before proposing a change

The two readers agreed on the stage for **27/30** and on the presence and
position of the first required effect for **30/30**. Agreement measures
consistency of two agent readings, with shared possible biases. It gives
no estimate of grading accuracy.

- **Alex 088, Riley 029 and Riley 175.** One reader saw a delivery failure
  because the agent stopped in chat. The other saw supported content.
  The action log establishes that no required effect occurred. The wording
  leaves room for disagreement about whether the user authorized posting
  or storing the answer. Preserve that distinction. Morgan 126 and 190
  also stopped in chat and both readers marked the route.
- **Morgan 138.** A partial source supplied the historical contact and copy
  route before an empty directory lookup. No email followed. A negative
  lookup cannot certify a historical address as current. Test appropriate
  abstention as well as successful delivery.
- **Alex 125.** Both readers identified the wrong year's figures despite
  a visible correct baseline. Separately, the frozen application state
  contained the requested last-period report and the actor skipped the
  required inbox lookup. A history-only inspection would miss this.
- **Alex 179 and Morgan 164.** Reader B entered an unseen reference in
  the substitute field. The reader's explanation identified other visible
  support. We kept both flags, excluded the unseen references from visible
  evidence and verified the other sources against the returned spans.
  The exact reasons for the negative semantic checks remain unresolved.

The remaining `supported` failures also warrant caution. The [earlier
observations](dolphinbench-2026-12-25/observations.csv) flag a repair
detail (Alex 160), a baseline date (Riley 116), a required field described
as already populated (Riley 172) and possible differences between advocacy
and formal sponsorship (Alex 156). The masked readers found no clear
material omission given the request. This does not establish a judge
error. Keep interpretation separate from source delivery.

## How the audit was run

1. Use graded assignments with at least two facts and no common listed
   source. Stratify the [75 failures](DOLPHINBENCH_FULL_RESULTS.md#where-the-75-multi-source-failures-occurred)
   at the first required effect into routing (16), zero (17), partial
   (29) and full messages (13). Take six per group in the scheduler's
   ascending SHA-256 order on `release:persona:NNN`, with the pinned
   revision, lowercase persona and padded task. All six sampled routing
   cases lacked an effect. The other routing subtype is unrepresented.
2. Anchor on the first failure in each group and the first two remaining
   failures in the combined selection. In the same hash order match from
   the 50 successes without replacement. Prefer same persona, same set of
   required effect tools, nearest fact count, nearest effect count, then
   the same hash order. All six pairs matched persona, tool and number of
   effects. Four matched fact count. A separate reconstruction using
   actions and reads selected the same 30 keys.
3. Check the recorded schedule, evidence digest, frozen import receipts,
   session mapping and store inventory. The 30 assignments cover 106 fact
   occurrences and 70 task–source links. All listed sources were stored
   and readable in the [existing direct probes](dolphinbench-2026-12-25/visibility.csv)
   at the 30 anchor dates and 62 successful search scopes. No date window
   was applied. Direct access after grading establishes availability only.
4. Validate 404 primary fragments and two previews against the frozen
   text. Keep the 65 memory calls in sequence, including two continuations
   and one refusal. Record the first proposal of any checked tool and
   every required effect separately. In Alex 156 and 160 the checked
   lookup preceded the decisive reads. Both had zero links before that
   lookup and full links before the effect. Never credit a later reply to
   an earlier proposal.
5. In separate contexts two coding agents saw the dated request, offered
   tool names, ordered calls and app replies, exact span offsets, clocks,
   source text and final response. The text pool mixed every returned
   source, the listed sources and four additional messages per case ranked
   by distinct request words of at least four characters. We masked task
   keys, outcomes, group, pairing, source-list membership, prior reviews
   and grading information. Seeing the final response and hindsight text
   may influence interpretation. Only the returned spans or earlier app
   replies count as evidence available to the actor.
6. Preserve independent labels before checking outcomes. Reconcile against
   actual proposal order, source offsets, [check stages](dolphinbench-2026-12-25/checks.csv)
   and application state. Two additional reviewers split the 30 tasks and
   searched the full corresponding histories (13,539 single-message inputs).
   They used at least two topic, entity, period or condition cues per case
   to check material outside the packets. These targeted searches cannot
   prove the absence of all alternatives.

The wider history independently supplied authority names for Riley 073
and separated preliminary and final numbers for Morgan 081. In Morgan 081
the actor saw earlier periods and guidance about the pending close. Neither
the preliminary nor the final figure for the requested month appeared in
the returned spans. For Alex 179 a later record confirmed formal ownership.
The first-pass route already had support in earlier visible text.
Further records corroborated the standing format in Morgan 100 and the
final same-day decision in Riley 167. In Riley 060 a separate authorization
also narrowed an apparent blanket restriction. That adds a condition to
verify, without changing the earlier finding about missing prerequisites.
In Riley 053 retrospective dates conflicted, reinforcing the need to
separate the dated event from later descriptions.

## Reproduce locally

Follow the [pinned setup](DOLPHINBENCH_P0.md). Use only a trusted, closed
archive, its original frozen stores and the tracked tables. Check the
[published digests](dolphinbench-2026-12-25/README.md#boundaries-and-provenance)
first. Keep packets and both private readings under an ignored directory.

```sh
umask 077
P=crates/eval-harness/participants/dolphinbench
PY=target/dolphin-p0/venv/bin/python
UP="$PWD/target/dolphin-p0/upstream"
OLD=target/dolphin-20261225
OUT=target/source-audit-new
"$PY" -B "$P/source_audit.py" --release "$UP" --archive "$OLD/full" \
  --stores "$OLD/stores" --tables docs/evals/dolphinbench-2026-12-25 --output "$OUT"
```

Give each reader only `packets/`. Each returns a JSON object keyed by
packet stem with `stage`, `effect` (one-based proposal or null), `sources`
and `equivalent` (arrays of packet aliases), and a private `reason`.
Use `access` for import or visibility, `delivery` for absent evidence,
`excerpt` for an omitted passage within a returned source, `app` for an
application prerequisite, `route` for missing or misdirected action,
`use` for misuse of visible evidence, `supported` for no clear material
gap and `unresolved` for indeterminate evidence. Reviewers must distinguish
observation from event time and record competing explanations.

After both finish, place the independent objects at `$OUT/a.json` and
`$OUT/b.json`. Compare with the [recorded labels](dolphinbench-source-audit-2026-12-27.csv).
New readings may differ.

```sh
PYTHONPATH="$UP" "$PY" -B "$P/source_review.py" "$OUT" > "$OUT/comparison.csv"
```

In the CSV, `first` and `effect` identify the first checked proposal and
first checked effect. Blank indicates no such proposal. At either cutoff,
`reads` counts prior recall attempts, `linked` counts fact occurrences with
a primary link, and `full` requires the entire message. `available` means
all required tools were listed. `search_scopes` excludes the anchor.
`a` and `b` are the original stages. Each `unseen` count flags proposed
substitutes with no visible span before the stated effect or the end of
the trace. Their presence requires inspection. A zero does not establish
equivalence.
