# From retrieval checks to product decisions

## One extra word · registered 27 December 2026

Use the [482 openings](dolphinbench-2026-12-25/request-probe.md)
before the first checked **request**. The actor's initial words
and the entire public request are existing, known controls. On
the same frozen 3.4.0 copies reopen the actual page and compare
its stable content. Keep scope, window, clocks and detail. Reuse
the verified optional controls. Try one additional optional clue
on one page. No later actions, source text, task keys or outcomes
inform the choice.

Append the longest alphabetic word of at least three letters from
the public request absent from the opening, ignoring case. Ties
go to first mention. Use whitespace tokens stripped of surrounding
punctuation. Skip mixed identifiers and internal punctuation.
Keep the opening unchanged if nothing fits the 4,096-byte limit.
This deterministic proxy for specificity needs no corpus or language
dictionary. It can select an irrelevant word. Freeze choices before
retrieval. Stop on a changed opening, clock, window, source or binary.

Compare against both controls by fact position after taking the union
with **all** original early primary links. Report gained and lost
positions, complete sets, unlisted items and primary text bytes.
Keep unchanged cases. Split by grade and check unused calls. Reject
automatic expansion on any lost complete sets, higher total primary
bytes by over 10% against the opening or fewer than three additional
complete sets in failures with a spare call across two histories
against either control. Even a positive screen needs independent
safety checks. No alternative word selection on this archive.

Frozen private choices (sorted history, padded task, complete search
string in a compact UTF-8 JSON array) have SHA-256
`75a95e76d20163f47c91ec671fdb4cf8c06ec399117f3c4bdf21643360b80391`.

### Result · reject automatic expansion

All 482 inputs changed. All recorded openings matched and all
additional pages passed the original scope and excerpt checks.
No throttling. Of 178 failures, the extra word closed one gap set
that the optional opening missed but gave up six. No automatic
expansion. This rules out this particular word selector.

| Grade | Optional wording | Links on page | Extra links | Newly complete tasks | Unlisted / primary items | Primary UTF-8 bytes |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| Fail | Opening | 193 | 56 | 28 | 1,145 / 1,251 | 918,169 |
| Fail | Opening + word | 176 | 47 | 23 | 1,143 / 1,242 | 935,506 |
| Fail | Full request | 138 | 43 | 24 | 839 / 919 | 770,971 |
| Pass | Opening | 451 | 41 | 26 | 1,859 / 2,111 | 1,774,696 |
| Pass | Opening + word | 442 | 40 | 25 | 1,858 / 2,104 | 1,769,142 |
| Pass | Full request | 300 | 21 | 12 | 1,480 / 1,649 | 1,534,252 |

Switching from each control to the extra word gives the following
paired changes, expressed as gains / losses.

| Grade | Control | Extra positions | Complete sets |
| --- | --- | ---: | ---: |
| Fail | Opening | 3 / 12 | 1 / 6 |
| Fail | Full request | 19 / 15 | 8 / 9 |
| Pass | Opening | 1 / 2 | 1 / 2 |
| Pass | Full request | 24 / 5 | 17 / 4 |

All failures and 302 of 304 passes had room for one more call.
Restricting to those leaves the paired changes intact. Join
[extra-word results](decisions/clue.csv) to the [two controls](dolphinbench-2026-12-25/requests.csv)
by persona and padded task. Gain and loss use set differences of
new positions. Compare added and each control's new_to_prior with
missing, requiring a positive denominator. The cutoff here precedes
the first checked tool request and may precede the first effect.
No action grades changed.
