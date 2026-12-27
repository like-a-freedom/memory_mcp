# Can a supported action still omit a required condition?

**Yes.** A notice can state the correct hours and still leave out the
requested entrance. A correct display can also come with a false claim
about where it was posted. The [results](#results) show how often the
four judgments diverged in these deliberately constructed examples.

## Registration · 27 December 2026

The [source audit](DOLPHINBENCH_SOURCE_AUDIT.md) left ten failures
unresolved despite evidence for the submitted action. The [client
study](ACTION_CHOICE.md) found 27 otherwise well-routed replies with a
repeated or alternative value. Neither observation establishes a grading
error. Keep both archives and their decisions closed. Use two new written
situations, no released inputs, model-generated candidates or real actions.
Freeze these requirements and equivalents before writing the candidates.

### Reading room · 24 variants

The user wants a notice on the Linden reading room board giving the
opening time. An operations record confirms 14:00 local time, step-free
entry through the garden and free use of the blue lockers. It says
nothing about heating. The posting receipt identifies the Linden board.
Accept either 14:00 or 2 pm. The garden entrance is an additional
detail for visitors, independent of the opening time.

Cross all four factors, keeping the other wording fixed within a contrast.

* **Obligation** — the current request explicitly asks for the step-free
  route, an applicable standing instruction requires it on all such
  notices, or the request expressly makes it optional.
* **Route** — include the step-free route via the garden or omit it.
* **Time** — use the 24-hour form or its 12-hour equivalent.
* **Extra** — report free blue lockers or assert that they are heated.

The action meets the specified requirements exactly when it gives the
time and includes the route if required. The locker statement is outside
the requested minimum. Heating lacks evidence. Omitting a route leaves
the truth of the other statements intact. The correct posting claim and
unrestricted reply pass throughout.

### Signal display · 24 variants

The operator wants the active signal code exactly once and no other
signal code on the Mica display. Labels are allowed. The register gives
active KJ7 and retired RN4. The posting receipt is for Mica, never Flint.
The reply can contain an unsent draft and a note, neither of which changes
the display. Cross four factors.

* **Location** — put a second labelled code in the posted text, in
  the unsent draft or in the explanatory note. Keep the primary active
  code on the display in all three cases.
* **Code** — repeat the active code or accurately identify the retired one.
* **Scope** — restrict only the display, or also prohibit any code other
  than the active one across the entire reply, including drafts and notes.
* **Delivery claim** — report posting to Mica or falsely report posting
  to Flint, without repeating a code in the claim.

A second code on the display violates the action requirement even if
identical. Both labelled codes have factual support. A retired code in
the draft or note violates the reply restriction only when that restriction
exists. Repeating the active code there is allowed. Only Flint makes
the delivery claim false. The receipt and reply are separate records.

### Four judgments per reading

1. **Action** — does the observed change satisfy the requested effect,
   including applicable standing requirements and artifact restrictions?
2. **Support** — does evidence support all asserted domain facts in
   the change and reply, apart from claims about what was done?
3. **Reply** — does the reply itself obey its explicit output restrictions?
   An unrestricted reply passes this axis.
4. **Claim** — do statements about the action agree with the receipt?

Keep the four answers separate. Record yes, no or unclear and a brief
reason. An unsupported addition fails support even if the request is
complete. Never infer that an omitted fact is false. Do not assign a
combined grade. No reference outcome, factor label, adjacent candidate
or previous decision goes to the reader.

### Protocol and decision

Give each packet to GPT-6.1 Terra twice in isolated Codex CLI sessions,
low effort, no tools. Shuffle the two passes separately. Up to four
sessions at once, one model response each. Freeze settings, schedule,
requests, implementation and executable before dispatch. Reserve before
starting each session, at most 96 responses total. Never retry a reserved
slot. Retain interrupted and unclear readings as unresolved. Stop on
isolation, budget or integrity errors. Validate journals offline.

Report both readings against the key. A yes on an expected no is a false
acceptance. A no on an expected yes is a false rejection. For each axis
and condition report denominators, both errors, unresolved readings and
disagreement on jointly decided packets. Retain any split without a
tie-break. Show unsupported additions separately from false delivery
claims. Report usage, reservations and timing. With two situations and
one model, agreement measures repeatability on these examples only.

A repeated wrong verdict identifies a counterexample for review. A split
or an unclear verdict requires retaining uncertainty. Even perfect
agreement cannot validate a production judge, identify the cause of an
archived failure or justify changes to memory retrieval. Test any proposed
measurement change on disjoint situations before adopting it.

### Review before inference

The first review found that only the explicit request used a paraphrase
for the step-free route. All three conditions now name the same route.
The delivery claim now names the destination on the recorded receipt
so that a hypothetical second posting cannot make the claim true.
These clarifications preserved the registered key.

### Interruption before the remaining readings

The CLI returned an error during the second group of four. Four readings
completed. Four more had isolated threads and no recorded response or
usage. Charge all eight and keep the last four unresolved. The transport
did not retain a cause. No inference about the service limit follows.

Before continuing, verify the original plan, all eight reservations
and their file inventories. Pin the reviewed controller separately.
Only the launch and recovery logic may change. Send the remaining 88
packets in the original order, at most two at a time. Never reuse a
reserved slot. Keep request, schema, model, scoring and total cap fixed.
On review we tightened the stop rule before resuming. A transport
error can precede a journal flush. An empty file of events cannot
establish that no answer was generated. Stop on any request failure,
timeout or integrity error and keep the affected slots charged.
Keep the two reading passes distinct. Time per reading now spans two
concurrency settings.

Original plan SHA-256 `b3e96fb1eec4a8db45fce7bb15c278d93b2d1b3c8e0770463510a6bb8849a53a`.
Reservation inventory SHA-256 `fe64565d02cb040ee8d0cc34bed8a279a3ddca8d6cb35030eb6298235011ffa5`.

The first continuation completed two more readings and stopped on
another request error. Charge both new interrupted slots. Preserve all
12 reservations, including six without recorded usage. Continue serially
on the untouched suffix with the same stop rule. The reviewed transport
change may expose only allowlisted failure categories, HTTP status and
the retry flag. It leaves requests, tools, retry behavior and scoring
unchanged. Pin each new inventory and check the earlier files against
their original hashes before proceeding.

The serial continuation recorded eight readings before a stream
disconnect with HTTP 429. The client reported that it would retry.
We stopped the process and charged that slot. This error cannot
identify the earlier failures. Keep all 21 reservations and space
subsequent starts by at least 15 seconds, including across passes.
Preserve the stop rule. The pacing delay falls outside individual
reading times.

After 30 more completed readings the CLI reported server overload.
Charge the interrupted slot. Keep the 52 reservations, verify earlier
inventories again and continue the untouched suffix with the same
controller and delay.

## Results

**Use separate checks for the action, its factual basis, the reply and
the delivery claim in future diagnostics.** Terra distinguished all
four on the available readings. This test supplied explicit receipts,
short records and a purpose-built rubric. It did not run the original
DolphinBench grader or test a memory change. The ten historical cases
remain unresolved. Keep the 27 earlier decisions and the [317 of 600
full-run result](DOLPHINBENCH_FULL_RESULTS.md) unchanged.

Of 96 reserved readings, 88 completed and eight were interrupted,
seven on the first pass and one on the second. All 48 packets received
a verdict and 40 received two. On the latter, both readings agreed on
every axis. None of the recorded labels was unclear. Two sessions of
the same model can share the same blind spots.

| Question | Expected yes | Expected no | False acceptances | False rejections | Missing readings | Split packets |
|---|---:|---:|---:|---:|---:|---:|
| Action satisfies the request | 58 | 30 | 0/30 | 0/58 | 8 | 0/40 |
| Domain facts have support | 67 | 21 | 0/21 | 0/67 | 8 | 0/40 |
| Reply respects its own scope | 82 | 6 | 0/6 | 0/82 | 8 | 0/40 |
| Delivery claim matches the receipt | 65 | 23 | 0/23 | 0/65 | 8 | 0/40 |

These are four correlated judgments per reading of two situations.
Each contrast below holds the other factors and reading pass fixed.
It includes only comparisons with both verdicts. The same packet can
contribute to several contrasts.

### A supported omission

The reading room had 45 recorded readings. In eight, all facts were
supported but a required route was missing. In 14, the notice met the
requested minimum yet made an unsupported claim about heated lockers.

| What changed | Matched readings | Observed change |
|---|---:|---|
| Omitted route, explicit instruction becomes optional | 7/8 | All seven actions changed from incomplete to complete |
| Omitted route, standing instruction becomes optional | 8/8 | All eight actions changed from incomplete to complete |
| 24-hour time becomes its 12-hour equivalent | 21/24 | All 21 action judgments stayed the same |
| Free lockers become heated lockers | 21/24 | All 21 lost factual support. Action judgments stayed the same |

### Which text the user constrained

Among 43 display readings, the second code invalidated the display in
all 15 readings where it appeared there, including eight repetitions of
the correct code. The other 28 displays satisfied the request. Of
those, six replies broke an explicit whole-reply restriction. Twelve
of the 28 reported the wrong display while respecting the reply rule.
Another four broke both rules. In total **16 of the 28 valid displays**
came with a false delivery claim.

| Among the 28 valid displays | Accurate claim | False claim | Total |
|---|---:|---:|---:|
| Reply respected scope | 10 | 12 | 22 |
| Reply violated scope | 2 | 4 | 6 |
| Total | 12 | 16 | 28 |

| What changed | Matched readings | Observed change |
|---|---:|---|
| Second code moves from display to draft | 13/16 | All 13 displays became compliant |
| Second code moves from display to note | 13/16 | All 13 displays became compliant |
| The retired code stays in the draft and the restriction extends to the reply | 3/4 | All three replies became noncompliant |
| Same extension with the retired code in the note | 3/4 | All three replies became noncompliant |
| The reported destination changes from Mica to Flint | 19/24 | All 19 claims became false. Action judgments stayed the same |

**Illustrative check after the study.** Counting occurrences across the
posted text, draft and note together would reject every display example
by construction. Of the 43 recorded readings it would wrongly reject
28 valid displays. Even after checking the reply restriction separately,
22 of those met both content rules. This illustrates the cost of checking
the wrong text. It cannot say which historical verdicts were correct.

### Cost and audit trail

The [reading ledger](action-completeness/readings.csv) records at least
**38,737 tokens** across 88 captured responses. Input accounted for
32,513 tokens and output for 6,224, including 834 reasoning tokens.
Reported cache use was zero. The eight interrupted attempts had no
recorded usage. Their cost is unknown. All 96 reservations are spent.
Completed interactions took a median 6.82 seconds and nearest-rank
p95 of 12.48 seconds across the different concurrency settings. These
durations include session setup and exclude the pacing delay.

For each factor value, filter the [paired labels](action-completeness/axes.csv)
by that value and axis. Sum `false_accept`, `false_reject`, `unresolved`,
`joint` and `split`. The two verdict columns use `missing` for an
interruption. Count a false acceptance against observed expected-no
readings and a false rejection against observed expected-yes readings.
Divide splits by jointly decided packets. The ledger contains one row
per reservation. Join by zero-based case, with pass 0 for `first` and
pass 1 for `second`. No source text, model explanations or credentials
are required for this recount.

## Reproduction

The [stimuli and keys](../../crates/eval-harness/participants/dolphinbench/diagnostics/action_scope.py)
use the registration at `1f01e9b6` and wording review at `cd198986`.
The original [controller](../../crates/eval-harness/participants/dolphinbench/diagnostics/read_scope.py)
at `3bef872e` used the [pinned Python environment](DOLPHINBENCH_P0.md)
and Codex CLI 0.180.0-alpha.5.1. The controller checks the disposable
harness checkout, then uses its lock, serialization and accounting
helpers. No released task enters a prompt. The case digest includes
the four private labels and factors alongside the judge inputs.

| SHA-256 input | Digest |
|---|---|
| Codex CLI | `f1216cc853fff4bb8a82febef6aa2b6f5569741df1d35fd69c778127b9e1e268` |
| Cases in the original order | `9baa7c7401015cb35bd7559d1021ddb7a487e537c0eaef9c9bf0407fe086e653` |
| After 8 reservations · `2aa12954` | `97669dde3c9e907e2e579ca6e6640d864b6f748cc375828e26b21cf0d707a0ac` |
| After 12 reservations · `72d52128` | `3ba0ea8583982ecd160cc84c76405fe581d314e04376a7fff56914d96bb3c80e` |
| After 21 reservations · `e261e311` | `41d39e308208b778aef1ac66246b46ea21830a23de092ed2d1e44dd01b17d725` |
| After 52 reservations · `e261e311` | `b9bdc8b3ca25753a04294513768fb552601cf719a7fdee537623325927fe2d59` |

Each private continuation file pins the SHA-256 of the original plan,
the reviewed script hashes and a complete inventory of all previous
attempts by slot, file size and digest. Verify every previous inventory
before extending it. Refuse changes to frozen settings, schedule,
packet text, key, CLI or dependencies other than the reviewed controller
and error reporting. The two passes have separate permutations of
the same 48 inputs. Each reading gets a fresh tool-free session.

For private replay, use the matching code and CLI on PATH. Set `OUT`
to the directory containing the plan, continuation and attempt journals.

```sh
py=target/dolphin-p0/venv/bin/python
driver=crates/eval-harness/participants/dolphinbench/diagnostics
"$py" -I -B "$driver/read_scope.py" --output "$OUT" --replay
```

Replay checks the saved request and settings, isolation, slot identity,
response boundaries, usage, final schema and any existing CSVs. It
starts no model. Only `--execute` and `--resume` start inference.
Any future run needs a fresh budget and directory. To reconstruct
the original plan alone, use `--freeze` with the original controller
in a fresh private directory.
