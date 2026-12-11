# NER stage diagnosis — 28 November 2026

Native Apple Silicon, no model server or remote inference. Sixteen exposed development cases, sixteen NER terminals and sixteen resolved terminals, no faults. All sixteen final name sets equal the old after capture. No accuracy gain is claimed.

V1 observed only provider-returned candidates, in a separate deterministic call. V2 records raw Anno detections and admitted candidates from the **same** invocation, followed by a separate end-to-end ingest/extract on the identical source. It does not instrument the same invocation across the entire pipeline, nor isolate dedupe from scalar filtering and resolve. Do not infer intermediate transitions that were not observed.

3M and Studio54 have **zero raw detections**. Das Paket and Project Cedar arrive as PER and survive resolve. No evidence points to resolve deleting these missing identities. Cedar exact naming remains a disputed historical label; preserve it unchanged until a prospective policy/source-role review.

The observer reuses the production admission path, with no production logging, new dependency or changed policy fingerprint. RED missing public eval observer, then GREEN numeric detection retained in raw but excluded from identities; a second public parity control confirms observer results equal ordinary extractor results. Focused NER regressions:109 passed,1 ignored. Required workspace clippy and fmt passed. The initial clippy found item ordering after a test module; moving the eval-only function before tests fixed it, without changing the measured logic.

Every event is flushed before advancing; new files are create-new. NER blocking work has a10-second wait cap, full ingest/extract20 seconds; external process group has180-second wall deadline including cargo startup. Cancellation cannot preempt already running synchronous work; the external process deadline is the hard bound. Preserve both captures. The capture is an ignored integration observation, not a passing memory-quality scenario.

Reproduce with a new path and an external bounded process runner:

```sh
ENTITY_STAGE_CAPTURE=/absolute/new.jsonl cargo test -p eval-harness --test entity_stage_observation --locked -- --ignored --exact observe_ner_candidates_and_resolved_identities
```
