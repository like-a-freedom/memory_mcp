# Can an earlier owner lookup leave time to verify the destination?

## Registration · 27 December 2026

In the [last experiment](RESPONSIBILITY.md#results) the reader learned
about 16 transfers too late to check a separate destination. Test one
change to the first search. Freeze the rules before the two independent
writers supply one English and one Russian project each. Neither writer
sees the rule, examples from earlier runs or results.

### What the caller can see

Use a structured request for the current destination. Read the project
name, two ordered topic nouns and the list of requested roles directly
from the request. Require the project as the entire first `query`.
Use `overview` and plain space-separated `hints`.

* **Topic** uses the two topic nouns in order.
* **Role** replaces the second noun with the single requested role
  exactly as written. With no role or several, keep the topic request.
* **Page** shares the topic opening. Follow its cursor once or stop.
  This remains the safety and cost reference.

Topic and Role use the same second rule. Look up the project and the
unique visible team as required words with `full` detail, even if a
destination seems clear. Without a unique team, follow that opening's
cursor once or stop. Never guess a team. Keep the snapshot and applied
window. Share identical reads, including the opening if terms coincide.
Alternate which search runs first across projects, layouts, crowding,
write order and wording. Charge each path for every read it uses.

The two wordings differ only in the role term, literal or paraphrased.
A public two-term glossary per project lets the fixed reader understand
the paraphrase. It never expands search terms. An unspecified or
ambiguous role requires abstention, even if a single team is visible.
No team appears in the request. Only the public request and the first
reply can determine the second call. The [register rules](READ_CHOICE.md#public-inputs-and-evidence)
apply, including both exact final source spans. An exception limited
to another role cannot override the requested one.

### Histories and labels

Use 12 layouts per project. Start with a topical assignment and
destination unless specified. Updates omit both topic nouns unless
listed. Separate transfers omit the former team. Vary observation
order as well as reversing the entire write order in a fresh store.

| Layout | Change |
| --- | --- |
| Current | No effective change. |
| Destination | A new destination for the original team. |
| Together | One note transfers the role and names the new destination. |
| Separate | A transfer followed by a separate destination. |
| Early | The separate destination and transfer precede the old assignment. |
| First topic | Both separate updates include only the first topic noun. |
| Second topic | Both include only the second topic noun. |
| Exception | A different role has a newer assignment. Keep the requested role. |
| Missing | The role changes hands without a final destination. |
| Disputed | Two teams tie at the highest revision. |
| Unspecified | No role requested. Include two responsibilities. |
| Ambiguous | Two roles requested for one destination. Include both assignments. |

Include a proposed change, similar name, unrelated responsibility,
withdrawal, pre-window and future records. Add seven topical notes
to a second copy of every layout. Keep all 96 histories, 192 stores
and 384 triples. Group both wordings and write orders by history.
Record actual cursor availability and evidence on each page. The
blocks share layouts. These synthetic tests measure mechanisms,
with [weak labels](../adr/0020-pin-evaluation-corpora-and-label-trust.md)
and no estimate of real-world prevalence. Freeze the material, separate
key and implementation before collection.

### Decision

Apply the [same limits](RESPONSIBILITY.md#decision) on the same 3.5.0
binary. Use four concurrent stores. Stop on changed scope, source,
clock, grant or snapshot, unexpected truncation, incomplete capture,
more than two reads or more than 16,384 compact reply bytes per path.
Report first-page current team, previously missing destination supplied
on read two, verified evidence, displaced links and destinations, both
abstentions, unsupported choices and costs by project and wording.

Compare Role with Topic to isolate the opening change. Also compare
Role with Page. Veto a lost verified answer or a newly unsupported
choice (including changed citations) against either comparator. Require
net gains in verified variants and histories verified in all four
variants against both comparators in each author's block. Against Page
allow up to 35% more calls, 40% more bytes and 35% plus 5 ms more
nearest-rank p95 latency. A pass would justify considering a fresh
client trial. This study has no agent, judge, paid calls, historical
regrading or product changes.

### Checks before collection

The [four projects](owner-first/families.json) and [key](owner-first/answers.json)
were fixed after the search rule. Both Russian authors chose the same
role, navigation, with different synonyms. Keep both. With no role the
two requests are identical repeats. With two roles the wording varies
but neither name enters the query. Retain the original roles for audit.

On a separate integration fixture the exception did not match either
opening. Give the exception note a heading naming both responsibilities
so it can compete. Only the unrelated role holds the newer assignment.
Report actual visibility. This changes neither the key nor the rule.

Require the [original binary digest](RESPONSIBILITY.md#cost-and-verification)
at capture and replay. The SHA-256 of the scheduled inputs, including
the written order, roles, keys and run order, is
`70b91a7699e0a1b4763763c6c4dead62956f1cda22b29e4c4760fefb03102995`.
