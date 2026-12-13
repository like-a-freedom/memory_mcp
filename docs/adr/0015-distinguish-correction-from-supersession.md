# ADR-0015: Distinguish correction from supersession

## Status

Accepted

## Context

"The value changed in June" and "the previous report contained a typo" describe different histories. Modeling both as supersession invents a real-world transition that did not occur. Retracting the whole source fact is also too broad when only one of several derived claims was corrected.

## Decision

`correction` is a first-class claim-relation outcome distinct from `supersession`.

- Supersession requires evidence that the world changed and closes the earlier claim's real-world validity interval.
- Correction requires explicit correction or withdrawal evidence plus source continuity or scoped authority for the same claim slot and validity context. It closes the earlier claim's transaction-valid projection.
- A value difference, recency, or higher confidence alone can never authorize correction.
- Whole-fact retraction remains reserved for withdrawal or invalidity of the complete source evidence.

## Consequences

- As-of audit can distinguish what was believed before correction from what was true before a real-world change.
- Targeted corrections do not erase unrelated claims derived from the same fact.
- The reconciliation corpus must contain correction, supersession, contradiction, and ambiguous near-miss examples.

## Implementation clarification, stage 07.2

The automatic lineage path in Knowledge evaluates a pair independently of
worker order. Canonical left and right IDs identify the pair. Only a single
affirmative change marker identifies a replacement. Different qualifiers
outside that marker, competing markers, or a missing lineage cannot authorize
a directed change. In particular, a negative correction marker is insufficient.
Use the same interval for a correction. For a transition the new start must be
later and the earlier interval must reach it. Adjacent half-open intervals
do not establish a contradiction. Keep overlapping, incompatible evidence
contested in the absence of a justified winner.

A known scheduled transition must not demote evidence before its effective
instant. Filter future transitions before limiting the relation page, using
the successor's [record ID](https://surrealdb.com/docs/reference/query-language/functions/database-functions/type)
in a [correlated selection](https://surrealdb.com/docs/reference/query-language/statements/select).
A missing or inaccessible successor alone cannot prove a future date.
The server records the new pair policy as `builtin/v2`. This does not rewrite
persisted v1 decisions. Reconcile historical results during isolated migration
rehearsal before relying on them. A public target reference still needs its own
authorization and atomic acceptance checks.

For raw recall, combine current withdrawal and correction at the requested
knowledge revision in one [set union](https://surrealdb.com/docs/reference/query-language/functions/database-functions/array).
An open parent fact can contain a closed assertion. Suppress unredacted
answers from that episode once corrected, including fallback and cache reads.
Keep evidence available for authorized inspection and leave sibling claims
open. This deliberately sacrifices raw sibling text until a safe projection
can separate the assertions.

For historical episode fallback, use the corrected assertion's original
valid start only when the episode creation revision jointly records the
new episode and the corrected claim. The transaction writes those IDs in
that order. Use the unique revision number to check this relationship
before limiting results. Preserve observation time in provenance. A
standalone date hint on ordinary text does not establish this relationship.

Represent the effective end of a scheduled predecessor through the committed
directional relation and the successor's inclusive start. Knowledge applies
that exclusive end only when both the relation and its authorized endpoints
are visible at the selected revision. The old fact remains historical at
the transition. Mutating its original end in place would change earlier
snapshots and could close other assertions from the same fact. An ordinary
overlapping contradiction has no directed end and both sides stay disputed.
The withdrawal port independently authorizes any subsequent withdrawal.
