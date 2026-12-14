# Retire name offsets from agent recall

Accepted for v3.1.0. The owner approved a minor release despite the response change because no strict client depends on the field.

The first literal occurrence of a detected name can be inside another
name. In “XDR Expert uses XDR”, searching for “XDR” points into the
product name even when the intended occurrence is the second one.
The offsets convey neither identity nor the evidence supporting a claim.

Remove mention ranges from every agent recall result, including detailed
and addressed reads. No production ranking, identity, evidence or UI path
consumes them. A detail switch would retain the cost of extracting,
storing and loading ranges without a demonstrated consumer. Keep source
text, attribution, quotations and conflict evidence subject to the same
visibility and withdrawal rules.

Stop scheduling the observation job whose only output is these ranges.
Lifecycle event projection and other extraction workflows have independent
consumers. Preserve them. The client transition must explicitly describe
the incompatible response change.

## Client transition

This supersedes only the observation processing provisions of
[ADR-0087](0087-minimal-agent-memory-interface.md) and
[ADR-0089](0089-agent-observation-storage.md) at cutover.
The proposed v3.0.1 patch was folded into this release.

Remove the entire observation `processing` field, including pending and
failed variants. Retire only `processing_pending`, `processing_failed`
and `unversioned_processing` from recall limitations. Consumers should
use the per-item remember receipt for durability and recall coverage and
limitations for evidence gaps. Stop polling for mention extraction.
Recompute coverage from remaining causes. In particular,
`unversioned_sources` still means partial coverage.

## Storage and rollback

Stop assigning observation jobs on new writes. Retain the atomic source,
identity, revision, receipt, dependencies and applicable HTTP outbox writes.
Keep existing job records and schema in each namespace. Exclude source jobs
before the lifecycle queue limit and again at lease acquisition, including
expired leases. Preserve withdrawal fences for rollback. Stop old workers
before cutover. Rollback to the old binary cannot reconstruct jobs for new
observations. The old reader must treat missing jobs as unknown. Restore
a verified pre-upgrade snapshot only with writes still paused or after
reconciling subsequent writes.

## Acceptance

- Compare query, ID, detailed, historical, repeated-ID and continued reads.
  Preserve ordering, provenance, quotes, conflicts, access and withdrawal
  under equivalent budgets. Extra space can fit more evidence. Never
  replay cached old response fields or invalidate snapshots silently.
- Exercise existing pending, awaiting-policy, expired, failed, withdrawn
  and completed rows alongside runnable lifecycle events in two namespaces.
  Verify no observation jobs run or block legitimate work and no new ones
  are created on initial write or retry. Verify unchanged event projection.
- Exercise HTTP and stdio, including their worker startup paths. Remove
  observation-only initialization while retaining shared extractors.
  Keep a working claim extraction scenario. Check upgraded data and rollback
  on a disposable copy. Update schemas, examples, embedded guides and
  release notes together. Keep the three agent tools unchanged.
