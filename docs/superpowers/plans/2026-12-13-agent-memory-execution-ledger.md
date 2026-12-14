# Agent memory execution ledger

The [implementation plan](2026-12-13-agent-memory-implementation.md) governs scope and ordering.
A partial slice is not a completed task. Tests use isolated databases; no production migration or
cutover has been performed. The legacy `eval-harness` and its redesign are out of scope.

Checklist progress on 2026-12-14: 44 of 61 plan checkboxes complete, 17 of 61 remain open
(27.9%). This counts checklist items, not effort or elapsed time. The denominator includes
deferred evaluation work; partially completed items remain open. Update this count whenever a
plan checkbox changes, and record the evidence before checking one off.

Open dependencies at 44/61:

- 01–02 (9 items) and 14 (3 items) await separate evaluation work. The
  historical Task 01a commit `dd223a95` predates the scope exclusion and
  includes changes under `crates/eval-harness`. Those files are left untouched
  and do not count as acceptance evidence.
- 03.4 has provisional receipt bounds and needs workload qualification. 13.4 needs the
  comparative guidance run.
- 16 (3 items) requires qualification, the final artifact and the owner's
  maintenance window. No production switch or deployment is authorized here.

| Stage | Status | Evidence and remaining work |
| --- | --- | --- |
| 00 | Complete as recorded in plan | Incumbent documentation and catalog disposition are recorded there. |
| 01–02 | Deferred | Evaluation redesign is a separate work package; release qualification remains required. |
| 03 | 03.1–3 complete | Typed admission, selection and withdrawal wired in candidate. Wire examples and schema probes passed. 03.4 has provisional admission and TTL boundary coverage. Nested alias shape verified. Trial receipt bounds checked. Workload measurements remain open. |
| 04 | Storage criteria complete | Isolated identity, revision, receipt, outbox, migration and grant fixtures. Production reconciliation belongs to 15. |
| 05 | Complete on isolated stores | Internal batch recovery, annotations and source dependencies, indexed source search, atomic receipt, job and outbox. Local source processing v1 recovers after process death. Keyed cross-replica replay and unkeyed independence verified. Full authorization matrix remains in 12. |
| 06 | Local cases complete | Episode-owned bindings per ADR-0089. Withdrawal in 07 and live HTTP tenant checks in 12 remain required. |
| 07 | 07.1–3 local criteria complete | Internal source and selective claim withdrawal, addressed correction and scheduled succession. Publication and rendering evidence below. Transport grants belong to 12. |
| 09 | Local temporal criteria complete | Pinned search and addressed reads disclose effective filters and omissions. Strict history replay verified. Access-filtered grounds belong to 08 and opaque handles to 10. |
| 08 | Local evidence criteria complete | Explicit tag restrictions reach relation traversal. Temporal relation endpoints checked before LIMIT. Knowledge assessment rechecks disputes. Procedure outcomes retain separate interpretation. Per-source windows preserve conflicts. Page continuation and final payload limits belong to 10. |
| 10 | 10.1–3 complete | Local and HTTP runtime tests cover pinned references, delayed enrichment, replica continuation, expiry, isolation and eviction. Serialized limits, selector conflicts and pinned window replay verified locally. |
| 11 | Complete on isolated fixtures | Composition, discovery, synchronous adapters, schemas and read-only routing verified. Local and HTTP admission, dispatch and lease fencing verified. Framing, cancellation recovery, retention, unsupported oversize refusal and pre-045 drain verified. |
| 13 | 13.1–3 complete, 13.4 partial | Dedicated operator instances and credential-isolated sessions verified. CLI continuation works in both profiles. Comparative guidance qualification remains open. |
| 15 | Offline preparation verified on fixtures and historical backup | Embedded inspection, pre-conversion record verification and read-only memory ledger checks in primary and tenant admission. Registry ledger checks verified. Embedded rehearsal verified on one legacy fixture. Embedded conversion journal and interrupted mapping recovery verified. Embedded keyed replay, cursor retirement and forward recovery verified. Offline HTTP binding inspection verified on embedded and WebSocket targets. Grant delta for migration 060 checked against a versioned allowlist. Shared embedded HTTP conversion, rehearsal and mapping resume verified for ready and suspended tenants. Split embedded conversion verified. Standalone SurrealKV WebSocket reopening and pre-write rollback verified. Combined 060–063 credential checks verified. Post-write recovery verified on isolated standalone SurrealKV. Mixed mapping extensions, withdrawal integrity, ledger continuity and separate managed index verification covered. The local 2026-11-29 backup rehearsal passed. The fresh cutover backup remains in 16. |
| 12 | Complete on isolated fixtures | Commits `90116fb9`, `846a18f1`, `d3130daf` add verified OIDC authentication time, long-lived verifier revalidation and shared issuance fencing. Account policy and issuance serialization verified. 12.4 verified on Keycloak and upgraded standalone registry. Owner issuance verified end to end on that registry. |
| 14 | Deferred in part | Comparative qualification depends on the separately redesigned evaluator. |
| 16 | Blocked | Comparative qualification and a separate restore of the final production backup must pass before cutover. |

## Sequential review on 2026-12-14

Rows follow implementation checkboxes. File names refer to the owning crate.
A named test is a focused run in this review unless marked as prior evidence.
Release qualification and production operations remain separate.

| Item | Path and evidence |
| --- | --- |
| 00.1 | Counted all 515 tracked Markdown files. The original disposition groups also cover the 12 additions since 503 (ADR +1, superpowers +1, eval documentation +1, evals +1, skills +8, hooks and observability included in the latter group). No new path group. |
| 00.2 | Checked deployed freeze and activation notes against ADRs 0016, 0038, 0053, 0075, 0083, 0084, 0087. handlers/agent.rs requires both test fixtures and the build selector. The released client guidance remains paired. |
| 00.3 | Recomputed the c67953d5 lock hash against AGENT_MEMORY_INCUMBENT_2026-12-13.md. Checked stdio/HTTP recipes and archived lifecycle and stdio authority results. Those are historical runs, not new release measurements. |
| 03.1 | Checked the live batch writer after 5df1e044. Controlled transaction failure, rate refusal and single-source persistence with enrichment passed. A blank position has a rejection receipt and no source. |
| 03.2 | Followed typed admission through BatchWriter, scoped ObservationSnapshot reads and WithdrawalStore. observation_contract, selector_contract and withdrawal_contract passed. |
| 03.3 | Public MCP examples for aliases, procedures, refinement and continuation passed. Escaped attribution regression added in d0386862. |
| 04.1 | Checked migrations 055–057 and the revision writer. Concurrent source creation and unknown legacy revision passed. |
| 04.2 | Inspected map_existing_sources, stable_assertion_key and map_existing_assertions. Legacy mapping and interrupted page recovery passed in 15. |
| 04.3 | Traced owner-key reservation, per-position outcomes and versioned jobs. Failure inserting a job rolled back the source, revision and receipt. |
| 04.4 | Checked revision and HTTP outbox transaction composition. Rejected event rollback, legacy grant preservation and expired upgrade lease recovery passed. |
| 05.1 | Process kill after position zero, concurrent attempts and reopening with delayed processing passed. The submission charge, including a retry, is at the writer. |
| 05.2 | Checked request_store.rs owner, versioned canonical digest, fresh IDs and replay. The real batch writes outcome, job, revision and outbox atomically. |
| 05.3 | Reproduced rejection of a public claim ID. Knowledge now checks current claim, fact, episode and ancestors on admission and reads. MCP claim reference, lost access, retry, withdrawal, intact migration with a rejection receipt and broken dependency checks passed. |
| 05.4 | Checked lexical selection and projection publication plus the HTTP scheduler change in 442e032e. Reopen, withdrawn ancestor and restricted ancestor checks passed. |
| 06.1 | Four agent_identity cases passed, including lower-case lookup, competing candidates and restricted bindings. |
| 06.2 | Checked episode binding writes, alias_expansion and lexical selection. The indexed lookup test verified the array index and original spelling. |
| 07.1 | Competing targeted replacements, current/prior knowledge boundaries, withdrawal during a lease and withdrawn graph edges passed. |
| 07.2 | Checked CorrectionTarget under the write lock and RememberAuthority on CLI, MCP and workers. Untrusted metadata refusal passed. Success requires an injected verified lineage. See ADR-0089. |
| 07.3 | Checked revision and job fencing plus selective disclosure after db61f17f. Competing retries fenced the leased job once. |
| 08.1 | Checked eight agent_evidence cases across copied, circular and independent evidence, units, intention, conflicting citations and procedures. |
| 08.2 | Followed Knowledge assessment after access filtering. Twenty copies did not promote a probe, independent measurements corroborated. Label exposure remains gated on 14. |
| 08.3 | Checked explanation, conflict budget and procedure rendering. Both material quotes remained with a one-source budget and lost permission suppressed pinned disclosure. |
| 09.1 | Six agent_recall cases passed, including distinct event, observation, transaction and effective dates plus tied commits. |
| 09.2 | Checked temporal selection and pinning. Replayed audit and pinned source paths ignored later aliases, conflicts and distractors. Ambiguous range returned partial coverage. Current reads and their handles admit unversioned evidence. Explicit historical reads remain strict. |
| 10.1 | Six agent_pages cases passed, including Unicode traversal during inserts and cross-replica eviction. |
| 10.2 | Traced continuation and shared cache validation. Changed attribution invalidated the cursor. An oversized citation could not issue a non-advancing page. |
| 10.3 | Escaped values shared the serialized budget without skipped positions. Snapshot refinement could not restore a withdrawn cache hit. Bounded conflict pairs leave room for the selected source. |
| 11.1 | Three discovery handshakes and seven candidate wire cases passed. Covered escaped citations inside protocol frames. |
| 11.2 | Checked candidate adapters and build selector against discovery_excludes_legacy_surfaces. Published catalog still awaits 14 and 16. |
| 11.3 | Checked local and durable task adapters after 6591e099. Synchronous replay, disconnect, cancelled prefix, replica retention and expiry of old task results passed. |
| 12.1 | Rechecked write-only refusal, receipt downgrade and tenant ID collision after eviction. Full credential matrix is prior evidence. |
| 12.2 | Traced authorization through middleware, principal and task reauthorization. Downgrade concealed the original receipt. |
| 12.3 | Competing account keys could not both take the final slot. Removing withdrawal policy revoked only affected keys. |
| 12.4 | Reviewed provider-time validation and 061. Prior Keycloak and standalone registry evidence below. Deployment issuer remains a release gate. |
| 12.5 | HTTP tenant enrichment ran through maintenance without manual leasing. Eviction and CLI cross-store isolation passed. |
| 12.6 | Rechecked indirect withdrawal and stale task receipts. Seven existing integration cases have prior evidence at 90041386. |
| 13.1 | Partial stdin failure and import retry passed. Hook failed once during parallel cold starts, passed alone and passed beside import on an initialized session. |
| 13.2 | Traced StorageOnly dispatch. Two cross-process CLI cursor checks passed, including pinning and rejection by a different store. |
| 13.3 | Verified explicit operator credential requirement for manual resolution and session ownership by the opening key. |
| 15.1 | Exercised damaged and intact stores, resume and recovery with embedded fixtures and standalone SurrealKV 4.1.0. Restored a historical physical backup on local copies. |
| 15.2 | Checked preflight and startup fences. Unsupported versions were rejected. A repeat conversion of the restored data produced a byte-identical manifest. |
| 15.3 | Both prepare commands verified with structured diagnostics, script phases, safe failure codes and checkpoint counts. Ran inspect, verify, upgrade-grants, verify-grants, rehearse and convert locally. Verified interrupted mapping resume on isolated fixtures. |
| 15.4 | Automatic current and historical reads after conversion passed, including withdrawal sampling. Checked orphan rejection, original restore and forward recovery. Compared five original tables on restored and converted copies and checked current recall for all 181 sources. See the drill below. |
| 15.5 | Checked the 060–063 grant allowlist and preserved all seven credentials on the restored copy. Exercised receipt, job, handle retirement and post-write retry behavior on isolated fixtures. |

## Evidence log

- 2026-12-14, 15.3 and 15.4 closed. The non-fixture HTTP debug binary prepared
  the local 2026-11-29 restore on SurrealDB 4.1.0 in 36.53 seconds. A temporary
  root principal existed only on the local rehearsal input and its disposable copies.
  Independent SHA-256 checks matched all 45 original files against the cold backup.
  The automatic flow applied four registry scripts and 17 memory scripts per pass,
  reported three legacy keys needing explicit issuance for withdrawal and sampled
  16 sources for current and historical recall in one binding. The separate verify
  returned full_restore. Repeating conversion took 9.73 seconds and returned the
  same manifest. Verified 160 upgrade events correlated to the readiness report,
  64 committed page transactions and no raw tenant namespace or local credential
  in this run. The separate repeat wrote events to MEMORY_LOG_FILE.
  Four focused primary cases and five HTTP cases passed, including a failed page
  followed by resume, split storage, blocked orphan, a missing manifest, a schema
  change with a hidden namespace and a full page of withdrawals before a readable
  record. Package formatting and targeted Clippy passed. This is offline readiness.
  Deployment and fresh cutover verification remain in 16.

- 2026-12-14, 15.3–4 in progress. Both prepare commands passed initial local tests.
  The HTTP non-fixture build rehearsed the historical restore in 35 seconds and
  checked 16 sources, with a successful independent verify. The run exposed a
  namespace in schema.init, reproduced with a pending tenant migration and fixed.
  Review also reproduced zero recall checks when eight withdrawals sorted first.
  Filtering before the limit now reaches the remaining visible source. The narrow
  primary suite passed four cases. Repeat the historical drill with final diagnostics.

- 2026-12-14, 15.3–4 reopened. Three HTTP failure probes produced identical redacted
  events, and the historical drill needed manual command sequencing and a temporary read probe.
  Ruling: automate through offline readiness on a new private destination — the original and
  backup must remain recoverable — switching service traffic and post-write recovery stay in 16.

- 2026-12-14, sequential review 09.2, 10.3, 15.1–5. Closed the three reopened items after
  local reproduction and repair. Restored the physical 2026-11-29 14:59:42 UTC backup in
  isolation. Confirmed the archive checksum before and after the drill. Used a temporary local
  principal only on disposable copies. No server-side testing or production changes.
  The original manifests verified even while current recall hid every unversioned episode.
  After admitting those sources for current reads, large conflict pairs could still block a
  single addressed source. Regression tests reproduced both failures. The fixes preserve strict
  time travel and pin the selection rule, bound conflict citations and disclose omissions.
  Seventeen focused checks passed across evidence, pages, contracts, temporal recall, CLI and
  knowledge. On a disposable converted clone the HTTP tenant runtime checked 181 addressed
  sources individually. With no tags, all 153 permitted IDs returned matching text prefixes
  without fabricated recording times and all 28 restricted IDs stayed hidden.
  The non-fixture HTTP binary on SurrealDB 4.1.0 repeated conversion, verification and a
  pre-write restore check. The repeat manifest matched byte for byte. Independent row digests
  matched for 181 episodes, 2,579 facts, 1,755 claims, 31,986 claim relations and 3,583 entities.
  Registry inspection found four namespaces and one bound tenant. Control migrations advanced
  from 9 to 13 and memory migrations from 34 to 51. Opening the isolated tenant advanced its
  registry compatibility version from 46 to 47. Post-write recovery remains fixture evidence.
  This historical backup cannot qualify the current live database or replace step 16.
  Package formatting and focused Clippy passed. Workspace formatting reported differences only
  in three excluded paired_agent files. Checklist and review matrix match at 44/61.

- 2026-12-14, reopened 09.2, 10.3 and 15.4. Independent digests of five tables matched after two conversions, yet all 181 old episodes lacked a creation revision and the candidate returned no current observation. After restoring current reads the full replay hit a single-source response too large to page. Reproduced both on synthetic data.

- 2026-12-14, 15.3 and 15.5. Added upgrade-grants to the HTTP maintenance binary. An isolated legacy test caught an embedded lock surviving inspection. Explicit shutdown now permits reopening. Suspended registry preparation, split stores, interrupted mapping and two future-version refusals passed. Local copies of the 2026-11-29 backup passed the exact restore, credentials, tenant conversion and repeat checks. A separate application read found a current visibility defect in 09.2 and 15.4.

- 2026-12-14, reopened 15.3 and 15.5. The fixture reproduced the missing offline control upgrade. The previous grant test started the production composition through Rust, while the runbook omitted how to execute this step with writers stopped. No deployment attempted.

- 2026-12-14, sequential review 11–13. Ten wire cases, eight authority and operator cases and five distinct CLI cases passed. Set up a real session before testing precompact so first-run DDL does not compete with its receipt timeout. Kept the production timeout and cold file import coverage.

- 2026-12-14, sequential review 06–10. All 30 focused scenarios passed. Documented that a successful targeted replacement requires a verified connector. No built-in client may borrow authority from agent metadata.

- 2026-12-14, 05.3 rechecked. Kept public claim IDs through admission, bounded ancestor traversal, attributed reads and offline conversion. A nested query exceeded the SurrealDB 4.1.0 parser depth. Split the lookup into indexed steps and reran projected ID, query, sibling and dependent visibility checks.

- 2026-12-14, sequential review 00–04. Reopened 05.3 after the public MCP claim-reference scenario rejected an accessible claim. Crash after position zero, concurrent replay and reopened processing tests passed.

- 2026-12-14, 15.4 and 15.5 rechecked after a38b82ad. Both remote_drill tests passed on disposable standalone SurrealDB 4.1.0 via Docker and WebSocket. The original and converted stores reopened and the recovery copy retained both keyed receipts after a new write. Total this pass 6 rehearsal, 4 embedded recovery, 3 HTTP and 2 standalone cases. No production backup was accessed.

- 2026-12-14, reopened 15.4 and 15.5 during review. A claim linked to a different episode through its fact, a dangling receipt and a dangling job each passed rehearsal before the fix. Added common primary and tenant checks including both dependency endpoints. Four damaged fixtures, the intact legacy copy and withdrawal audit passed. Four embedded recovery scenarios and three HTTP namespace, resume and split-store cases passed. Standalone restore recheck pending.

- 2026-12-14, review 11 / 12. The durable worker now branches on the typed operation outcome for cancellation and retry conflicts. MCP rendering happens once at the transport boundary. Two task authorization cases, receipt output and the selective withdrawal regression passed.

- 2026-12-14, review 03.1 / 05. Removed the test-only production ObservationWriter. The old single-write path omitted the enrichment job. All five fixture users now submit through BatchWriter. Restored write freshness at successful item commit. Six focused integration cases and three controlled admission and charging cases passed.

- 2026-12-14, review 03.3 / 08 / 10. Reproduced acceptance of metadata too large for any page and missing interpretation checks. Bound escaped attribution at admission. Derive verbatim, unverified or conflicting status from permitted quotes only. Mixed MCP admission, storage attribution and two conflict policy cases passed.

- 2026-12-14, review 07.1 / 08. Addressing an independent location claim failed after a sibling budget withdrawal. Fixed the claim-only path with an exact standalone quote and no mixed source attribution. Four candidate contract cases and the raw fallback withdrawal regression passed. No change to qualification status.

- 2026-12-14, review 05.4 / 12.5. The previous namespace fixture manually leased a local job. Real HTTP remember left processing pending after scheduled maintenance. `candidate_http_remember_reaches_tenant_enrichment_without_manual_leasing` now observes completed spans and a foreign namespace refusal. Moved the shared lease loop into Memory. Three targeted outbox, tag and ancestor withdrawal regressions and scoped Clippy passed. ADR-0089 records the registry and database boundaries.

- 2026-12-14, 13.2 complete. With default features plus test-fixtures, both
  `recall_continues_across_processes_only_in_the_original_store` and
  `recall_continues_across_processes_with_pinned_snapshot` failed when a new
  CLI process tried to reuse an in-process handle. Both passed with the shared
  encrypted store (23 filtered). The original store resumed at the next
  character, a foreign store rejected the cursor, and a later write stayed
  outside the pinned snapshot. The existing chacha20poly1305 dependency now
  applies to both profiles. No lockfile or schema change. HTTP replica
  continuation and eviction, served skill manifests, and scoped Clippy in
  both profiles passed. Local Clippy identified a redundant route guard.
  After simplification, modern_catalog_matches_the_built_artifact and
  candidate_grants_read passed. See ADR-0087 and the earlier 13.1–2 entries for
  imports, hooks, inbox, lifecycle and operator evidence.

- 2026-12-14, 03.4 partial. Three `serialized_recall_page_` cases passed in agent_pages (14 filtered). The public response serializer accepted 32,767 and 32,768 bytes and refused 32,769 bytes, counting JSON escapes and UTF-8 before MCP framing. Focused Clippy passed. This checks the final page guard independently of cursor reservation. Trial limits still need workload measurements.

- 2026-12-14, 03.4 partial. Three `projected_claim_quote_` cases verified Unicode brief quotes at 299/300/301 characters and incomplete_citation only on truncation. Three `candidate_task_argument_` cases verified negotiated stdio admission on escaped arguments one byte below, exactly at and one byte over 8 MiB with the default sync threshold. Malformed item isolates admission from indexing. Focused Clippy passed for both targets. HTTP body framing and workload qualification remain separate.

- 2026-12-14, 03.4 partial. Candidate HTTP `candidate_http_maximum_receipts_preserve_every_position` passed with 64 correction refusals through the worker and tasks/get. `candidate_http_maximum_withdrawal_preserves_escaped_ids` initially exceeded the test reader’s 64 KiB on HTTP 200. With a 128 KiB fixture budget for retract alone, both representations preserved 64 escaped IDs. No transport limit changed. Focused agent_wire Clippy passed. See ADR-0087 for sizing. Workload qualification remains open.

- 2026-12-14, 03.4 partial. Four direct Memory API checks reached the writer or withdrawal adapter with 65 positions, a final 262145-byte source, a 513-byte key or a 4097-byte reason. Shared preflight now rejects each before any write. The four admission_rejects cases and six trial_boundary wire cases passed, as did focused Clippy. No change to the trial values.

- 2026-12-14, 03.4 and 13.4 partial. nested_identity_ends_at_alias_strings_without_losing_sibling_positions verified the deepest valid identity path and rejection of nested arrays without losing adjacent receipts. Updated the three candidate skills with tested trial limits. The single modern_stdio_skill_manifests_match_served_resources case passed against the rebuilt binary. Scoped Clippy passed. Comparative measurements remain out of scope.

- 2026-12-14, 03.4 partial. The reference_admission case originally returned lookup errors for 129-byte IDs and 65 references. Bound them before lookup at the typed batch position. The per-observation array uses the provisional 64-ID ceiling. Verified 127/128/129 bytes, 63/64/65 positions and six trial_boundary cases for retry key, query, reason, content, item and selection counts. negotiated_boundary checked synchronous versus Tasks at escaped argument lengths. A maximum escaped withdrawal preserved all 64 positions within 128 KiB on stdio. The controlled clock expiry_and_rebinding passed at 899/900/901 seconds. Scoped Clippy passed. These checks do not qualify the limits against workloads.

- 2026-12-14, 12.2 complete in isolation. keycloak_recent_auth first returned 403 for a stale session and then 403 for an authorized owner. After recent-auth enforcement and scoped candidate issuance it verified missing policy 403, old session 401, explicit owner request 201, remember 403 and a structured retract response. Restarting before provisioning exposed another independent defect. Clock restoration ran ready-only 045 ahead of 041, creating a schemaless tenant_task and preventing FLEXIBLE fields. Using the existing maintenance binding without DDL restored the original restart scenario. The named clock restore and invalid_grants cases and scoped Clippy passed. No issuer or grant changes in production.

- 2026-12-14, 12.5 recovery regression during 12.2. The real provider drill exposed a restart during first provisioning. A dedicated http_crash_recovery fixture remained Migrating at schema 0. After extending first-provisioning admission to this intermediate state it reached Ready at the current schema in one tick. The adjacent NamespaceCreating case passed. Nonzero version checks are unchanged. Focused Clippy passed. SurrealKV emitted a redacted error at fixture teardown in both passing embedded cases. The WebSocket drill checks recovery independently.

- 2026-12-14, 12.4 complete in isolation. keycloak_recent_auth used Keycloak 26.4.7, a real signed ID token and a production HTTP registry on standalone SurrealDB 4.1.0. After replaying 061 the original session still obtained CSRF but lost recent authentication (401). Repeat authorization succeeded (200). Focused Clippy passed for both consumers of the fresh registry fixture. Deployment issuer validation remains a release prerequisite.

- 2026-12-14, 15.4 complete on isolated fixtures. A partially mapped store failed reconciliation before the fix. Both rehearse_extends cases now pass, including rejection of an edit to an existing identity. The page transaction journals only newly added keys. Resume after page failure, retargeted withdrawal rejection and HTTP tenant resume passed individually, as did focused Clippy. See RESTORE_DRILL.md for the two-pass check.

- 2026-12-14, 15.4 partial. rehearse_rejects_retargeted_claim_withdrawal reproduced acceptance of a changed subject. Rehearsal now checks the assertion projection against its episode, subject and comparison key and accepts the intact withdrawal only. Focused CLI Clippy and the one managed-index rebuild test passed (macOS linker emitted the large __eh_frame warning for the lib test). Documented separate catalog recovery and the mixed identity backfill limitation.

- 2026-12-14, 15.5 complete on isolated fixtures. remote_forward_recovery_keeps_both_keyed_receipts wrote through remember_batch with a controlled owner in a ready tenant. A fresh copy of the reopened store preserved both the pre-window and new post-window ID and exactly two source rows after retries. Repeated the pre-write rollback test independently. Both named Docker tests and focused HTTP Clippy passed. This does not certify external OIDC or a production backup.

- 2026-12-14, 15.5 partial. Policy 060-063-credentials-v2 checks the native session digest projected with exactly the 061 epoch reset only when pending. Permits an empty 062 authority table and requires the complete target ledger. One isolated SurrealDB 4.1.0 WebSocket test reproduced false rejection of the reset and acceptance of a missing 063, then passed both boundaries plus policy escalation, recent-session and extra-grant negatives. Focused HTTP Clippy passed.

- 2026-12-14, 15.5 partial. The 060 WebSocket drill accepted an unrelated allow_retract policy expansion. verify-grants now compares protected registry records and the entire tenant inventory as well as credentials. The same isolated 4.1.0 scenario and focused HTTP Clippy passed. A combined 061 session reset still needs an explicit rule.

- 2026-12-14, 15.4–5 partial. A ledger containing revisions 1 and 3 passed rehearsal with clock 3. It now fails. Empty legacy and intact withdrawal histories pass. The nonunique_revision_index_blocks_history_verification case demonstrated that a non-unique replacement index was accepted. Readiness now requires the unique revision index and integer clock and revision fields. Focused Clippy passed.

- 2026-12-14, 15.4 partial. Rehearsal accepted a missing source withdrawal revision and an erased source withdrawal with a surviving audit row. Both CLI cases now pass on the intact copy and reject the damaged original during rehearsal. Reverse checks also cover claim withdrawals and now propagate missing-table errors. Focused CLI Clippy passed. Full historical ledger and derived-data reconciliation remain open.

- 2026-12-14, 15.3 complete for isolated SurrealKV destinations. Resume previously accepted a mismatched catalog digest. Both operators now pin the initial schema, ordered migration names and bytes, and dimension. HTTP also pins its actual expansion iterator. resume_after_failed_page_keeps_committed_source_ids rejected changed metadata without advancing 128 committed rows and then completed all 130 on a matching retry. http_conversion_resumes_after_failed_tenant_mapping and focused Clippy passed. Unsupported online destinations remain refused.

- 2026-12-14, 15.2 complete for supported catalogs. The memory migration path previously accepted a registry ledger. Both startup_refuses_ cases now assert an explicit role mismatch and unchanged INFO FOR DB. Focused Clippy passed. Along with unknown-version and unfinished conversion fences, missing store refusal and unchanged current-schema reruns above, this covers read-only detection before admission. Compatible additive migrations follow ADR-0011.

- 2026-12-14, 15.1 fixture matrix complete. http_rehearsal_maps_identical_episode_ids_in_ready_and_suspended_namespaces retained queued task, pending projection and outbox offset, then rejected swapped source payloads with equal counts. Focused HTTP Clippy passed. Coverage is split across agent_upgrade (unknown catalogs), agent_cli (empty store, legacy mapping, disk failure, interrupted pages, retry and post-open write recovery) and http_registry_storage (split rerun, cold tenant, WebSocket legacy restore and rollback). This completes fixture coverage only. No production recovery claim.

- 2026-12-14, 15.1 partial. interrupted_disk_copy_preserves_source_and_refuses_resume passed with a child-only Unix file size limit. Verified copy failure, rejection of partial resume and identical original inspection. Focused CLI Clippy passed.

- 2026-12-14, 15.1 partial. split_inventory_rejects_stray_tenant_on_control_engine originally returned an empty tenant list despite an unregistered namespace in the separate registry store. Both engines now reconcile extra namespaces. Negative test, positive split conversion with repeat and focused HTTP Clippy passed.

- 2026-12-14, 15.1, 15.3–4 partial. remote_surrealkv_restore_reopens_converted_and_original_stores passed with a disposable Docker SurrealDB 4.1.0 server, suspended legacy tenant, missing source mapping and retained outbox offset. Inspected over WebSocket, stopped the server, converted a private copy, then verified converted and original reports on separately restarted servers. Focused HTTP Clippy passed. No live remote mutation or production backup tested.

- 2026-12-14, 15.1–2 partial. dedicated_remote_inventory_blocks_future_tenant_schema reproduced a suspended tenant with version 999 passing inspection. The same test now rejects it on a fresh WebSocket SurrealDB 4.1.0 via the existing replica range. Focused HTTP Clippy passed.

- 2026-12-14, 15.2 partial. A second conversion of the converted split pair changed the tenant digest while the registry stayed stable. Skip maintenance on complete catalogs with provenance, still require startup preflight and schema readiness. Repeated split_http_conversion_reopens_the_matched_registry_and_tenant_pair now matches the complete report. Focused HTTP Clippy passed.

- 2026-12-14, 15.3–4 partial. split_http_conversion_reopens_the_matched_registry_and_tenant_pair failed on the shared-only implementation, then passed with separate locked sources and paired fingerprints. Nested output refused before creation, original report unchanged, converted pair reopened and inspected. Focused HTTP Clippy passed.

- 2026-12-14, 15.3 partial. Shared embedded HTTP convert and resume now use a registry fence, tenant-local mapping transactions and a finalization journal. The interrupted CLI case failed on an injected tenant event, resumed after removing the fixture fault and rejected a second resume. Repeated the two-namespace rehearsal with checkpointing enabled. Both named cases and focused HTTP Clippy passed. Split and remote conversion are not covered by this path.

- 2026-12-14, 15.2 partial. HTTP startup initially accepted a control registry containing an unfinished conversion journal. The single dedicated loopback WebSocket test now proves refusal during registry preflight before normal catalog application.

- 2026-12-14, 15.3–4 partial. The HTTP rehearsal command now copies a stopped shared engine and checks every binding against its protected manifest before tenant maintenance. One CLI test mapped the same historical episode key in ready and suspended namespaces to distinct public IDs, preserved offset 1341 and suspended status, rechecked the original report and read the reopened destination. Focused HTTP Clippy clean. The control registry must already be current.

- 2026-12-14, 15.5 partial. Replaying HTTP migration 042 reset a retained outbox offset from 1341 to zero once event history was gone. The adapter now runs the unchanged schema DDL and leaves initialization to the monotonic outbox transaction. Both named replay tests passed with and without retained events. Focused Clippy clean.

- 2026-12-14, 15.5 partial. Added full HTTP restore verification and separate API-key verification under 060-read-write-v1. On a dedicated SurrealDB 4.1.0 WebSocket fixture with active and expired legacy keys, full verification passed before migration and failed after the change. Grant verification passed the authorized transition and refused a subsequently inserted withdrawal grant. The inspection listed one reissuance fingerprint without the credential name. Focused HTTP Clippy clean.

- 2026-12-14, 15.1–2 partial. HTTP agent-upgrade inspect checks registry and tenant inventories including suspended tenants. The first isolated WebSocket test on SurrealDB 4.1.0 created a missing namespace while selecting a nonexistent registry. Membership is now checked via [INFO](https://surrealdb.com/docs/reference/query-language/statements/info) before [USE](https://surrealdb.com/docs/reference/query-language/statements/use). Repeated remote reports matched and rejection left the namespace list unchanged. Two embedded tests passed for CLI coverage and a stray database in a known namespace. Focused HTTP Clippy clean.

- 2026-12-14, 15.4–5 partial. The keyed retry retained its original ID, but the live pre-switch cursor was initially accepted. Finalization now retires only ephemeral handles and reconciles the reopened inventory against the expected result. The named conversion and legacy rehearsal cases passed. A separate forward recovery drill verified a fresh post-write recovery copy and read both original and newly acknowledged sources after rebinding. Focused Clippy clean. This requires a readable stopped primary and does not prove remote recovery.

- 2026-12-14, 15.2–3 partial. Embedded convert and resume bind the inspection and lock the source until completion. A forced failure on record 130 rolled back page two, leaving 128 public IDs and the matching checkpoint. Resume retained all 128 and finished 130. Ordinary remember wrongly accepted an unfinished copy before startup fencing. Both named CLI cases now pass, as does offline_identity_mapping_replays_without_rewriting_history with claim checkpoints. Focused Clippy clean. No remote conversion claim.

- 2026-12-14, 15.4 partial. Rehearsal accepted a dangling claim projection before the reverse-link check. Both named CLI cases (orphan rejection and historical source preservation) passed on isolated SurrealKV, plus focused Clippy. Audit and grant checks remain open.

- 2026-12-14, 15.3–4 partial. agent-upgrade rehearse now uses the
  primary maintenance path and historical ID mappers on a fresh isolated
  copy. First replay changed the v4 maintenance attempt. The current schema
  path now checks readiness without creating another attempt. The pre-058
  source fixture retained the original row, received a single public ID on
  the copy, passed full inventory replay and reopen, and left the original
  schema unchanged. Targeted Clippy passed. Partial identity backfills and
  remote inventories still need separate reconciliation.

- 2026-12-14, 15.3–4 partial. Added agent-upgrade verify. Before the
  change the binary did not recognize verify. A 130-row fixture detects
  an edit to the last row with unchanged cardinality. A legitimately empty
  initialized store verifies. A later acknowledged remember on the original
  invalidates the inspection. The first changed-source fixture lacked v4
  provenance, so the final test initializes it through the real CLI.
  The source remains locked while comparing typed record digests. Targeted
  Clippy passed. This checks pre-conversion current records only.

- 2026-12-14, 15.3 partial. Added operator-only agent-upgrade inspect for
  stopped embedded primary stores. Before implementation the CLI rejected
  the command. The first inspection lacked a source digest. Verified missing
  source refusal, two independent working copies with identical physical
  digest and counts, and nested destination refusal on isolated SurrealKV.
  CLI surface snapshot and focused Clippy passed. Inspection opens only
  the verified copy. No logical reconciliation, conversion or switch yet.

- 2026-12-14, 15.1–2 partial. The registry applied a missing predecessor
  alongside a future migration. The same fixture now refuses before backfill.
  A separate interrupted upgrade still recovered without expanding grants.
  The registry uses the compiled SQL bytes for execution and preflight,
  removing the runtime dependency on the build checkout and Docker copy.
  No SQL files changed. Targeted Clippy passed. Image build not exercised.

- 2026-12-14, 15.1–2 partial. The unknown-version fixture changed
  the catalog before failing. A bounded read-only ledger check now rejects
  unknown identities and unsupported states before DDL and before v4 writer
  acquisition in primary and HTTP tenant paths. Isolated unknown-version,
  current replay, HTTP checksum drift and missing item-outcome upgrade passed.
  Checksum drift now fails at preflight, with unchanged database definitions.
  SQL references [INFO](https://surrealdb.com/docs/reference/query-language/statements/info)
  and [SELECT](https://surrealdb.com/docs/reference/query-language/statements/select).
  This does not certify legacy data conversion.

- 2026-12-14, 13.4 partial. Candidate discovery initially returned no
  resources. The wire test now sees three grant-filtered skills and four
  resources with full grants. Two stdio cases verified manifest digests,
  direct read refusal and the read-only subset. The HTTP write-only case
  caught skills and resources advertised without read authority, then passed.
  Checked actual remember, recall and retract help and targeted Clippy.
  Candidate resources are embedded at compilation. The operator and shell
  instructions live in skills/candidate. No new prompt endpoint. Control
  skills unchanged. Comparative qualification remains deferred.

- 2026-12-14, 13.1 complete. The named offline remember process failed
  on the worker NER selector before the change and stored a receipt afterward.
  Source commands retain storage configuration and schema checks but skip model
  activation and embedding recovery. Both lifecycle CLI entry-point cases passed
  (15 filtered). Earlier CLI, hook, inbox, import and operator cases above the
  12.x entries cover the other workflows. Local-only cross-process handles
  remain part of 13.2.

- 2026-12-14, 13.3 complete. First the unlisted key reached dispatch,
  then a second authorized key closed the session of its peer. The stdio
  operator setting initially exposed agent tools. Added server-level catalog
  selection, key allowlisting, action checks and actor-bound session storage.
  Verified operator_stdio_is_separate_from_agent_routes, operator_catalog_requires_explicit_key_for_manual_resolution
  (including the resulting entity inspector resource), operator_session_is_private_to_its_opening_key,
  candidate_grants_full, candidate_writer_denied_indirect_withdrawal,
  session_lookup_and_close_are_tenant_bound and outbox_command_with_stale_version_returns_conflict_without_event.
  Scoped Clippy passed. ADR-0087 and README document the opt-in settings.
  Control routing stays frozen until stage 14.

- 2026-12-14, 13.1–2 partial. Commit 1a1dd1d4 enabled shared source
  publication. Precompact failed against the candidate with tool not found.
  Both entry points now run one bounded import session command using literal
  stdin. precompact_hook_imports_a_recallable_literal passed with an explicit
  empty tag list. Default session tags remain restricted. Two stop hook
  probes verified literal path and URL content and single invocation.
  Scoped Clippy passed. Lifecycle and remote operator checks remain open.

- 2026-12-14, 13.1–2 partial. Both operator file import and inbox
  processing produced zero recall hits before the change. The shared write
  now commits a public source identity alongside the episode revision.
  imported_file_is_recallable_once_after_retry and inbox_revision_exposes_a_single_citable_source_without_another_job
  passed with prepared chunk text and no second inbox projection job.
  Focused HTTP episode/outbox atomicity, live CLI command list and scoped
  Clippy passed. The CLI snapshot was missing the three JSON commands.

- 2026-12-14, 13.1–2 partial. The CLI initially rejected remember. After
  dispatch was added, local recall failed because 074 was HTTP-only.
  Registered the unchanged expansion with the shared migration runner.
  Two agent_cli process cases passed with streamable-http, covering stdin,
  file, partial failure, retraction, continuation and foreign store refusal.
  Ready tenant upgrade and incompatible sealed field rejection passed after
  adding readiness checks. Both table ownership checks passed after assigning
  claim withdrawal to Knowledge and continuation to Memory. MCP receipt_output
  and example_claim_withdrawal_replay and scoped Clippy passed. Without
  streamable-http, handles are still process-local pending dependency approval.
  Reference: [SurrealDB v4 DEFINE FIELD](https://surrealdb.com/docs/reference/query-language/statements/define/field).

- 2026-12-14, 03.3 complete. Initially addressed public assertions were
  unavailable and search returned only raw observations. The candidate now
  exposes a grounded ID and quote after checking revision, valid time,
  policy, withdrawal and source text. Search conservatively substitutes
  only an unambiguous full-text equivalent. A third failure exposed unbounded
  brief quotes. Seven named cases passed after the fixes, including policy
  changes, withdrawal on pinned replay, processing and window continuation.
  Draft 2020-12 validation matched 39 input probes, 11 mutation output
  probes and four captured responses including both claim reads. Scoped
  Clippy passed. These checks do not establish comparative quality.

- 2026-12-14, 03.3 partial. Three new public adapter cases passed.
  example_alias_and_procedure checks separate interpretation and a cited alias,
  example_window_refinement_and_continuation uses issued handles and verifies
  offsets, and example_claim_withdrawal_replay reuses a real projected claim.
  Scoped Clippy passed. Positive claim search and addressed claim output
  still require verification. The support label stays gated by 14.

- 2026-12-14, 12.6 complete. candidate_task_downgrade_hides_prior_reference_receipt
  reproduced a stored receipt on a downgraded credential against the durable
  registry. Matching the grant on load, cancel and queue reuse now hides the
  old task. The same keyed retry gets a new task and reference_unavailable.
  The original write-only owner test still passes. candidate_writer_denied_indirect_withdrawal
  covers archive, decay and correction. Two actual claim correction authority
  cases and two retained/queued wire cases passed, as did scoped Clippy.
  See 90041386 for the seven targeted existing regressions.

- 2026-12-14, 12.5 complete for the candidate. A single projection pass
  through the authenticated tenant's runtime completed its own source job.
  Its sibling with identical episode and source IDs remained pending.
  candidate_namespace_projection_only_advances_its_own_job and the eviction
  regression passed with scoped Clippy. Together with 84117de2, 2b9870aa,
  a28da32f, the candidate resource refusals in 0720fe2c and the existing
  cross_tenant_subscription_is_rejected case this covers the binding checks.
  Operator session access remains separate work in 13.3.
- 2026-12-14, 12.6 partial. Seven exact control scenarios passed, one per
  named target. alternate_tenants_ingest_then_recall_isolated,
  cross_tenant_driver_cannot_cancel_other_tenants_task,
  task_recovers_after_claim_fault, task_get_unknown_task_returns_invalid_params_over_http,
  protected_routes_stay_closed_under_every_auth_shape,
  real_registry_store_admits_ingest_on_mem_engine and
  cross_tenant_subscription_is_rejected. No whole target run.

- 2026-12-14, 12.5 partial. Both candidate_local_store_ tests passed in
  33.10s, 39 unrelated cases filtered out. Two simultaneous processes with
  the same namespace and separate temporary stores could not share a source.
  Sequential processes opening one embedded store under different namespaces
  persisted independent writes with the same retry key. Reopening the first
  namespace recovered its original text. Scoped Clippy passed. This does
  not claim concurrent access to one embedded directory.

- 2026-12-14, 12.2 partial. HTTP candidate_issue_read_only_key_cannot_write
  reproduced a write with HTTP 200 after explicitly requesting read only.
  Propagating the validated selection through provisioning and registry
  insertion changed this to 403. The default issuance authentication case
  passed. invalid_grants_are_refused_without_defaulting_to_write first
  exposed HTTP 500 for a misspelled field. Invalid requests now return 400,
  withdrawal requests 403 pending 12.4. Both targeted regressions and scoped
  Clippy passed. No live provider or production changes.

- 2026-12-14, 12.1 complete. Seven candidate_grants_ API-key cases now
  include legacy initialization and modern discovery separately from direct
  calls. Two candidate_namespace_ cases passed. Different tenants returned
  different source text for identical request, episode and public IDs before
  and after eviction of both runtimes. Only the issuer resolved the alias.
  Using its source in a foreign alias assertion failed identically to an
  absent source and produced no match. Scoped Clippy passed for agent_wire
  and agent_authority. See a28da32f for tasks and 81ac9519 for signed OIDC
  and stdio matrices. These are isolated fixtures, not a provider rehearsal.

- 2026-12-14, 12.1 partial. candidate_task_owner_after_revocation passed with
  a write-only API key and a second key on the same account. The peer could
  neither cancel nor retrieve the task. After scheduler completion the owner
  read the receipt, then revocation denied both retrieval and keyed retry.
  The control http_task_second_key_on_same_account_cannot_read_or_cancel
  case and scoped candidate Clippy passed.

- 2026-12-14, 12.1 partial. Shared grant_cases now enumerates the seven
  nonempty grant combinations. candidate_signed_grants_on_one_tenant_runtime
  used a local signing provider and a single HTTP child to check initialization,
  scoped catalog and direct calls for each token. Seven named stdio process
  cases passed, 32 unrelated tests filtered out. Scoped Clippy passed.
  Filter names for the API-key matrix now use candidate_grants_. No real
  provider verification or production authorization is implied. Updated the
  execution instructions to reflect the requested minimum named regressions.

- 2026-12-14, 12.1 partial. A write-only API key initially discovered all
  three tools. Candidate HTTP now narrows the request router. All seven
  candidate_key_ combinations passed through the authenticated HTTP router
  for discovery and direct dispatch (21 calls). Full-grant HTTP catalog passed
  under both protocols. Scoped Clippy passed. OIDC and stdio matrix remain.

- 2026-12-13, 11.3 complete on fixtures. Pre-045 missing-kind task
  drained by control extraction dispatch with a controlled extractor, one
  artifact and no remaining claim. Fixture retention originally expired at
  creation. Set a live window for the drain and verify expiry separately.
  Candidate initially hid even owner-bound terminal extract results.
  candidate_http_retained_extract_is_readable_only_until_expiry now passes
  alongside the control second-key isolation case and candidate queued
  remember. Oversize without Tasks refused before reserving a key. Scoped
  Clippy passed. These checks cover isolated workers, not an installed
  historical release or the production drain in 15–16.

- 2026-12-13, 11.1 complete. candidate_framed_recall_preserves_escaped_citations
  initially found no next-step guidance. Cursor-only guidance is now budgeted
  before selecting excerpts and omitted on the last page. One synthetic sample
  measured 20,494 UTF-8 bytes for the tool payload and 49,177 for the original
  newline-delimited stdio JSON-RPC response including escaped fallback. The
  fallback matched structured content and two windows reconstructed the source.
  This is a framing check, not a workload limit estimate or HTTP byte claim.
  Handshake regression and scoped Clippy passed. See prior dual-transport,
  schema, error and interrupted task evidence below.

- 2026-12-13, 05.2 complete. candidate_http_retention_preserves_sync_replay_on_new_replica
  ran a real queued write, deleted its expired terminal task via retention,
  then submitted the same key on a new synchronous HTTP replica. Both ordered
  receipts matched and exactly one episode remained. candidate_http_independent_
  unkeyed_submissions returned separate handles for identical arguments. Scoped
  Clippy passed. Earlier concurrency, process-kill, rejected position, owner,
  lease and digest evidence below still applies. These checks do not qualify
  deployment or the full 12 transport matrix.

- 2026-12-13, 11.3 / 12.5 review. A tenant task initially contained
  API-key scope strings, contrary to 04. Now the key binding is a digest
  over the verifier and length-delimited grants. Worker permissions come
  from the current registry key. The OIDC path retains expiry and scoped
  operation decisions without a raw subject, bearer or scope string.
  HTTP revocation, expired worker recovery and scoped Clippy passed.

- 2026-12-13, 11.3 partial. candidate_http_recover_cancelled_prefix_and_resume
  previously returned cancelled without committed receipts after losing a worker.
  A fresh scheduler now recovers stored and unfinished from the item ledger,
  releases the partial fingerprint and completes only the missing position on
  retry. Both cancellation recovery regressions for extract, both remember queue
  cases and scoped Clippy passed. This is an isolated expired-lease fixture.

- 2026-12-13, 11.3 partial. candidate_http_queued_remember_survives_disconnect
  initially got an oversize refusal. The actual HTTP router and maintenance job
  now return a single keyed task and ordered stored/rejected receipts.
  candidate_http_revoked_worker initially found Completed after revocation.
  Now Failed, no task result and no episode. Synchronous HTTP and local Tasks
  regressions, three scoped credential/ownership cases and scoped Clippy passed.
  HTTP uses one credential-bound task kind per catalog. No verifier, bearer
  or raw OIDC subject is persisted. Crash cancellation recovery, retention
  and replay checks remain open.

- 2026-12-13, 05.2 and 11.3 partial. Both remember_lease_blocks_stale_
  scenarios previously committed through an obsolete handle. Reclaim by the
  same worker now prevents both a stale observation and a stale rejection.
  Neither leaves an episode or receipt. The new lease commits successfully.
  Lease, task kind, actor, cancellation, tenant and expiry are checked inside
  the item transaction using [SELECT FOR UPDATE](https://surrealdb.com/docs/reference/query-language/statements/select#the-for-update-clause).
  Local cancellation replay and scoped Clippy passed. The HTTP scheduler
  still needs to supply the lease and revalidate the credential.

- 2026-12-13, 11.3 partial. With migration 043’s unique index in the
  fixture, cancelled remember retries hit duplicate fingerprint. The queue
  also accepted one extract artifact for an entire remember. Both remember_queue_
  cases now pass alongside extract deduplication and cancellation recovery.
  Artifact creation and recovery require extract (including missing kind).
  Library Clippy passed. Checked [UPDATE](https://surrealdb.com/docs/reference/query-language/statements/update)
  and [indexes](https://surrealdb.com/docs/reference/query-language/statements/define/indexes)
  against SurrealDB 4.x. No applied migrations changed.

- 2026-12-13, 05.2 and 11.3 partial. candidate_local_task_converges_with_synchronous_keyed_write
  failed on oversize admission, then returned the same stored and rejected receipts
  through Tasks and sync. cancelled_task_replay_recovers_only_committed_positions
  first lost the stored position, now returns stored and unfinished. Reference
  revocation regression and scoped Clippy passed. Task IDs isolate independent
  unkeyed calls. HTTP leasing, recovery and grant checks remain open.

- 2026-12-13, 11.1 partial. handle_refusal and candidate_malformed_item both failed
  on missing error fields, then passed with cursor, snapshot and idempotency_key
  attribution and non-retryable guidance. Only the reserved request digest conflict
  maps to idempotency_conflict. Scoped Clippy passed. Interrupted task replay and
  full protocol accounting remain open.

- 2026-12-13, 11.2 complete. Two candidate_discovery cases cover generic discovery,
  tool descriptions, direct legacy invocation, empty resource and template listings,
  disabled skills (-32601), resource refusal and HTTP subscription rejection. An actual
  stdio child with only memory:read listed just recall and returned an empty search
  while refusing remember and retract. Scoped Clippy passed. Catalog selection and
  suppression happen before legacy resource, skill and task handlers can run. No
  duplicate parser or handler was added inside those modules.

- 2026-12-13, 03.3 and 11.1–2 partial. processing_is_live_only_on_initial_addressed_read
  first returned no job status. It now reports pending for both repeated positions,
  with processing_pending. Snapshot replay omits live state. One existing versioned
  job query runs after access checks for distinct IDs. Rechecked the SurrealDB 4.x
  [SELECT reference](https://surrealdb.com/docs/reference/query-language/statements/select).
  Recording-window regression, independent validation of the addressed reply and
  scoped Clippy passed. Claim search and claim-addressed examples remain open.

- 2026-12-13, 11.1–2 partial. addressed_output initially exposed null attribution
  fields and an empty reference list. Typed page rendering now omits both and uses
  the same serialized representation for sizing and discovery. Actual remember and
  addressed recall payloads validated against their published output schemas.
  Two filtered regressions covered escaped page bytes and cursor window refinement.
  Scoped Clippy passed. Pinned pages still disclose unversioned_processing, without
  claiming to know the historical job state.

- 2026-12-13, 11.1–2 partial. receipt_output failed because the candidate had no
  outputSchema. Typed ordered receipts and the shared failure payload now generate
  both mutation schemas. The named test, mixed observation contract and scoped Clippy
  passed. Draft 2020-12 validation matched 7 remember and 4 retract output probes,
  including missing fields, unknown status, warning, rejection and envelope refusal.

- 2026-12-13, 03.3 and 11.1–2 partial. Both observation_contract and
  withdrawal_contract failed on missing minItems. After correction both passed,
  including ordered mixed outcomes and an unavailable target. Tools/list validated
  independently with Python jsonschema Draft202012Validator plus RFC3339 checking
  on 16 recall, 17 remember and 6 retract inputs. No mismatches in these probes.
  Runtime-only checks and provisional byte limits are recorded in the spec.
  Scoped Clippy passed. Full wire examples and output contracts remain open.

- 2026-12-13, 03.3 and 11.1–2 partial. The stdio selector_contract caught explicit
  null window axes being interpreted as omission. After rejecting nested nulls the
  named test passed. Independent Draft 2020-12 validation of tools/list caught cursor
  plus query and cursor plus ids passing the initial oneOf. After moving the sole-field
  rule to dependentSchemas all 16 selector probes matched expectations. Scoped Clippy passed.

- 2026-12-13, 03.2 complete, 11.1–2 partial. The 129-byte second target originally
  allowed withdrawal of the first source. The candidate now refuses the envelope with
  field ids and addressed recall proves no mutation. Selection and withdrawal share
  ID limits. The typed operations use RememberAuthority, RecallPages with authenticated
  owner and policy, and RetractAuthority. Moved wire decoding into tools/params.rs.
  Rechecked candidate lifecycle, malformed position replay and selector conflicts by
  name. Scoped Clippy passed. Trial key and reason caps (512 and 4096 bytes) remain
  subject to measurement in 03.4.

- 2026-12-13, 11.1 partial. Verified tools/list in stdio and in-process HTTP for
  both initialize (2025-11-25) and per-request metadata (2026-07-28). Control with
  mcp-apps advertises eight names and candidate three. The HTTP candidate returned a
  committed source and addressed content across two authenticated requests despite
  task capability advertisement. Existing control task isolation regression passed.
  Run candidate-only cases with --include-ignored and the candidate build variable.
  This tests fixture artifacts, not deployed A or sealed qualification.

- 2026-12-13, 11.1–2 partial. candidate_malformed_item_preserves_sibling_and_retry_identity
  first got a whole-call invalid_arguments. Now malformed identity and explicit null time
  receive indexed refusals, a valid sibling commits, identical replay returns the same
  receipts and changing only the malformed item conflicts. The original observation-time
  regression passed (51 cases filtered out). Scoped Clippy passed.

- 2026-12-13, 11.1–2 partial. The modern stdio catalog returned eight names in the
  candidate before routing and the lifecycle had no tool payload. Both agent_wire
  cases pass with test-fixtures and MEMORY_MCP_AGENT_CATALOG=candidate at compile time.
  The lifecycle checks text fallback, mixed receipts, immediate addressed recall,
  withdrawal replay and suppression. Scoped Clippy passed. Candidate-only trial
  limits are 64 items and 256 KiB per source within the synchronous byte cap.
  Qualification must measure these limits. No change to release catalog selection.

- 2026-12-13, 12.2 partial. Both stdio_grants_ tests failed before router filtering
  (eight visible tools and an accepted write task under read-only configuration).
  Both passed after restricting the startup catalog and checking membership before task
  admission. Empty and invalid grant probes exited 1 without initializing storage.
  Three HTTP candidate scope tests and unknown tool rejection passed after sharing
  the operation mapping. Scoped Clippy passed. Candidate wire behavior remains in 11.

- 2026-12-13, 12.1–2 partial. HTTP task ownership now survives separate dispatches.
  Seven filtered library cases cover actor-specific deduplication, foreign cancellation,
  operator task isolation, owner cancellation and OAuth write scope. The HTTP
  http_task_second_key_on_same_account case exercises real routing, tenant storage,
  worker decoding with a controlled extractor and completed payload retrieval.
  A second key received -32602 before and after completion. Scoped Clippy passed.
  This covers extract. Remember worker authorization belongs to 11 and 12.

- 2026-12-13, 12.2 partial. The modern server/discover returned 403 for write-only
  OAuth despite allowing initialize. Both now require any explicit memory permission.
  Green write_only_oauth_can_discover_the_modern_server, signed_oauth_token_without_memory_scope
  and candidate_recall_requires_read_scope. Scoped library Clippy passed. No change to
  task access before task ownership enforcement.

- 2026-12-13, 12.2 and 12.4 partial. withdrawal_downgrade and expiry_invalidates
  passed on isolated registry adapters. Existing principals and warmed bearer caches
  reject expired and revoked keys across independent authenticators. Scoped Clippy passed.
  upgrade_does_not_trust_creation_time passed against embedded SurrealDB. No supported
  live OIDC provider was configured for rehearsal. Owner issuance remains disabled.

- 2026-12-13, 12.3 complete with 934ea6f0. Red stale_preflight_limit allowed a
  second key after a downgrade to one. Green stale_preflight_limit, competing_account_keys,
  account_policy_removal, both agent_key_issuance_race cases and the single
  http_local_admin two_administrators_racing_the_last_key_slot case. Scoped Clippy passed.
  The two real adapters serialize issuance on account authority and enforce limits in
  the transaction. This does not qualify the owner-authenticated route or production.

- 2026-12-13, 12.1–3 partial. Missing policy formerly issued a withdrawal key.
  Removal left it active. Red/green agent_authority verifies both fixes, account
  isolation, downtime on event drift and the final slot. agent_key_issuance_race
  verifies concurrent policy downgrade conflicts. Scoped Clippy passed. Raw key
  creation is fixture-only. The OIDC cap still needs transaction-time verification.
  No public withdrawal issuance, external provider rehearsal or production changes.

- 2026-12-13, 10.3 complete with e315d41e. Initial compilation failed on missing
  RecallParams and RecallPages::recall. Green recall_selector_conflicts and
  recall_cursor_preserves_window cover sibling rejection, cutoffs, window replay
  and refinement. Green current_snapshot_refinement and query_cursor_keeps_order
  verify live withdrawal checks and stable replay. current_and_historical_keys_do_not_alias
  passed alone (platform linker warning). Scoped Clippy with warnings denied passed.
  Stage 12 policy precedes stage 11 wire dispatch.

- 2026-12-13, 10.3 partial. Red escaped_items returned two escaped 20,300-byte
  observations in one page. Green escaped_items and unicode_cursor verify pagination,
  exact content and public payload. oversized_attribution rejects metadata that cannot
  fit instead of issuing an empty cursor. withdrawn_target verifies live reauthorization.
  The memory page reserves a 64-byte handle and the MCP adapter verifies the final
  serialized value before framing. Transport dispatch belongs to 11.

- 2026-12-13, 10.1–2 complete at the runtime boundary. RED missing HTTP recall path and a cloned handler still issuing after eviction. GREEN replica_cursor_resumes_in_same_tenant_until_issuing_runtime_eviction with two independent HTTP pools and two provisioned namespaces in embedded SurrealDB. ready_legacy_tenant_receives_missing_catalog_before_runtime_admission verifies additive upgrade, expiry and preserved data. recall_admission_limits_one_actor_and_the_whole_namespace_atomically exercises both retention bounds. Local Unicode, expiry and delayed projection controls passed. Scoped Clippy passed. ADR-0087 documents recovery limits. Network dispatch and operation grants remain in 11–12.

- 2026-12-13, 10.1–2 partial. RED missing query continuation and undetected dependency drift on unchanged text. GREEN query_cursor_keeps_order_across_projection_and_insert_and_replays_identically and changed_attribution_invalidates_a_cursor_even_when_the_text_is_identical (2 selected, 6 filtered). Scoped Clippy passed. Pinned order is replayed by authorized source references. Alias evidence is resolved again and checked together with content, attribution, timestamps and conflict evidence. Query text is confined to bounded local state (4096 bytes), outside opaque handles. The initial local selection is limited to 64 sources with explicit truncation.

- 2026-12-13, 10.1–2 partial. RED missing LocalRecall, oversized ID list accepted and no controlled expiry. GREEN agent_pages targeted six cases for scalar reconstruction across an insert, snapshot refinement, invalidation on withdrawal or foreign access, revoked grants on consumed positions, selection limits, expiry and replacement of a runtime binding. Scoped Clippy passed. Pinned revisions plus a digest of ordered visible text and conflicts avoid caching bodies. The assembled-context cache buckets time and cannot supply exact offsets or act as authority. Initial process-local limits are 64 IDs, 128 bytes per reference, 64 handles per actor and 512 per bound runtime, expiring after 15 minutes. Revisit during workload qualification.

- 2026-12-13, 08.3 local criteria complete. RED missing detail rendering. GREEN source_detail_bounds_verbatim_text_and_reports_scalar_continuation, full_detail_accounts_for_json_escape_expansion_before_cutting_a_source, procedure_recall_preserves_failure_beside_success_and_separates_interpretation and one_source_budget_preserves_both_conflict_quotes_and_public_references (4 selected, 24 filtered). Scoped Clippy passed. ADR-0084 records the per-source limits. Procedure observations remain ordinary source text per spec. Reviewed procedure_store, which owns gated promotion only, and deliberately kept it off the read path. No execution, promotion or support labels. Continuation and whole-envelope budgeting remain in 10.

- 2026-12-13, 08.2 local criteria complete. RED derived_claim_cannot_manufacture_a_conflict_with_its_own_basis published a changed summary as a competing observation. GREEN alongside one_source_budget_preserves_both_conflict_quotes_and_public_references. The authorized relation query now projects dependence in the same round trip. Source links alone cannot verify assertion-level ancestry. Verified the ancestor withdrawal and 33-counterpart/four-query controls (two lib tests, 3226 filtered), plus scoped Clippy. See ADR-0088. No public assessment labels or inferred acquisition credentials.

- 2026-12-13, 08.2–3 partial. RED no conflict references on source reads, then lost conflict on a non-verbatim quote. GREEN one_source_budget_preserves_both_conflict_quotes_and_public_references, conflict_citations_recheck_fact_permissions_on_pinned_reads and unverifiable_conflict_quote_retains_public_references_with_partial_coverage (3 selected, 22 filtered). Search and addressed reads share the same bounded Knowledge traversal and rollout policy. A missing authorized endpoint suppresses the pair. An unverified quotation retains both accessible public references with IncompleteCitation. Scoped Clippy passed. Full serialized response budgeting and transport remain open.

- 2026-12-13, 08.2 partial. RED temporal_relation_hydration_caps_counterparts_and_batches_database_reads returned Unknown despite a verified contradiction among the first 32 counterparts. GREEN after making material conflict dominate ambiguity and incomplete traversal. The same test still requires truncation disclosure and four database calls. Scoped Clippy passed.

- 2026-12-13, 08.3 partial. RED newer_derivation_cannot_displace_primary_observation_and_keeps_its_reference selected the newer report at limit one. GREEN after ranking authorized references before full source hydration in one SELECT. A known derivation sorts behind direct matches and retains its visible based_on IDs through both query and addressed reads. Lack of a dependency is not proof of independence. Also passed the two ancestor controls, pinned alias replay, recording time, opposite procedure outcomes and scoped Clippy.

- 2026-12-13, 08.1 local scenarios complete, 08.3 partial. RED missing source attribution. GREEN procedure_recall_preserves_failure_beside_success_and_separates_interpretation on the batch writer, pinned query and addressed read. Both share one observation decoder. withdrawal_changes_only_the_assessment_whose_visible_basis_changed covers the policy with prefiltered witnesses. Actual withdrawal and re-extraction storage checks are recorded under 07 including withdrawn_budget_stays_hidden_across_rebuild_without_erasing_location_or_witness. Scoped Clippy passed. Verified acquisitions remain controlled inputs in tests. No procedure promotion or public support labels.

- 2026-12-13, 08.1–2 partial. Added the Knowledge support policy and connected contradiction checks to temporal relation reads. RED missing API, stale qualifier, incomplete and inconsistent summaries, and measurement authority for preferences. GREEN named agent_evidence cases including independent versus shared measurements, twenty copies, ten versus one, incompatible units, cycles, revoked basis, unknown origin and authenticated preference. Three named storage controls passed after giving contradiction fixtures distinct values of one subject, preserving their direction, query-count, depth and breadth assertions. Scoped Clippy passed. ADR-0088 records the attestation boundary. Persisted rows still provide no verified measurement tokens. No public labels.

- 2026-12-13, 08.1–2 partial. RED hidden_candidates_are_indistinguishable_from_absence_at_scan_limit and hidden_episodes_do_not_displace_raw_evidence_or_signal_truncation returned empty results after inserting 251 restricted rows at a fixed fixture revision. GREEN both entire responses match the baseline after applying tags before LIMIT on direct, scan, subject and episode paths. Explicit grant control and scoped Clippy passed. Rechecked the fact case after deduplicating the SELECT. This covers tag visibility, not all derived dependencies.

- 2026-12-13, 08.2 partial. Strengthened temporal_relation_reads_do_not_hydrate_policy_denied_counterparts failed with a one-sided supersession. Pushed claim, episode, fact and relation tag checks before bounded selection in the Surreal adapter. GREEN named regression, withdrawn_counterpart_cannot_consume_the_only_relation_slot and explicit_empty_grants_exclude_private_counterevidence with a positive private grant control. Scoped Clippy passed. The macOS lib-test linker warned about compact unwind table size.

- 2026-12-13, 08.1–2 partial. RED agent_evidence explicit_empty_grants_exclude_private_counterevidence exposed Conflicting instead of Current. GREEN after preserving None versus Some(empty) across current and strict relation reads. Full restricted responses equal, unrestricted control retains the contradiction. Named temporal_relation_reads_do_not_hydrate_policy_denied_counterparts and scoped Clippy passed. Review still requires pre-limit policy filtering and hidden versus absent parity for directional relations.

- 2026-12-13, 09.2 local source selection. RED missing snapshot methods, GREEN agent_recall ambiguous_range_preserves_candidates_and_discloses_partial_coverage and addressed_sources_report_effective_window_and_unavailable_positions, scoped Clippy clean. Both reads reuse the pinned boundary. Unapplied ranges and unversioned paths have explicit limitations independent of hidden row counts. Event matching remains limited to explicit occurrence days. No MCP exposure yet. Review found loss of explicit empty tag restrictions in historical relation traversal, addressed next in 08.

- 2026-12-13, 09.1 complete. agent_recall historical_audit_replays_identical_evidence_after_later_conflict_and_distractors verified the live conflict and equality of the entire pinned result. missing_creation_revision_does_not_invent_a_recording_time verified exclusion on pinned lookup. Both targeted cases and scoped Clippy passed. Earlier temporal cases are recorded below.

- 2026-12-13, 09.1–2 partial. Projection dropped two dated records and
  substituted observation time for both an explicit hint and ambiguous
  starts. Scoped hints now preserve each assertion's date. Ambiguity returns
  a stable warning on replay and leaves starts unknown. Further red cases
  showed premature Current status and a fabricated contradiction. Six named
  agent_recall tests, the attribution and revision-boundary controls, and
  scoped Clippy passed. ADR-0089 documents the conservative grammar. Tests
  exercise the projection path with separate facts from one stored source.
  They do not imply that the mention worker extracts claims.

- 2026-12-13, 09.1–2 partial. The November decision was missing from an
  event window. One embedded scenario now selects only the dated occurrence
  among six sources with December observations, January recording and February
  validity hints. A hint alone gives no event. Scoped Clippy passed. Raw
  event coverage is deliberately partial. Only a single explicit occurrence
  statement with an ISO day fully contained in the interval qualifies. No
  claim of general natural-language event extraction or hint application.

- 2026-12-13, 09.1–2 partial. Both pinned source paths and alias selection
  apply half-open observation or recording bounds before limiting. Five
  focused tests cover UTC date and offset normalization, an exclusive edge,
  explicit override, undated sources, conflicting cues and invalid bounds.
  Scoped Clippy passed. An unresolved axis leaves the range unapplied. Raw
  event matches still require occurrence evidence. Coverage disclosure and
  claim applicability remain open.

- 2026-12-13, 09.1–2 partial. EpisodeStoreClient::observation_snapshot
  binds addressed reads, source search and identity expansion to one namespace
  and the same cutoff resolver as historical context. Pinned ranking uses
  match membership and immutable revision order. Mutable job details are
  omitted. New tests verified later aliases and repeated-term inserts cannot
  change pinned results, and that withdrawal still removes a pinned source
  on both paths. The valid_at-only control and scoped Clippy passed. The
  public handle and disclosure of omissions remain for 10–11.

- 2026-12-13, 09.1–2 partial. Both addressed and search reads returned
  ingestion time even when the source committed later. Select the timestamp
  attested by its episode creation revision on both paths. Preserve unknown
  recording time without revision evidence. The two specific agent_recall
  cases and scoped Clippy passed.

- 2026-12-13, 09.1–2 partial. A valid_at-only read missed both committed
  facts when the ledger clock led request time. Resolve the omitted knowledge
  bound from the committed head. Explicit known_at is capped at the captured
  revision. Three agent_recall tests passed (leading clock, tied commits at
  equivalent offset, empty prehistory) and scoped Clippy passed.

- 2026-12-13, 07.3 local completion. The map initially retained a withdrawn
  hub. The new embedded test verifies degree, independent edges, stored
  summaries, neighbor reads and rebuild input. The ancestor regression and
  map ranking / RPC test also passed (three named tests, scoped Clippy clean).
  Stored community summaries have no edge lineage. Withhold an entire group
  touching a suppressed edge, including expired edges, even if some of its
  membership could be justified independently. Cleanup still sees every row.
  Publication uses the worker fence and revision-ordered claim eligibility
  described below. An overlapping review may leave an audit fact, which is
  ineligible for active rendering. Stage 09 owns explicit temporal audit and
  12 owns authenticated transport verification.

- 2026-12-13, 07.3 partial. In an embedded transaction the worker update
  succeeded and an ancestor withdrawal committed before the worker commit.
  The stale commit initially succeeded. The publication now conflicts and
  leaves mentions unpublished. The race, direct withdrawal, policy change
  and process-kill recovery tests passed individually or with named filters.
  Scoped Clippy passed. ADR-0089 records the clock conflict trade-off.

- 2026-12-13, 07.2 domain checks complete. With one fixed knowledge
  revision the predecessor goes from Current to Historical at the exact
  successor start. An ordinary overlapping update marks both sides
  Conflicting. Successful correction with a verified lineage does not
  authorize withdrawal. Two focused historical_context cases and
  successful_correction_does_not_confer_withdrawal_authority passed with
  scoped Clippy. See ADR-0015 for the effective end represented by the
  committed relation. 09 and 12 still own public recall and grant binding.

- 2026-12-13, 07.3 partial. Rebuilding the withdrawn budget under a new
  subject key resurrected claim:renamed. Eligibility now uses publication
  order as well as the original slot. The renamed, split and rebuilt records
  remain in storage. The existing location and independent witness survive.
  Three focused embedded claim cases and scoped Clippy passed.

- 2026-12-13, 07.2–3 partial. A withdrawn upstream document still allowed
  a targeted correction to a derived assertion. Knowledge now checks the
  same bounded ancestry predicate as raw Memory reads, including both
  relation endpoints and the correction transaction. The previously accepted
  write is refused without closing the assertion. Four agent_retract tests,
  three embedded claim tests and scoped Clippy passed. Earlier knowledge
  cutoffs cannot revive the withdrawn dependency.

- 2026-12-13, 07.3 partial. A lifecycle session retained a count of one
  after withdrawal. The dashboard and periodic stock pass now use visible
  sources for active facts and archival candidates. Read only source IDs
  and ordering fields for those counts. The new session regression, archive
  and restore, diff control, seeded stock pass and scoped Clippy passed.
  The existing scan limits remain. Community totals count stored groups.

- 2026-12-13, 07.2 partial. Two additional red valid-time cases exposed
  premature visibility with no observation date and late visibility with
  a June observation of a February correction. The historical fallback now
  checks the committed correction before using its inherited start. All five
  named correction tests and scoped Clippy passed. Full temporal recall
  and authority binding remain assigned to 09 and 12.

- 2026-12-13, 07.2 partial. Both current recall and the closure revision
  returned only Atlas budget 20 after a correction to 30. The same valid
  time now yields 20 before the revision and 30 at closure. Current recall
  returns 30. Three agent_retract tests, two withdrawal controls and scoped
  Clippy passed. Explicit observation timing and the start boundary still
  need separate verification.

- 2026-12-13, 07.3 partial. Four red graph regressions reached withdrawn
  edges via a new path, a stored session, edge details and context preview.
  An additional red inspector test returned an episode as an entity. Seven
  handler tests passed after filtering before traversal, checking stored
  edge IDs in batches and requiring typed IDs. The embedded manual-edge
  expansion control and scoped Clippy passed. Lifecycle dashboard and
  publication ordering still require verification.

- 2026-12-13, 07.3 partial. Four red durable review cases exposed reads,
  reopens, approvals and commits after withdrawal. All four passed with
  cancellation and ordinary commit controls (six handler tests, scoped
  library Clippy clean). Review checks all accepted items before writing.
  This preflight alone does not serialize a concurrent withdrawal with
  publication. Graph sessions and publication ordering remain open.

- 2026-12-13, 07.3 partial. A live diff retained a withdrawn change and
  right_count of one. Rebuilding both snapshots under current visibility
  cleared text and counts in live and reopened sessions. Three focused
  handler tests, apps_diff::build_diff_reports_added_and_removed_facts_across_timepoints
  and scoped Clippy passed. Review and graph sessions remain open.

- 2026-12-13, 07.3 partial. A lifecycle recall across distinct sessions
  returned the fact before withdrawal and no items after. A previously issued
  inspector resource leaked the original episode. Inspector sessions now store
  the target only and reload it through the same visibility check as fresh
  opens. Three focused handler tests passed, including transient error handling,
  with the library unwind warning. Scoped Clippy passed. Durable HTTP sessions
  and other app types still require separate evidence.

- 2026-12-13, 07.3 partial. Two failing explain tests returned direct and
  linked source text after withdrawal. The primary check now runs before
  collecting shared entity links, and linked episodes use the same bounded
  source check as retrieval. Four focused provenance cases passed along with
  two batch lookup regressions and scoped Clippy. The linker warned about
  unwind size. The existing unknown-source response still echoes the caller's
  own input without storage enrichment. Public replacement belongs to 11.

- 2026-12-13, 07.3 partial. Current and revision-bounded context returned
  the withdrawn Atlas budget in two failing tests. Both passed after checking
  source visibility before selection and including the namespace revision in
  the cache key. A third embedded test proved two unextracted fallback items
  (original and derivative) disappeared together after source withdrawal.
  Two embedded cache regressions and scoped Clippy passed. Raw fallback is
  conservatively withheld for a partially withdrawn episode. This does not
  yet prove citation, UI, hook or graph-derived disclosure safety.

- 2026-12-13, 07.3 partial. With a one-row limit the historical relation
  query returned claim:hidden instead of claim:open. Both endpoint records
  now have to pass withdrawal checks before LIMIT, current reads and active
  counts. Three focused Knowledge tests, two assemble_context_reconciliation
  boundary tests and library Clippy passed. The library linker warned about
  unwind size. This does not yet cover raw fact or episode fallback in the
  retrieval pipeline. Checklist unchanged.

- 2026-12-13, 07.3 partial. Four red tests exposed indirect raw disclosure,
  a storage error during keyed replay, ignored changes in upstream tags and
  acceptance of a chain too deep to read. The internal observation paths now
  check recorded source dependencies before disclosure and inside admission.
  Seven hops and 64 edges per level are provisional bounds (ADR-0089).
  Five selected agent_retract cases, four agent_remember cases, the addressed
  visibility failure test and scoped Clippy passed. The library linker warned
  about unwind size. Relation endpoints, other presentations and projection
  support still require verification. Checklist unchanged.

- 2026-12-13, 07.1 scenarios and part of 07.3. Three cases first returned
  Unavailable for a visible claim. Migration 073 and the Knowledge checks now
  preserve one authorized decision. A fourth failing case left the worker lease
  active. Revoking the indexed source-version job in the same transaction fixed it.
  Five selected agent_retract cases passed, including competing reasons, mixed IDs,
  stricter fact tags, subsequent source withdrawal and refusal of raw fallback.
  Two embedded cases passed, including
  withdrawn_budget_stays_hidden_across_rebuild_without_erasing_location_or_witness.
  A stale rebuild and split are persisted for audit but neither the current nor
  earlier snapshot restores the budget. The location and independent witness survive.
  The scheduled boundary and worker interleaving are covered by the earlier
  assemble_context_reconciliation and agent_remember cases below. HTTP 073
  checksum refusal and scoped Clippy passed. The library linker warned about
  unwind size. Keep 07.3 open for derived sources, other rendering paths and
  rebuilds that change subject or comparison semantics.

- 2026-12-13, 07.1–2 partial. The internal remember path now accepts a public
  correction target on a single untagged, open-ended AttributeV1 projection
  with verified integration lineage. Migration 072 links the replacement
  source to the closed projection. Ten focused agent_retract scenarios cover
  authorized replay, forged metadata, mismatched lineage, slot and time,
  ambiguous projections, rollback and retry, concurrent replacements,
  fact policy changes, replay masking and preservation on upgrade.
  A fact-only restriction first allowed the correction. Rechecking the
  fact on both paths fixed it. A losing writer initially surfaced a storage
  error. It now rechecks eligibility before recording an item refusal.
  The embedded correction_revision_preserves_sibling_and_preceding_snapshot
  fixture checks both claim lookup paths with an open parent fact. The library
  linker again warned about compact unwind size. HTTP 072 drift refusal and
  ordinary outbox replay passed, as did scoped Clippy. No live authority binding,
  public dispatch or end-to-end rendering of the replacement is established.
  Keep 07 open for selective withdrawal, re-projection, additional source shapes,
  current rendering and history checks through the agent interface.


- 2026-12-13, 07.2 partial. Five failing reconciliation cases reproduced false
  conflicts at adjacent interval boundaries, reversed direction, negative and competing
  correction markers, and cross-interval correction. Twelve focused library cases passed
  after the pair policy change. The linker warned about compact unwind size.
  The live projection test now checks the identities on both ends of a transition.
  A separate fixed-revision read returned Historical one second before the transition.
  After filtering scheduled successors before LIMIT, all three selected
  assemble_context_reconciliation cases passed including the exact effective instant.
  The final 14 filtered library tests include the policy-denied counterpart regression
  and tightened source-continuity controls. Scoped Clippy passed. Keep 07.2 open
  for addressed correction admission, authority and durable closure. Existing v1
  relations need reconciliation in the isolated rehearsal.

- 2026-12-13, 07.1 and 07.3 partial. Migration 071 stores first withdrawal metadata
  on the source mapping. Seven focused agent_retract scenarios passed across three runs.
  Addressed reads, literal search, alias resolution and new basis admission exclude the
  withdrawn source. Duplicate, foreign, restricted and concurrent targets preserve
  authorized replay semantics. Injecting a failure on the second job update leaves
  only the first revision committed. Retrying preserves its reason.
  agent_remember::source_worker_cannot_publish_after_withdrawal withdrew after the
  worker read the source and confirmed no mention publication. Two embedded upgrade
  fixtures failed readiness until they also rewound the 071 marker when removing the
  table. Both and the HTTP ready tenant mapping preservation test passed.
  Scoped Clippy passed. The internal use case has no public dispatch yet. Previously
  derived sources, selective claims, rebuilds and legacy renderers still require work.


- 2026-12-13, 06.1–2. Project fixtures exposed attribute transfer and retry reattribution.
  Trusted origin now scopes resolved names before LIMIT. A failed job insert rolls back the binding.
  Upgrade tests preserve old episodes and refuse checksum drift. A malformed citation fails closed.
  The alias-only source regression returned two of three sources before the fix. Seven selected
  agent_identity tests now pass including the three distinct matches. Clippy passed for the
  library, agent_identity and http_ready_schema_upgrade. The origin fixture uses a controlled
  authority. Transport wiring and live isolation remain unverified.

- 2026-12-13, 06.1–2 partial. With two different names declared for
  Observer 47 and one literal attribute match, the original fallback
  returned the attribute at limit one. Resolve ambiguity before searching
  attributes. The query now returns both public binding references and
  no assigned attributes. Keep citations once per selection rather than
  copying all of them onto each hit. Five focused cases passed under
  `--test agent_identity -- competing_bindings identity_restricted identity_lowercase alias_finds`.
  Four targeted regressions passed for visibility recheck, opaque IDs,
  post-restart status and pre-limit exclusion. The macOS linker warned
  about compact unwind size for the lib test binary. Clippy passed with
  warnings denied for the library and all three touched integration targets.
  This proves distinct competing names only. Shared names across projects
  and source withdrawal still need independent verification.

- 2026-12-13, 06.1–2 partial. The zero-fact Observer 47 lookup initially
  missed Mara's observation and duplicate normalized aliases were accepted.
  Migration 069 indexes original-source assertions. Knowledge owns name
  normalization. Memory owns the tag-filtered episode query in place of a
  global entity lookup (see [ADR-0089](../../adr/0089-agent-observation-storage.md#source-identity-assertions)).
  Three cases passed in `--test agent_identity -- alias_ identity_lookup_uses`
  including EXPLAIN for the array-element index. Four more passed in
  `--test agent_identity --test http_ready_schema_upgrade -- identity_lowercase identity_restricted identity_upgrade`.
  These cover case folding, wrong-person exclusion, denial of a restricted
  binding and full record equality after an isolated HTTP upgrade. Exact
  leading subject resolution is partial. Project context, ambiguity,
  withdrawn bindings (07) and live tenant isolation (12) remain open.

- 2026-12-13, 05.1 and 05.4 complete for local storage and processing.
  Both new worker tests initially failed because the worker never loaded the
  source. A separate failing case showed that event completion could bypass
  publication. Local jobs now publish exact NER ranges and completion together
  under a live lease. No facts, dates or alias authority are inferred. See
  [ADR-0089](../../adr/0089-agent-observation-storage.md#local-source-processing-v1).
  The child process is killed after source selection. After reopening the store,
  the test expires its orphaned lease, recovers a single output, reads the
  original name span and confirms a further pass does nothing. A policy change
  after the read prevents publication. A real pass with a held lease and a
  denied final attempt now produces all three states for second-session ID
  and lexical reads. The earlier quota-denial and per-submission charge
  evidence below still applies. No charge is made by the source worker.
  Two focused green runs with CI features (overlapping cases):
  - `--test agent_remember -- source_worker_ observation_processing_after_reopen observation_processing_lookup committed_item_has_one_durable_enrichment_job reserved_request_survives_surreal_kv_restart http_item_replay_emits_one_event recover_after_process_kill_at_item_zero` (8).
  - `--test agent_remember --test agent_memory_store_integration -- source_worker_ expired_projection_owner_cannot_complete observation_processing_after_reopen concurrent_retries_resolve concurrent_item_attempts concurrent_rejection_and_storage changing_one_byte_in_a_later_item unkeyed_requests_always` (10).
  - Clippy for the library and both targets passed with warnings denied.
    HTTP jobs remain held. Verify withdrawal races in 07, sync/task convergence
    in 11, tenant authority in 12 and binding-specific activation in 15.

- 2026-12-13, 05.4 partial. A restricted addressed lookup exposed a
  processing error where an absent ID returned unavailable. Reproduced
  with an invalid status in an isolated store. Resolve status only after
  visibility succeeds. The port receives only an episode ID and returns
  only processing state. Authorized readers still see a storage failure
  for a corrupt status. Two cases passed with `--test agent_remember --
  observation_processing_restricted observation_processing_after_reopen`.
  Clippy with warnings denied passed for the library and the two changed
  targets (`agent_remember`, `agent_memory_store_integration`).

- 2026-12-13, 05.1 and 05.4 partial. The store granted a third lease
  after two crashes with a two-attempt budget. A second red assertion
  caught a refused claim replacing the last real lease timestamp.
  One conditional [SurrealDB 4.x UPDATE MERGE](https://surrealdb.com/docs/reference/query-language/statements/update#merge-clause)
  now counts an expired lease once and preserves the last actual lease
  at exhaustion. Five cases passed under `--test agent_memory_store_integration
  -- expired_projection_ projection_failure_is_retried_until_its_configured_limit`.
  These use controlled lease timestamps. End-to-end source worker crash and
  delayed authorization remain open. Targeted Clippy for the preceding
  processing read change (`b4dab6b0`) passed.

- 2026-12-13, 05.4 partial. After reopening SurrealKV, the first addressed
  read lacked the pending status. Both paths now load the current version's
  jobs in one query per selected set. Missing jobs do not certify completion.
  `--test agent_remember -- observation_processing_lookup` confirmed use of
  the source/version index with EXPLAIN. Five `--lib -- addressed_observation_tests`
  passed. The first integration binary was killed with SIGKILL. A separate
  run of `--test agent_remember --test agent_storage -- observation_processing_after_reopen addressed_domain_read_uses_stored_source_and_trusted_visibility source_search_filters_restricted_and_unmapped_rows_before_limit`
  passed all three with CI features. The fixture stages completed and failed
  jobs and reopens the store. Real worker restart remains open.

- 2026-12-13, 05.3 capture scenarios complete. The default service preserves both
  conflicting port reports without creating a claim or deriving job authority
  from the declared origin. The direct IngestionService fixture constructs no
  NER, embedding or decision provider. Two original values remain searchable,
  an unsupported interpretation cannot replace the original, and invented
  and restricted references give indistinguishable refusals. The negative
  control expecting “deployed” instead of “planned” failed on the source text.
  With CI features, `--lib -- provider_free_batch_preserves batch_admission_charges_once_per_submission_including_replay`
  and `--test agent_remember -- batch_attribution_preserves_both` passed (2+1).
  See also `d09f912`, `c1fe8e6f`, `d6059314`, `5a14ec72`. These tests cover
  admission and source preservation. Semantic conflict and support assessment
  at read time remains with 08. Enrichment recovery and transport remain open.

- 2026-12-13, 05.3 partial. `batch_attribution_` tests failed when interpretation
  was lost and invalid annotations were accepted. Migration 068 adds optional
  fields without rewriting source text. The interpretation stays outside the
  lexical source index and job origin remains unknown. The validity hint does
  not supply observation time. See ADR-0089 for the storage decision.
  With CI features, `--test agent_remember -- batch_attribution_ batch_observation_time`
  passed three cases. `--test agent_storage --test http_ready_schema_upgrade -- upgrading_existing_store_preserves_legacy_source_and_revision ready_tenant_preserves_legacy_episode_when_installing_annotations`
  passed two full-record comparisons on isolated stores. Clippy passed for
  the library and all three touched integration targets with warnings denied.
  This does not establish semantic support, production conversion or enrichment.

- 2026-12-13, 05.3 partial. `batch_observation_time_rejects_only_the_invalid_position_and_preserves_the_instant`
  initially accepted 2025-02-29. Item validation now uses the shared RFC 3339 parser.
  An invalid timestamp rejects only that position. Addressed reads recover
  2024-02-29T10:00:00+03:00 as 07:00 UTC and leave an omitted time unknown.
  Three tests passed with
  `cargo gc test -p memory_mcp --locked --features fs-watch,mcp-apps,streamable-http,test-fixtures --test agent_remember -- batch_observation_time batch_source_refusals_are_indistinguishable recover_after_process_kill_at_item_zero`.

- 2026-12-13, 05.2–3 partial. `batch_source_replay_hides_the_receipt_while_reference_access_is_lost`
  initially exposed the prior stored ID to an owner without current reference access.
  Ruling: withhold the receipt while access is absent — a historical success cannot
  override current visibility — restoring access must recover the same durable ID.
  Five cases passed under the preceding agent_remember command with selectors
  `batch_source_ existing_stored_position_wins_over_a_later_rejection replay_cannot_return_a_receipt_after_revocation`.

- 2026-12-13, 05.2–3 partial. Both `batch_source_` cases initially failed with
  missing links and accepted inaccessible references. The typed batch now includes
  optional source IDs in the request digest. A single ID-only query checks all
  distinct references when read authority exists. Each transaction repeats the
  same selection before publishing links. A failed check inside the transaction
  aborts the item without guessing whether a storage error is a terminal refusal.
  Six cases passed with
  `cargo gc test -p memory_mcp --locked --features fs-watch,mcp-apps,streamable-http,test-fixtures --test agent_remember -- batch_source_ item_commits_an_accessible_source_dependency missing_and_restricted_source_references http_outbox_failure_rolls_back_source_dependencies recover_after_process_kill_at_item_zero`.
  Claim references, withdrawal, interpretation and production authority remain open.

- 2026-12-13, 05.2 partial. With only an admission check,
  `replay_cannot_return_a_receipt_after_revocation` returned a stored receipt
  after the authority revoked access. The Memory use case now checks the
  trusted adapter before admission and before returning outcomes or conflicts.
  Ingestion rechecks between items. Four cases passed with
  `cargo gc test -p memory_mcp --locked --features fs-watch,mcp-apps,streamable-http,test-fixtures --lib --test agent_remember -- replay_cannot_return_a_receipt_after_revocation recover_after_process_kill_at_item_zero batch_admission_charges_once_per_submission_including_replay revocation_stops_unfinished_positions`.
  These use controlled authorities. No atomicity across the control and tenant
  stores is claimed. Real transport principals and rebinding belong to 12.

- 2026-12-13, 05.1–2 partial. The process-kill scenario first failed to compile
  against the missing Memory batch API. With the new internal operation,
  `cargo gc test -p memory_mcp --locked --features fs-watch,mcp-apps,streamable-http,test-fixtures --test agent_remember -- recover_after_process_kill_at_item_zero`
  passed. The parent now submits the entire batch and replays it through Memory,
  preserving the first public ID and exactly two revisions. With the same features
  `--lib -- batch_admission_charges_once_per_submission_including_replay` passed
  for two distinct equal observations around one rejection, replay and quota denial.
  Library and agent_remember Clippy passed with warnings denied. See ADR-0089.
  No grant enforcement, public MCP route or execution of awaiting_policy jobs is
  implied. Keep both checkboxes open.

- 2026-12-13, 05.1 partial. A fixed clock and one-token burst prove one charge
  for a single admitted observation and no write for an exhausted caller.
  `cargo gc test -p memory_mcp --locked --features fs-watch,mcp-apps,streamable-http,test-fixtures --lib -- admitted_observation_returns_the_identity exhausted_caller_is_refused_before_any_observation_write`
  passed both cases. This does not establish batch admission semantics.

- 2026-12-13, 05.1 partial. A child process signalled a successful commit of
  position zero on isolated SurrealKV and was killed and reaped without shutdown.
  A new session recovered the first receipt by key, found position one unfinished
  and completed it with exactly two revisions. This exercises the store directly.
  `cargo gc test -p memory_mcp --locked --features fs-watch,mcp-apps,streamable-http,test-fixtures --test agent_remember -- recover_after_process_kill_at_item_zero changing_one_byte_in_a_later_item reserved_request_survives_surreal_kv_restart`
  passed three cases. Batch-level quota, automatic resumption and worker failure
  still need verification through the use case.

- 2026-12-13, 04.4 complete for the storage boundary. In addition to
  `05150485`, `e66fe12b` and `87210107`, two single-case runs passed.
  `cargo gc test -p memory_mcp --locked --test agent_storage -- source_identity_and_revision_are_committed_with_original_source`
  confirmed default local storage commits without the HTTP outbox table.
  `cargo gc test -p memory_mcp --locked --features fs-watch,mcp-apps,streamable-http,test-fixtures --test agent_key_grant_upgrade -- upgrade_preserves_legacy_key`
  compared complete active, revoked and expired key records before and after
  upgrade and rerun. Only the active key gained read/write. See 05 for batch
  recovery, 06–07 for atomic alias and correction writes, 11 for subscriptions,
  12 for runtime grants and 15 for operational migration.

- 2026-12-13, 04.4 partial. Both catalog drift cases passed with
  `cargo gc test -p memory_mcp --locked --features fs-watch,mcp-apps,streamable-http,test-fixtures --test agent_storage --test http_ready_schema_upgrade -- assertion_catalog_drift`.
  Each changed the existing 067 checksum and verified that admission failed for
  that migration. With the same features, `--lib -- lost_http_acknowledgement`
  passed. The injected post-commit error fired exactly once and the caller
  recovered the stored outcome by request and index with a single event.
  The Knowledge revision script checks the idempotency key before mutation
  inside each transaction attempt. The process-kill case belongs to 05.1.
  Default profile verification remains open.

- 2026-12-13, 04.4 partial. The original episode path, single observation and
  receipted item now share one HTTP outbox commit. Five selected tests passed
  across the episode store, agent_storage and agent_remember (atomic creation,
  both event rejection paths and replay), along with library Clippy using CI
  features. Catalog drift and ambiguous retry checks remain open.

- 2026-12-13, 04.4 partial. An expired applying lease plus a missing marker allowed
  a later key with no grants to receive read/write on replay. The real registry runner
  now refuses that state before executing 060. A committed marker permits successful
  lease recovery without expanding authority. Five cases passed under
  `cargo gc test -p memory_mcp --locked --features fs-watch,mcp-apps,streamable-http,test-fixtures --test agent_key_grant_upgrade interrupted_grant_upgrade -- upgrade_preserves_legacy_key completed_upgrade_without_its_backfill_marker replay_does_not_grant_permissions`.
  These fixtures model persisted interruption states. See ADR-0087 for recovery
  after partial DDL. No live registry was used.

- 2026-12-13, 04.2 storage criterion complete. Source v1 and assertion v1 mappings
  preserve previous IDs and projection links within the bound namespace. See the
  historical replay, uniqueness, rollback, namespace and restart results below.
  `assertion_lineage_refuses_inconsistent_historical_derivation` failed when an old
  claim named a different source fact in its derivation. Admission, replay and
  conversion now reject that inconsistency. The split fixture retained the original
  link and produced two distinct identities for new facts in the same episode.
  Eight cases passed with `cargo gc test -p memory_mcp --locked --features fs-watch,mcp-apps,streamable-http,test-fixtures --lib assertion_lineage_ -- assertion_identity_v1_encoding_remains_compatible assertion_identity_survives_reprojection_with_another_extractor assertion_identity_does_not_merge_different_subjects_from_one_fact offline_identity_mapping_replays_without_rewriting_history rebuilt_claims_keep_one_public_identity_and_both_projection_links legacy_claim_replay_creates_identity_without_another_revision`.
  [ADR-0089](../../adr/0089-agent-observation-storage.md) describes the continuity
  boundary. A distinct identity does not authorize publication. Ambiguous rematch
  suppression remains mandatory in 07 and offline reconciliation in 15.

- 2026-12-13, 04.2. The historical replay case failed when it required versioned
  source mapping. New admissions and unmapped episodes now share one v1 generator.
  The eight cases selected by `cargo gc test -p memory_mcp --locked --features fs-watch,mcp-apps,streamable-http,test-fixtures --lib source_integrity_ -- offline_identity_mapping_ admitted_observation_returns_the_identity_of_the_committed_source`
  passed. Already issued IDs survive conversion. Keep 04.2 open for review of
  changed and split evidence across extractor versions.
- 2026-12-13, 04.3 complete for the scope explicitly assigned to 04. Reviewed
  `agent_storage::rejected_outbox_event_rolls_back_observation_identity_and_revision`
  and its recorded run below. The failed event leaves no source, mapping, revision,
  clock advance or event. The separate receipt failure is covered by
  `agent_remember::receipt_failure_rolls_back_source_identity_and_revision`.
  [ADR-0087](../../adr/0087-minimal-agent-memory-interface.md#credential-upgrade)
  and control migration 060 define the legacy-key boundary and atomic marker.
  The recorded six registry scenarios include replay, missing marker and expired keys.
  Item 4 still requires interrupted upgrade evidence. Keep the assigned work on
  retry, aliases, withdrawal and issuance in 05, 06, 07 and 12 respectively.

- 2026-12-13, 04.2. Three source_integrity_ cases failed before the fix. Search and
  offline conversion accepted a public ID containing an episode key, and addressed
  lookup returned a row whose episode_id disagreed with the mapped record. All seven
  cases passed with `cargo gc test -p memory_mcp --locked --features fs-watch,mcp-apps,streamable-http,test-fixtures --lib source_integrity_ -- offline_identity_mapping_`,
  including preservation of an existing opaque ID. See SurrealDB
  [record::id](https://surrealdb.com/docs/reference/query-language/functions/database-functions/record)
  and [string::matches](https://surrealdb.com/docs/reference/query-language/functions/database-functions/string).

- 2026-12-13, stage 04, item 2 of 4, partial. The offline storage API now maps existing
  episodes and persisted claims in a bound copy. Three isolated offline_identity_mapping
  scenarios verified stable replay with unchanged episode and revision history, rejection of
  a mismatched episode key, and recovery by rescanning after an injected failure on row 129.
  Three related assertion regressions passed for projection continuity, concurrent writes
  and rollback on link failure. The mapping pass has no operator entry point yet. Stage 15
  owns that integration and full reconciliation, including orphan detection. Changed or
  split assertion lineage is still open. No live database was accessed.

- 2026-12-13, stage 04, checklist item 2 of 4, partial: claim projection now writes a
  versioned assertion identity and projection link in the same revision transaction. A
  matching projection from another extractor retains the public identity; independent sources
  do not merge. A colliding internal claim ID with different assertion data is refused. Isolated
  SurrealDB tests cover identity/link insertion rollback, namespace isolation, legacy replay,
  invalidated-projection replay and a pinned v1 encoding. An HTTP ready-tenant fixture upgrades
  the catalog and retains an existing fact. The package library Clippy check passed with the CI
  feature set; the package also passed `cargo gc check --no-default-features --locked`. The final
  workspace gate remains open. Exact continuity is currently limited to
  unchanged source-fact identity and matching assertion attributes. Changed/split fact lineage,
  old-claim backfill, process-crash recovery, authorization, withdrawal fencing and public
  read/mutation wiring remain open. No production migration was performed. The checkbox remains
  unchecked until the entire criterion is met.
  Review also found that the stored `claim_id` could disagree with the actual record ID. A
  regression failed with that check removed and passed after the check was restored; both the
  existing-record read and the transaction now reject the mismatch.
  A subsequent isolated in-memory test raced two independently bound clients after both observed
  absent claim records; both projections committed and resolved to one identity. This does not
  force overlapping identity lookups or prove remote-server and process-crash behavior.
  A separate isolated SurrealKV test closed and reopened the database before rebuilding a claim;
  the original opaque ID and its link survived, and the new projection linked to that same ID.
  This proves graceful reopen only,
  not abrupt process death, power loss, or migration of existing unmapped claims. The existing
  fact backfill schedules projection jobs but does not establish that all previously projected
  claims acquire identities; a separate reconciled mapping upgrade remains required.
  The existing batched temporal-relation scenario exposed a regression for claim IDs containing
  hyphens: the one-argument `type::record` treated the full ID as SurrealQL syntax. The fix uses
  the documented two-argument record constructor with separate table and key; the scenario is
  the regression test. See https://surrealdb.com/docs/reference/query-language/functions/database-functions/type.

- 2026-12-13, stage 04, checklist item 2 of 4: review found that the existing `claim_id`
  includes the extractor fingerprint, source fact and canonical payload, so it cannot itself
  serve as a stable public assertion identity across rebuilt projections. The optional source
  span is provenance only and can cover an entire input, so it is not sufficient as a unique
  assertion key. Stable claim mapping, explicit continuity and ambiguous-rebuild handling
  remain unimplemented; do not expose claim IDs or claim-targeted withdrawal on this basis.
  The existing source identity mapping does not close this item.

- 2026-12-13, stage 04, checklist item 1 of 4: `agent_storage` covers concurrent distinct
  observations, equal text without a key, unknown legacy revision, public identity collision,
  changed payload under a retry key and an injected failure during job insertion. The last
  verifies that source, identity, revision, receipt and job all roll back. The two latter
  scenarios were moved from `agent_remember` to the plan's specified target without duplication.
  ADR-0089 records the legacy schema and missing invariants; its initial decision preceded the
  source identity migration. Both isolated-store targets passed: 32 and 31 tests respectively.
  This does not establish process-crash recovery or complete assertion identity lineage.

- 2026-12-13, stage 05, checklist item 2 of 4: migration 066 adds source dependencies with
  forward and reverse indexes. In an isolated store, an authorized source reference is committed
  with its item; duplicate references collapse, while missing, inaccessible, self and foreign
  namespace references leave no new source or receipt. HTTP outbox failure rolls the dependency
  back; a ready-tenant fixture upgrades the schema without losing its pre-existing source.
  This is only the source-reference slice: claim identities and references, durable grants,
  withdrawal and race-safe authorization, batch orchestration and transport are still open.
  A reference check inside a snapshot is not a fence against concurrent policy changes.

- 2026-12-13, stage 05: migration 065 widens the existing lifecycle queue for source-specific
  versioned enrichment. The internal item commit writes the source, identity, revision, receipt
  and job in one transaction, including the HTTP outbox when enabled. Tests cover retry,
  concurrent attempts, rollback on job or outbox failure, duplicate source/version rejection,
  preservation of multiple old jobs and graceful SurrealKV reopen. A ready HTTP tenant fixture
  upgrades the old schema and retains its jobs. New jobs remain `awaiting_policy` and are not
  runnable: idempotent extraction, unknown-time semantics, withdrawal and authorization recheck,
  worker activation and crash-kill recovery remain open. A success receipt written by the earlier
  unreleased implementation can predate job creation; its recovery/backfill is not implemented.
  No production migration was run.

- 2026-12-13, stage 05: the existing lifecycle projection worker now claims a job by a
  conditional update and uses a unique, expiring lease token for completion and failure. Tests
  cover concurrent claim, stale-owner fencing, retry exhaustion, legacy leased-job upgrade and
  the worker's configured attempt limit. A SurrealKV graceful restart preserves an unexpired
  lease and allows reclamation after expiry; an HTTP ready-tenant fixture upgrades and recovers
  an existing leased job. The worker periodically renews its lease while extraction runs and
  stops waiting for that extraction if renewal reports a lost lease; the store test verifies
  that only the current owner can renew. Migration 064 adds the optional owner field without
  rewriting legacy rows. Fencing currently protects the job state, not writes performed by an
  extractor after lease expiry; multi-host clock skew and the worker heartbeat under a deliberately
  stalled extraction are not yet verified. Atomic source/job enqueue, idempotent extraction,
  authorization and HTTP worker wiring remain open. No production migration was run.

- 2026-12-13, stage 05: existing lifecycle worker recovery compared a string lease
  expiry to a datetime, treating even unexpired leases as eligible. The real-store regression
  failed before the fix; expired, unexpired and offset-equivalent instants now pass after explicit
  datetime conversion, along with all nine lifecycle store integration tests. This fixes selection
  only. Atomic lease ownership, stale-worker fencing, source/job atomic enqueue, unknown-time
  extraction and HTTP worker wiring are not established; the queue is not yet reused by `remember`.
  The existing string representation is retained to avoid altering stored production data; see
  the SurrealDB [datetime reference](https://surrealdb.com/docs/reference/query-language/language-primitives/data-types/datetimes).

- 2026-12-13, stage 05: migration 063 extends the unique item receipt with terminal
  rejections, retaining existing successful receipts. On isolated SurrealDB 4.1 the 23-case
  request suite passed, including original-reason replay, no source for rejection, a concurrent
  save/reject race, refusal of an unreserved request, schema readiness, migration replay and
  graceful SurrealKV reopen. Separate legacy-source upgrade and HTTP ready-tenant tests passed.
  This is internal storage, not batch validation or a public `remember`; authorization,
  reference checks, quota, worker recovery and process-kill tests remain open. No production
  migration was run.

- 2026-12-13, stage 05: request reservations now allocate a fresh identity when the
  retry key is absent. Keyed and internally generated keys occupy separate prefixes; real-store
  tests cover independent identical requests and a supplied key equal to a generated key. This
  remains internal and does not implement quota or replay authorization. Existing lifecycle
  projection jobs are not yet reused: their current load-then-update leasing has not established
  exclusive claims or atomic enqueue with the source. Those guarantees remain open.

- 2026-12-13, stage 05: extended the internal item transaction to include the HTTP
  outbox event. The real-store suite passed 14 scenarios, including one event after replay
  and rollback of source, identity, revision and receipt when event insertion fails. This
  remains an internal building block; authorization, enrichment, rejected outcomes and batch
  orchestration are not yet connected. No production data was migrated.

- 2026-12-13, stage 05: added an internal local item transaction which persists the source,
  public mapping, revision and receipt together. After a test first failed to compile for the
  missing operation, the `agent_remember` target passed 11 cases including replay without a second
  revision, injected receipt rejection with rollback, a barrier-controlled concurrent attempt and
  graceful disk reopen. A separate test confirmed that an unreserved request cannot commit an item.
  The pre-upgrade fixture passed with migration 062, and package-wide and focused clippy checks
  passed with the CI feature set. This is not a public `remember`: HTTP outbox, reference validation,
  recoverable enrichment, rejection receipts, operation authorization and batch orchestration are
  still open; a graceful reopen is not a process-kill test.

- 2026-12-13, stage 05: introduced an internal durable request-reservation slice; seven real-store
  tests passed for replay, changed payload, ordered items, owner and namespace isolation, and
  graceful SurrealKV reopen. A barrier makes two independent clients observe an absent key before
  both reserve it; they return one request identity. Process-crash recovery remains open.
  This reservation is not wired to `remember`, authorizes nothing, stores no item
  receipt and does not by itself provide safe retry of a write.
  The pre-upgrade fixture without this table passed migration and repeat migration, and the HTTP
  tenant-runtime admission scenario still passed. Removing the request-key unique index made
  schema readiness fail as required. Package-wide clippy and the added test target's clippy passed
  with the CI feature set; the final workspace-wide gate remains open.

- 2026-12-13, stage 05: the isolated SurrealKV scenario with HTTP outbox now also searches an
  undated source after closing and reopening the disk store. The targeted test passed; it covers
  graceful reopening, not a process crash, extraction-worker failure or keyed request recovery.

- 2026-12-13, stage 05: source search was connected to the Memory API through a narrow port.
  An integration test first failed to compile because the use case did not exist; after wiring,
  the full `agent_storage` target passed 30 cases through the real store. The use case rechecks
  tag visibility on candidates before returning them. Five controlled API tests passed, including
  rejection of blank queries before storage and a restricted candidate returned by a faulty adapter.
  The focused integration test passed again after review; package clippy passed with all targets
  and the CI feature set. Workspace clippy remains a release gate.
  This is not the final authorized `recall`:
  current grants, durable withdrawal, temporal selection, continuation and transport are still open.

- 2026-12-13, stage 05: a real-store test first failed to compile because source search was absent.
  Migration 060 adds an episode full-text index using the existing analyzer; the internal search
  queries source text independently of observation time or extraction and applies trusted tag and
  public-identity filtering before the result limit. The `agent_storage` target passed 29 cases,
  including Cyrillic search, restricted and unmapped candidates, and an isolated pre-upgrade
  fixture whose populated index is rebuilt and whose migration can be repeated. A separate targeted
  test passed for an explicitly allowed tag. The final authorized
  recall use case, withdrawal and replay are not wired; historical sources remain unavailable to
  this path until conversion maps them. The populated production index build must be rehearsed as
  part of stage 15; no production migration was performed. Package-wide clippy passed with all
  targets and the CI feature set; the final workspace-wide release gate remains outstanding.

- 2026-12-13, stages 03–04: the single-observation API delegates to the existing ingestion
  service and atomic episode writer. With the writer intentionally unavailable, the controlled
  admission test failed at the expected refusal; after implementation, all three ingestion unit
  cases passed, including refusal by an exhausted caller. The full `agent_storage` target passed
  27 cases using `fs-watch,mcp-apps,streamable-http,test-fixtures`: original bytes and unknown
  observation time survive an addressed read, equal no-key observations have distinct IDs,
  credential-like content is refused without a source record, and the HTTP tenant runtime commits
  a source and outbox event. UUID is an existing dependency now enabled for the stdio profile too.
  `cargo gc check -p memory_mcp --no-default-features --locked` passed.
  Package-wide clippy passed with all targets and the CI feature set; the final workspace-wide
  release gate is still outstanding.
  Neither the MCP transport nor keyed batch retry or operation authorization is wired by this slice.

- 2026-12-13, stage 04: `agent_storage::rejected_outbox_event_rolls_back_observation_identity_and_revision`
  exercises a real isolated embedded SurrealDB with the HTTP feature set. A temporary field assertion
  rejects event insertion and the test checks no acknowledgment, episode, public identity, revision,
  event, or advancement of the revision clock. The existing transaction passed. As a sensitivity control, changing the assertion to
  accept the event made the test fail at the expected acknowledgment check; the rejection was then
  restored. This proves neither durable-job atomicity nor crash recovery, which belong to stage 05.
- 2026-12-13, stage 04: `agent_storage::http_observation_and_its_identity_survive_surreal_kv_restart_and_replay`
  passes on the pinned embedded SurrealKV after graceful shutdown and reopen of an isolated directory.
  The source, unknown observation time, mapping, revision and outbox event survive; replaying the
  identical internal mutation adds no revision or event. The full `agent_storage` target passes 23
  tests with `fs-watch,mcp-apps,streamable-http,test-fixtures`. This is not a process-kill test or
  proof of external request-key replay: stage 05 must persist the server-assigned input and receipt.
  SurrealDB documents [embedded on-disk storage](https://surrealdb.com/docs/reference/rust/embedding)
  and [transaction isolation](https://surrealdb.com/docs/learn/querying/concepts-and-guides/transactions).
- 2026-12-13, stage 12: `agent_key_issuance_race` passed two real embedded SurrealDB scenarios:
  a stale same-account authority update conflicts with issuance and a different account remains
  independent. `http_local_admin::two_administrators_racing_the_last_key_slot_issue_exactly_one_key`
  passed, as did six `agent_key_grant_upgrade` cases. The `memory_mcp` all-targets Clippy check
  passed with `fs-watch,mcp-apps,streamable-http,test-fixtures`; this is not the final workspace gate.
