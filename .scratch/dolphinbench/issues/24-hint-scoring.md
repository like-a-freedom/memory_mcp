# Which scoring component pushes matching updates below the selection limit?
Type: task
Label: wayfinder:task
Status: resolved
Assignee: like-a-freedom
Blocked by: 23

## Question

[Competing terms](23-repeated-logs.md) displaced useful sources without
changing the matching pool. The [archive exposure check](../../../docs/evals/ROUTINE_LOGS.md#what-appeared-on-the-archived-pages)
found little visible near-duplication, so defer generic duplicate removal.

Can we localize the displacement to adjacent word bonuses, the frequency
of words in the eligible set, or the coverage and length of individual
notes? First reproduce the current hint order on synthetic, fully
authorized small stores before the 64-source cut. Use the existing
analyzer and compact scoring inputs. Check exact source membership,
ties and order against the real server. If those differ, explain the
mismatch before attributing a loss to a score component.

Register one-factor controls before running them. For example, vary
adjacency while keeping word counts, passage length and document
frequencies fixed, then vary document frequency in other notes while
holding the target constant. Separate literal and alternative wording,
required and optional subjects, current updates, exceptions, unresolved
conflicts and scattered links. Include genuine corrections that differ
by just one number, a rare but irrelevant name, and a negative control
where a phrase is essential. Count effects on the first eight and 64
positions, paired losses, old-only exposure and costs. Do not recover
evidence by relaxing eligibility, dates, access or withdrawals.

Use the existing synthetic rows for explanation only. Any candidate
change needs fresh independently written histories, a separate safety
check on decisions and a cost check before implementation. Reject new
unsupported answers, lost verified links or a need to load all raw texts.
No paid calls or historical regrading.

## Answer

The [reconstruction](../../../docs/evals/HINT_SCORING.md#replay-result)
matched every observed order. Ties did not cost a required note.
Replacing role words in competing records brought eight complete
sets into the first 64 per mode. Seven came from the counts and pairs
at the original weights, one from changing weights alone. Some old
assignments appeared without a correction. The two new controlled
panels showed that adding a matching role to other records can also
displace evidence. Keep scoring unchanged and [measure the reach of
the original searches](25-archive-ranking.md).
