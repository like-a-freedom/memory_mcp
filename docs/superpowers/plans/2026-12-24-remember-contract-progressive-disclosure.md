# Remember Contract Progressive Disclosure Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Surface the `remember` timestamp and idempotency-key rules at the narrowest agent-visible layer without expanding the output schema or changing replay semantics.

**Architecture:** Keep `tools/list` and input schema to one-line rules, keep examples and rationale in `skill://memory-capture/SKILL.md`, and return concrete recovery text only in error responses. Input descriptions are Rust doc comments on `RememberItem` and `SubmittedBatch`; validation messages live beside `RememberItem::validate`.

**Tech Stack:** Rust, rmcp MCP tool schema via schemars 1.2.3, tokio integration tests, SurrealDB in-memory test fixture.

**Spec:** `docs/superpowers/specs/2026-12-24-remember-contract-progressive-disclosure-design.md`

## Global Constraints

- Do not accept calendar-date-only `observed_at` or `valid_from`.
- Do not change idempotency-key binding, replay, or authorization behavior.
- Do not add fields to the `remember` output schema.
- Keep examples and long explanations out of `tools/list` and schema descriptions.
- Preserve pre-existing uncommitted work in the working tree; stage only files/hunks changed by this plan.

## Review Focus

- A date-only `observed_at` remains rejected with `invalid_timestamp` and the new example-bearing message.
- A fully rejected batch still consumes its retry key: the same key with a corrected date conflicts, while a fresh key stores.
- The generated schema contains the three short field descriptions, and the `remember` tool description contains the skill pointer; no output-schema field is added.
- The existing partial-batch replay, malformed-item handling, and authorization tests remain unchanged in behavior.
- The skill URI in the tool description is the real served skill resource (`skill://memory-capture/SKILL.md`).

---

### Task 1: Update the agent-visible contract and characterization tests

**Files:**
- Modify: `crates/memory-mcp/src/memory/capabilities/remember.rs`
- Modify: `crates/memory-mcp/src/mcp/handlers/agent.rs`
- Modify: `crates/memory-mcp/src/tools/agent.rs`
- Modify: `crates/memory-mcp/tests/agent_contract.rs`
- Modify: `crates/memory-mcp/tests/agent_remember.rs`
- Modify: `crates/memory-mcp/tests/agent_wire.rs` (pin the `idempotency_conflict` message)

**Interfaces:**
- Consumes: existing `RememberItem`, `SubmittedBatch<T>`, `RememberBatch`, `MemoryService`, `remember_batch`, `TestAuthority`, `request_database`.
- Produces: no new public API. Schema descriptions from doc comments and updated error messages in `MemoryError::Conflict` mapping and `RememberItem::validate`.

- [x] **Step 1: Write the failing schema and behavior tests**

In `crates/memory-mcp/tests/agent_contract.rs`, update `observation_contract` expected error to:

```rust
json!({
    "code": "invalid_timestamp",
    "field": "observed_at",
    "message": "Use an RFC 3339 instant with offset, for example 2026-12-24T09:00:00Z; a calendar date alone is rejected.",
    "retryable": false
})
```

In the same test, assert:

```rust
assert_eq!(properties["observed_at"]["description"], "RFC 3339 instant with offset (not a calendar date); omit when the time is unknown.");
assert_eq!(properties["valid_from"]["description"], "Start of validity as an RFC 3339 instant with offset (not a calendar date).");
assert_eq!(schema["properties"]["idempotency_key"]["description"], "Binds the exact batch, including rejected items. Reuse only for an identical resend; after edits use a fresh key.");
assert_eq!(
    client.tool("remember").await["description"],
    "Store a batch of observations. Reuse idempotency_key only for an identical resend; after any edit use a fresh key. Rules: skill://memory-capture/SKILL.md."
);
assert!(remember["outputSchema"].get("properties").is_some());
```

Use the existing `client.tool("remember").await` or bind it once if repeated.

In `crates/memory-mcp/tests/agent_remember.rs`, add near the observation-time test:

```rust
#[tokio::test]
async fn fully_rejected_batch_binds_retry_key_until_a_fresh_key_is_used() {
    use memory_mcp::memory::api::{RememberBatch, RememberItem, remember_batch};
    use memory_mcp::memory::episode_store::AgentItemOutcome;
    let db = request_database().await;
    let service = memory_mcp::service::MemoryService::new(
        db,
        "tenant".into(),
        "warn".into(),
        50,
        100,
    )
    .expect("service");
    let rejected = RememberBatch {
        items: vec![RememberItem {
            observed_at: Some("2026-12-24".into()),
            .."dated".into()
        }],
        idempotency_key: Some("facts-v1".into()),
    };
    let first = remember_batch(&service, &TestAuthority::default(), &rejected)
        .await
        .expect("admit batch");
    assert!(matches!(
        first.as_slice(),
        [AgentItemOutcome::Rejected(reason)] if reason.code == "invalid_timestamp"
    ));
    let corrected = RememberBatch {
        items: vec![RememberItem {
            observed_at: Some("2026-12-24T09:00:00Z".into()),
            .."dated".into()
        }],
        idempotency_key: Some("facts-v1".into()),
    };
    assert!(matches!(
        remember_batch(&service, &TestAuthority::default(), &corrected).await,
        Err(memory_mcp::MemoryError::Conflict(_))
    ));
    let fresh = RememberBatch {
        idempotency_key: Some("facts-v2".into()),
        ..corrected
    };
    let stored = remember_batch(&service, &TestAuthority::default(), &fresh)
        .await
        .expect("corrected retry with a fresh key");
    assert!(matches!(stored.as_slice(), [AgentItemOutcome::Stored(_)]));
}
```

Also update the fixture message at the existing replay test (around line 1755) from `"Supply a valid observation time."` to the new message so no stale contract text remains.

- [x] **Step 2: Run the targeted tests to verify they fail**

Run:

```bash
cargo gc test -p memory_mcp --features test-fixtures --test agent_contract observation_contract
cargo gc test -p memory_mcp --features test-fixtures --test agent_remember fully_rejected_batch_binds_retry_key_until_a_fresh_key_is_used
```

Expected: compile succeeds; assertions fail on the old message, missing schema descriptions, old tool description, and (if behavior changed accidentally) conflict replay.

- [x] **Step 3: Implement the contract copy**

In `remember.rs`:

- Add the doc comment `/// RFC 3339 instant with offset (not a calendar date); omit when the time is unknown.` to `RememberItem::observed_at`.
- Add `/// Start of validity as an RFC 3339 instant with offset (not a calendar date).` to `RememberItem::valid_from`.
- Add `/// Binds the exact batch, including rejected items. Reuse only for an identical resend; after edits use a fresh key.` to `SubmittedBatch::idempotency_key`.
- Replace both validation messages with:
  `Use an RFC 3339 instant with offset, for example 2026-12-24T09:00:00Z; a calendar date alone is rejected.`

In `mcp/handlers/agent.rs`, replace the `remember` tool description with:

```rust
Store a batch of observations. Reuse idempotency_key only for an identical resend; after any edit use a fresh key. Rules: skill://memory-capture/SKILL.md.
```

In `tools/agent.rs`, change the `idempotency_conflict` message to:

```rust
"The key is bound to the original request. Resend it unchanged or use a fresh key."
```

- [x] **Step 4: Run the targeted tests to verify they pass**

Run:

```bash
cargo gc test -p memory_mcp --features test-fixtures --test agent_contract observation_contract
cargo gc test -p memory_mcp --features test-fixtures --test agent_remember fully_rejected_batch_binds_retry_key_until_a_fresh_key_is_used
```

Expected: both pass.

- [x] **Step 5: Commit only the code and tests**

```bash
git add -- crates/memory-mcp/src/memory/capabilities/remember.rs crates/memory-mcp/src/mcp/handlers/agent.rs crates/memory-mcp/src/tools/agent.rs crates/memory-mcp/tests/agent_contract.rs crates/memory-mcp/tests/agent_remember.rs
git commit -m "fix: surface remember contract rules progressively" -- crates/memory-mcp/src/memory/capabilities/remember.rs crates/memory-mcp/src/mcp/handlers/agent.rs crates/memory-mcp/src/tools/agent.rs crates/memory-mcp/tests/agent_contract.rs crates/memory-mcp/tests/agent_remember.rs
```

---

### Task 2: Synchronize the on-demand guide and reference docs

**Files:**
- Modify: `skills/memory-capture/SKILL.md`
- Modify: `docs/superpowers/specs/2026-12-13-agent-memory-interface-design.md`
- Modify: `README.md` (if a clean selective stage is possible; do not stage unrelated local edits)

**Interfaces:**
- Consumes: the layer-1 and layer-3 copy from Task 1.
- Produces: matching skill and reference documentation; no code interfaces.

- [x] **Step 1: Update the capture skill**

In `skills/memory-capture/SKILL.md`:

- Line 6: say fresh key per independent submission and reuse only for an identical resend.
- Line 22: state that a batch key is bound even when every item is rejected, and that corrected failures require a fresh key.
- Line 24: give the RFC 3339 example, state that a calendar date alone is rejected, and say to omit `observed_at` when the time is unknown.

- [x] **Step 2: Update the reference example**

In `docs/superpowers/specs/2026-12-13-agent-memory-interface-design.md`, replace the old `invalid_timestamp` message in the example receipt with:

```text
Use an RFC 3339 instant with offset, for example 2026-12-24T09:00:00Z; a calendar date alone is rejected.
```

- [x] **Step 3: Update the README tool row only if it can be staged without touching existing local edits**

Update the `remember` row in `README.md` from "Use a batch `idempotency_key` for retries." to "Reuse a batch `idempotency_key` only for an identical resend; use a fresh key after edits." Stage only that hunk if possible; otherwise leave the working-tree edit unstaged and note it.

- [x] **Step 4: Verify no stale contract text remains in owned files**

Run:

```bash
rg -n "Supply a valid observation time|Use a stable idempotency_key for safe retries|Submit corrected failures separately" crates/memory-mcp skills docs/superpowers/specs/2026-12-13-agent-memory-interface-design.md
```

Expected: no matches in the changed files (the old message may remain only in historical docs if any, which should be reported).

- [x] **Step 5: Commit the docs and skill updates**

```bash
git add -- skills/memory-capture/SKILL.md docs/superpowers/specs/2026-12-13-agent-memory-interface-design.md
git commit -m "docs: align capture guide and contract examples" -- skills/memory-capture/SKILL.md docs/superpowers/specs/2026-12-13-agent-memory-interface-design.md
```

Stage the README hunk separately only if safe; keep unrelated working-tree changes untouched.
