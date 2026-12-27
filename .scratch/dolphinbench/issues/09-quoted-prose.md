# Can paired prose quotes require every term regardless of source punctuation?
Type: task
Label: wayfinder:task
Status: resolved
Assignee: like-a-freedom
Blocked by: 02

## Question

Use the [independent controls](../../../docs/evals/DOLPHINBENCH_QUOTE_CONTROLS.md)
to reproduce the loss on a pinned server. Test a narrow change for matched
prose delimiters in English and Russian. Require every term without adding
order or repetition requirements. Preserve literal identifiers, embedded
punctuation, unmatched delimiters, negation markers and optional plain hints.
Verify both query fields, direct reads, withdrawal and continuation. Reject
new wrong targets, relaxed constraints or wider reads. Keep changes generic,
review the recall skill and contract with any server change, and measure
task completion separately on independent histories.

## Answer

Yes for the tested word-bounded prose. On 27 December 2026 the revised
server recovered all five missing sources in each of eight affected
searches. The other 76 selections kept the same sources and order.
The [mixed controls](../../../docs/evals/DOLPHINBENCH_QUOTE_CONTROLS.md#mixed-conditions)
matched all 54 expected sets, up from 36, with no extra IDs. The two
different negation scopes still matched the same terms. Check the source
before interpreting the exclusion.

- `7f64d96a` corrected the full-text input and blocked partial fallback
  for quoted conditions. Updated the recall skill and contract.
- `37973292` kept the raw spelling around normalized identities, including
  mention markers and embedded quotes. A withdrawn match invalidated its
  pending cursor.
- `1d3b9114` recorded the pinned binaries, controls and scope.

The final build passed 174 agent contract tests, 23 identity tests and
90 storage tests, plus workspace Clippy with CI features and formatting.
Independent reviews found alias and delimiter defects. Public MCP tests
reproduced them before fixes and rechecks cleared the findings.

No paid calls, benchmark input changes or regrading. Estimate ordinary
exposure before [considering task confirmation](08-confirmation.md).
