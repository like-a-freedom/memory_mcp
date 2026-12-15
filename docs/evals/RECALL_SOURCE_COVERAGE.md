# Which missing sources can another search recover?

15 December 2026 · Exploratory replay of closed histories

Ten of the fourteen unsuccessful discovery attempts had no listed source
before the first checked action. The agent also missed three tasks after
reading sources for every required fact. The [paired trial](DOLPHINBENCH_DISCOVERY.md#evidence-and-actions)
distinguishes these failures. This replay measures the reach of a search.
It makes no new model calls and assigns no grades. Earlier outcomes and
source labels are already known, so neither probe estimates generalization.

## Requiring the first word

Can a client guess which terms must bind? Take the 28 pairs with a checked
action on both sides. Retain the successful searches that returned before
the first request for that action. Include all tasks, even if they had no
eligible follow-up. For ordinary empty or partial-only pages, try a single
alternative opening on `b11bd831` in a private copy of the same store.

- Keep the first whitespace-delimited token and any tokens containing
  ASCII digits in `query`. Pass the remaining tokens as `hints`. Skip
  empty partitions. Exclude double quotes and a fixed set of English
  and Russian negators. This limited filter cannot infer intent.
- Preserve the original window, detail and two reference clocks. Omit
  `include_partial` on the combined call. Verify partial flags and
  compare excerpts with their stored text at the reported offsets.
- Count a fact once per task if a primary item or additional preview
  identifies any listed source. A preview is an opportunity to inspect
  the source. It cannot certify a full read or a supported claim.

| Earlier arm | Extra calls | Empty → nonempty | Original / 63 | Replacing / 63 | Gains / losses | Keeping both / 63 | All facts with both / 28 | Extra bytes |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Reference | 33 | 8 of 11 | 20 | 26 | 8 / 2 | 28 | 10 | 282,863 |
| Discovery | 25 | 3 of 8 | 30 | 28 | 1 / 3 | 31 | 13 | 158,792 |

The [per-task rows](recall-source-anchor-2026-12-15.csv) include
partial-only openings. Bytes count compact UTF-8 structured responses.
All 17 partial-only follow-ups in the discovery arm returned something.
The extra 25 requests together supplied just one new fact. Keep binding
terms under caller control. Selecting them by position would discard
some earlier evidence. The [earlier optional-search probe](DOLPHINBENCH_DISCOVERY.md#offline-follow-up)
used a different executable and eligible population.

## Promoting different sources

Use the [composite search replay](RECALL_COMPOSITE_TERMS.md#replay-of-previously-opened-searches)
on `b005fb4d`. Each list contains up to 64 sources from one existing
search. Reorder exactly those IDs before consulting relevance judgments.
Use original rank for ties. For each fact, record its first linked
position or zero if absent. These offline orderings use complete source
text and could cost more than an indexed search.

| Ordering | Short, first / 138 | Short, five | Gains / losses | Verbatim, first / 138 | Verbatim, five | Gains / losses |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Original | 25 | 67 | — | 42 | 64 | — |
| Defer very similar text | 25 | 67 | 0 / 0 | 42 | 64 | 0 / 0 |
| First source for each matched term set | 25 | 50 | 4 / 21 | 42 | 61 | 0 / 3 |
| First source adding another query term | 25 | 67 | 0 / 0 | 42 | 52 | 0 / 12 |
| More distinct query terms first | 28 | 66 | 5 / 6 | 33 | 42 | 3 / 25 |
| Fuse original and term-count ranks | 25 | 64 | 2 / 5 | 30 | 66 | 5 / 3 |

In the [per-search ranks](recall-source-order-2026-12-15.csv), methods
in table order are `same`, `near`, `pattern`, `newword`, `support`
and `fusion`. Within each row, ranks separated by `|` follow fact
order. `new5` counts newly admitted sources and `changed5` includes
order-only changes. Gains and losses compare each row with the original
at five. The short and verbatim searches concern the same 60 tasks.

For text similarity use sets of consecutive five-token sequences after
full-text analysis. Represent a shorter text by its entire token sequence.
Defer a source if its Jaccard similarity to any retained source is at
least 0.8. For term sets intersect the analyzed source with the distinct
analyzed alphabetic terms from the earlier search preprocessor. Use the
saved analyzer output, which agreed across the two word analyzers for
these histories. The term-count fusion adds reciprocal ranks with
denominators `60 + rank`, starting at rank one.

Very similar text displaced just one of 293 short-search positions
and two of 235 verbatim positions in the first five. Sources sharing
the same search terms can support distinct facts. The small gain from
fusion at five on verbatim inputs came with twelve fewer first-position
hits and a loss at five on short inputs. None of these orderings ships.

The motivation comes from research on [balancing relevance and diversity](https://arxiv.org/abs/2610.09412)
and [diverse selection for retrieval](https://aclanthology.org/2026.findings-emnlp.1499/).
These simple probes do not reproduce the papers' methods.

## Must the words be close?

Compare four more orderings on those same lists. Use only analyzed
positions of query words. Fuse the original rank with one independent
proximity rank using the same reciprocal-rank formula. Give equal
proximity values the same rank, counting strictly better sources plus
one. Preserve the original order on a final tie.

| Signal | Short, first / 138 | Short, five | Gains / losses | Verbatim, first / 138 | Verbatim, five | Gains / losses |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Original | 25 | 67 | — | 42 | 64 | — |
| Nearest two distinct words | 30 | 70 | 9 / 6 | 40 | 63 | 6 / 7 |
| Density of the shortest covering span | 10 | 39 | 5 / 33 | 18 | 41 | 2 / 25 |
| Most distinct words within 16 tokens | 37 | 56 | 4 / 15 | 41 | 68 | 7 / 3 |
| Density times matched word count | 14 | 59 | 9 / 17 | 32 | 53 | 2 / 13 |

In the [per-search ranks](recall-source-distance-2026-12-15.csv), the
methods follow table order. For `nearby`, take the reciprocal of the
smallest distance between different matched words. For `bridge`, let
*m* count distinct matching words. Divide *m* − 1 by the distance
between the first and last token of the shortest span covering all
*m*. Both give zero when *m* is less than two. `window` counts words
in the most varied window at the same width as the existing opening
test. `joint` multiplies the density by *m*, using *m* for zero or
one matched word. Use larger values first.

[Tao and Zhai](https://timan.cs.illinois.edu/czhai/pub/sigir07-prox.pdf)
describe several ways to measure term proximity. These exploratory
combinations test whether the idea would help in this setting.
Every method lost first-five coverage on at least one input form.
The closest-pair variant also moved 91 of 293 short-search positions
out of the first five. There is no consistent case for a ranking
change on this evidence.
