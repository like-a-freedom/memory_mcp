# Remember contract progressive disclosure design

**Status:** Approved 2026-12-24

## Intent

Reduce format hallucinations and non-following of `remember` rules by
surfacing each rule at the smallest layer where the agent needs it. The
observed failure was a date-only `observed_at` (`2026-12-24`), followed by a
corrected batch reusing the original `idempotency_key`. Both rules existed
only in `skill://memory-capture/SKILL.md`, while the tool description said
"Use a stable idempotency_key for safe retries."

## Goals

- Keep `tools/list` and field schemas short: no examples, rationale, or long
  guidance in the always-loaded surface.
- State the minimum rule for correct input at each field.
- Keep examples and the all-rejected batch rule in the capture skill.
- Put the concrete format example and the conflict rule in the error shown
  when the agent actually fails.
- Preserve idempotency semantics and the existing output schema.

## Non-goals

- Accept date-only `observed_at` or `valid_from` values.
- Release or rebind an `idempotency_key` when every item is rejected.
- Add `guidance` to the `remember` output schema.
- Change behavior of other tools.

## Anti-goals

- Duplicating examples and explanations in `tools/list` or field descriptions.
- Weakening exact-payload retry protection to hide the all-rejected trap.

## Approaches considered

1. **Verbose inline contract** (examples and rationale in field descriptions):
   rejected because it violates progressive disclosure and increases the
   always-loaded token cost.
2. **Response `guidance` field or key release on all-rejected batches**:
   deferred/rejected. The first expands the output contract; the second
   weakens deterministic replay of recorded item refusals.
3. **Layered progressive disclosure — selected.** Short identifiers and
   one-line field rules in the schema, details in the skill, concrete
   recovery in errors, full contract in specs and tests.

## Design

### Layer 0 — `tools/list`

`remember` description:

> Store a batch of observations. Reuse idempotency_key only for an identical
> resend; after any edit use a fresh key. Rules:
> skill://memory-capture/SKILL.md.

### Layer 1 — input schema fields

- `observed_at`: "RFC 3339 instant with offset (not a calendar date); omit
  when the time is unknown."
- `valid_from`: "Start of validity as an RFC 3339 instant with offset (not a
  calendar date)."
- `idempotency_key`: "Binds the exact batch, including rejected items. Reuse
  only for an identical resend; after edits use a fresh key."

No examples or rationale in schema descriptions.

### Layer 2 — capture skill

Update `skills/memory-capture/SKILL.md`:

- fresh key per independent submission; reuse only for an identical resend;
- a batch key binds the exact batch even when every item is rejected;
- corrected failures require a fresh key;
- RFC 3339 example for `observed_at` and `valid_from`; a date alone is
  rejected and `observed_at` may be omitted when the time is unknown.

### Layer 3 — error responses

- `invalid_timestamp` message for `observed_at` and `valid_from`: "Use an RFC
  3339 instant with offset, for example 2026-12-24T09:00:00Z; a calendar date
  alone is rejected."
- `idempotency_conflict` message: "The key is bound to the original request.
  Resend it unchanged or use a fresh key."

### Layer 4 — reference docs and tests

- Update the example error in
  `docs/superpowers/specs/2026-12-13-agent-memory-interface-design.md`.
- Update the `remember` row in `README.md`.
- Update the pinned `invalid_timestamp` assertion and add schema assertions
  for the three field descriptions and the tool description.
- Add a characterization test that a fully rejected batch binds the retry
  key: a corrected retry under the same key conflicts and a fresh key stores.
  The behavior is unchanged by this design; the test pins it against future
  semantic drift, while the copy assertions detect contract-text drift.

## Constraints and trade-offs

- A new invalid format still costs one rejected call before the error reveals
  the example. This is accepted to keep the always-loaded surface minimal.
- Existing replay and authorization semantics stay unchanged.
- The pointer to `skill://memory-capture/SKILL.md` is the only navigation
  added to the always-loaded surface.

## Left to the builder

Exact Rust doc-comment/schemars placement, test names, message constants, and
routine verification commands (targeted tests, format, clippy).
