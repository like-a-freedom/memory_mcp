# Retire name offsets from agent recall

Accepted for a future breaking change, outside v3.0.1.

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
