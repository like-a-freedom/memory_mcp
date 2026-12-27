# How often could quoted recall change an action?

## Decision rule fixed before counting

27 December 2026. Decide whether to spend on a task trial of the
[quoted recall correction](DOLPHINBENCH_QUOTE_CONTROLS.md#revised-server)
alone. The intended contrast changes only server search behavior between
the original local 3.5.0 build and `37973292`. Keep the same agent,
tools and instructions, with no advice to use quotes. Use the existing
[five percentage point target](DOLPHINBENCH_STUDIES.md#p2--qualify-the-leading-intervention).

* **Primary screen.** All 600 assignments across the three histories
  in the [25 December run](dolphinbench-2026-12-25/README.md). Every
  assignment counts once, including interruptions and tasks with no
  search. A five-point change requires at least 30 different tasks.
* **Sensitivity check.** Count each arm of the [27 December calibration](DOLPHINBENCH_CALIBRATION.md)
  separately. Each uses 120 previously attempted assignments. The
  empty-store arm can show how the agent phrases requests. It has no
  stored evidence to recover. Never pool arms or add them to the 600.
* **Allowed inputs.** Check the pinned schedules and attempt ledgers.
  From the private native journals use tool request events only. Include
  requests that could have been refused. Ignore assistant answers, tool
  results, source lists, references, grades and application effects.
  Never publish request text or identifiers for individual tasks.
* **Conservative count.** Flag a task on any straight double quote,
  curly double quote or guillemet in `query` or `hints`, including
  unmatched and embedded marks. Include compatibility forms after
  Unicode NFKC. Count fields and styles separately, then take the
  union of tasks. Count every marked query without hints as a possible
  change to descriptive fallback, even when `include_partial` is absent
  or false. Record explicit expansion separately. A marked field can
  also affect strict search with both fields present.
* **Coverage.** A cursor inherits the originating selection within
  its task. An ID read cannot introduce search terms. Keep incomplete
  journals in the count and show the sensitivity to treating *all*
  incomplete assignments as exposed. Reject incomplete file inventories,
  inconsistent tool sequences or mismatched pins. Treat an uncertain
  dispatch as unknown even when the persisted calls look ordinary.
* **Decision.** If the primary union including all interruptions is
  below 30 tasks, retain the correctness fix and defer paid confirmation
  of this change alone. Otherwise assess feasibility on new histories
  before requesting funds. A stress test rich in quotes cannot supply
  the primary estimate.

The ceiling assumes the same requests until the first affected read,
no cross-task effects and no other behavior changes. It counts even a
single possible change as capable of changing the whole task in either
direction. This is a screen for a mechanism on recorded traffic. It
cannot estimate a causal effect on new histories. The three histories
provide descriptive counts only.
