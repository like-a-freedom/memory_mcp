# Does an object code hide earlier evidence?

## Registration · 27 December 2026

A code can name the target of an action even if the applicable rule
predates that target. First check whether that pattern is plausible
often enough to warrant new stories. Use the existing 3.4.0 archive,
with no new searches, model calls, action changes or grading. Earlier
[number roles](dolphinbench-2026-12-25/README.md#unlinked-requirements)
are known on a selected subset. This screen measures exposure only.

### Freeze the inventory first

Read only public task wording and actual first successful search inputs
from the 596 completed histories. Verify that each released test is
the exact suffix of the single user turn after the 13-character clock
prefix. Keep four incomplete histories separate. Select the first
successful recall with query or hints in tool order, even if it returned
nothing. Do not select by result content, timing relative to a required
tool, grades or source links. Mark no search explicitly. Freeze the
inventory and its digest before joining any of those labels.

Use conservative written forms, never an entity resolver. Ignore case.
No substitutions, stem matching or inferred ownership.

* A typed reference is a standalone PR, pull request, issue, ticket,
  order, invoice, case, bug, incident, task, item, document or request
  followed by spaces or a colon and an optional number sign and 1–9
  digits. Map pull request to PR. Preserve leading zeroes. A four-digit
  year from 1900 to 2099 without a number sign stays ambiguous.
* A literal code has 2–12 ASCII letters, a hyphen or underscore,
  and 1–9 digits with an optional final ASCII letter. Exclude years
  without an explicit number sign, calendar month prefixes, units and
  currencies. Do not accept substrings inside a longer word, a
  hyphenated code, a decimal, a fraction or a path. Keep punctuation
  such as a final period or parentheses outside the code. Do not equate
  different separators or a typed reference with a literal code.
* Count distinct canonical references. Two or more make the request
  ambiguous. Keep one code plus a competing untyped number sign or
  unrecognized alphanumeric code ambiguous too. Preserve separate
  flags for dates, years, amounts and remaining plain numbers. Ignore
  dates and amounts as codes. Report unsupported formats separately
  from no numeric evidence. This inventory does not cover every ID.
* For a unique reference count full forms in query and hints separately.
  For typed references also count the same digits alone as a weaker
  match if no full form occurs. A different named object with the
  same digits is not that reference. A field presence is not proof
  that the backend required a literal hit. Check boundaries and
  collisions on invented inputs before reading the archive.

### Decision and controls

After freezing, intersect with [early reads](dolphinbench-2026-12-25/reads.csv)
before the first checked request. Verify the opening order and selector.
Use the [graded gaps](scoring/reach.csv) and [opening probes](dolphinbench-2026-12-25/openings.csv).
Include both grades, complete first pages, searches without an optional
gain and cases without an early search. Count the [12 failures beyond
paging](YEAR_AND_CONSTRAINTS.md#starting-groups-and-intersections)
separately. Do not treat other opening opportunities as causal.

For each required fact use all its listed messages. Compare the full
stored text with the same recognizer. An occurrence is missing when
no listed primary source for it was seen across the actual early reads.
Count both absence of the full form and the narrower absence of **any**
standalone digit sequence equal to the numeric part in every listed
text. Check the latter even for dates, amounts and other named objects
to avoid treating an abbreviated code as definite absence. Verify
task and source totals against the prior ledgers before interpreting.

The primary count is **failed tasks among the 119 with incomplete
early evidence**, with a unique request code, its full form in the
opening query, and at least one missing fact whose listed texts lack
even the numeric part. Require at least six such tasks (about 5% of
119) across at least two histories before commissioning new transfer
examples. This is a prioritization threshold, not a significance test.
Report the broader counts, including bare-digit searches, without
substituting them for the primary count. If the threshold fails,
stop this line and prioritize whether apparently unlisted evidence
can explain missing links. Nothing here authorizes changing a target,
relaxing an identifier or treating a source as an applicable rule.

## Frozen inventory

[Inventory](scope/inventory.csv) SHA-256
`79df3dbf1f2c25f0d8b9457427c0b5754bee1a512ebc308a238a3c6dcfd10f2d`.
The first successful search in the whole trace used query alone
in 548 cases. In 48 there was no successful search. No action cutoff
or labels yet. Of 596 requests, three had a unique literal code,
none a unique typed reference, 226 only numerical forms, 163 no
detected numerical form and 204 an ambiguous or unsupported form.
Of the three, two repeated the code in query and one did not.
The strict test cannot reach six even before joining outcomes.

Of the 204 ambiguous requests, 197 contained no supported code,
three contained one alongside unsupported material and four had
multiple supported codes. The conservative rule is a poor basis
for a claim about all object identities. The flags for detected
dates, amounts, years and bare numbers are independent indicators
after removing recognized references. They can overlap within a
request. The recognizer does not parse natural-language dates or
disambiguate ordinary words that look like object labels.

### Sensitivity check before joining labels

As a separate, deliberately loose diagnostic, take every maximal
ASCII digit run of any length in the request, excluding runs equal
to calendar years 1900–2099. Keep runs also present in the opening
query, ignoring both context and formatting. Preserve leading zeroes.
Count zero, one and several distinct shared runs separately. Even
amounts, parts of dates, times and version numbers can qualify.
This tests how much the narrow screen could miss. It cannot certify
an identifier. For tasks with one shared run count missing facts
whose listed texts all lack that run. Compare with the prior
manually assigned number roles only after freezing these counts.
This diagnostic cannot replace the registered decision.

### Reference recognizer

The following Python uses the standard library only. The inventory
records the one-based tool order or zero for no search. The remaining
columns after selector are the return values of identify in order.
Unresolved means no unique reference to compare. Match status does
not describe what the server actually matched.

**Correction after review.** The original code at `860377ed` removed
years before checking untyped numbers with a number sign. For example,
it reported a unique code in “PR 42 and #2024”. The reference below
checks for a remaining number sign before consuming dates or years
and uses named fields for the reference. Rechecking all 596 rows
changed two classifications from numbers to ambiguous and set their
uncertain flag. Neither had a supported code. All matches and digit
counts stayed fixed. The corrected totals are 224 numbers and 206
ambiguous, including 199 with no supported code. The ten earlier
action targets remained ambiguous.

Keep the frozen inventory above for provenance. Apply the two
[corrections](scope/inventory-corrections.csv) by persona and task,
replacing form and uncertain only. The resulting CSV in the same row
order with LF line endings has SHA-256
`d16c98b0055ce7e743c2ddf3f628df56d266cce313b9e6a7dfb3b9165c175db6`.

```python
import re
from typing import NamedTuple

class Reference(NamedTuple):
    form: str
    label: str
    digits: str
    suffix: str = ""

left = r"(?<![\w/.-])"
right = r"(?![\w/-]|\.\w|,\d)"
kind = r"pull +request|pr|issue|ticket|order|invoice|case|bug|incident|task|item|document|request"
typed = rf"(?P<label>{kind})(?: +| *: *)(?P<hash>\# *)?(?P<num>[0-9]{{1,9}})"
literal = r"(?P<prefix>[a-z]{2,12})(?P<sep>[-_])(?P<digits>[0-9]{1,9})(?P<tail>[a-z]?)"
codes = re.compile(left + "(?:" + typed + "|" + literal + ")" + right)
reserved = set("""jan january feb february mar march apr april may jun june jul july aug august sep sept september oct october nov november dec december
kg lb lbs km mm cm mg ml gb mb tb ms hr hrs min hours days years months weeks usd gbp eur cad aud jpy rub inr chf""".split())
date = r"(?<!\w)(?:[0-9]{4}[-/][0-9]{1,2}[-/][0-9]{1,2}|[0-9]{1,2}[./-][0-9]{1,2}[./-][0-9]{2,4})(?!\w)"
year = r"\b(?:19|20)[0-9]{2}\b"
money = r"(?:[$€£¥₽]|\b(?:usd|eur|gbp|rub|cad|aud|jpy|chf|inr)\b)"
amount = rf"(?:{money} *[0-9]+(?:[.,][0-9]+)*|[0-9]+(?:[.,][0-9]+)* *{money})"
untyped_number = r"# *[0-9]+"
unknown = untyped_number + r"|[\w./-]*[a-z_/.-][0-9][\w./-]*|[0-9]+[a-z_][\w-]*"

def scan(text):
    found = set()
    uncertain = False
    def take(m):
        nonlocal uncertain
        if m['label']:
            label = re.sub('pull +request', 'pr', m['label'])
            key = Reference('typed', label, m['num'])
        else:
            key = Reference('literal', m['prefix'] + m['sep'], m['digits'], m['tail'])
        if m['prefix'] in reserved or (not m['hash'] and re.fullmatch(year,key.digits)):
            uncertain = True
        else:
            found.add(key)
        return ' '
    rest = codes.sub(take,text.lower())
    if re.search(untyped_number, rest):
        uncertain = True
    flags = []
    for pattern in (date,amount,year,unknown):
        rest, n = re.subn(pattern,' ',rest)
        flags.append(int(n>0))
    return found, (uncertain or bool(flags[3])), tuple(flags[:3]), set(re.findall(r"\b[0-9]+\b",rest))

def numeric(text,part):
    return part in re.findall('[0-9]+',text)

def identify(text,args):
    refs,uncertain,flags,bare = scan(text)
    if uncertain or len(refs)>1:
        bucket='ambiguous'
    elif refs:
        key=next(iter(refs))
        bucket=key.form
    else:
        bucket='numbers' if any(flags) or bare else 'absent'
    status='no_search' if not args else 'unresolved'
    if args and bucket in ('typed','literal'):
        fields={k:scan(args.get(k,'')) for k in ('query','hints')}
        hits=[k for k,v in fields.items() if key in v[0]]
        status='both' if len(hits)==2 else hits[0] if hits else 'absent'
        if not hits and bucket=='typed':
            weak=[k for k in fields if key.digits in scan(re.sub(r'# *(?=[0-9])',' ',args.get(k,'')))[3]]
            if weak:
                status='digits_'+('both' if len(weak)==2 else weak[0])
    return bucket,status,*flags,int(bool(bare)),len(refs),int(uncertain)
```

[Digit overlap](scope/runs.csv) SHA-256
`e0255fe616b12efd5c7ab7a6a31f582f9cc8229ce450a9c5a039a88f44bced72`.
With all 596 traces before the cutoff check, 377 had no shared
non-year run, including those without a search. Exactly one run
matched in 166 and more than one in 53. No values are exported.

## Results · the recognizer missed the positive controls

**Inconclusive for identifier scope.** Zero of the 119 failures
met the strict rule. That says little about the mechanism. In the
[earlier annotated subset](dolphinbench-2026-12-25/numbers.csv),
**all ten** requests with a number naming an action target landed
in the ambiguous group. This was a selected set of numerical
mismatches. It cannot estimate recall on all requests. We did not
adapt the patterns to those examples or start a transfer trial.

### Where the three references went

Of the 596 completed traces, 36 had no request for a checked tool
and 78 had no successful search before that request. Of those 114,
66 did have a successful search elsewhere in the trace and 48 had
none. This leaves 482 early openings, all using query alone. The
first search order and selector agreed with the archived read
ledger throughout. The three unique codes were all in this subset.

* The same code occurred in the first query in two tasks. Both
  subsequently reached every listed link before the cutoff. One
  passed and one failed.
* The third query did not contain the code. That task failed with
  two missing links. Each had a listed text with the digits, but
  none had the complete form.
* No typed reference qualified, including for the weaker digits-only
  comparison. No opening offered a code in the hints field.

### Broader sensitivity check

The three middle columns count **tasks** by the number of non-year
digit runs shared between the public request and the first query.
For exactly one shared run, the last two columns count tasks with
at least one missing fact lacking that run in every listed text,
then such facts / all missing facts in those one-run tasks. The
run can refer to an amount, a date fragment or a different object.

| Grade and early coverage | Tasks | Zero | One | Several | Tasks lacking digits | Affected / missing facts |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Fail · complete on opening | 27 | 22 | 4 | 1 | 0 | 0 / 0 |
| Fail · complete later | 32 | 18 | 9 | 5 | 0 | 0 / 0 |
| Fail · gaps | 119 | 79 | 27 | 13 | 18 | 31 / 44 |
| Pass · complete on opening | 95 | 74 | 18 | 3 | 0 | 0 / 0 |
| Pass · complete later | 142 | 63 | 58 | 21 | 0 | 0 / 0 |
| Pass · gaps | 67 | 39 | 23 | 5 | 15 | 25 / 38 |

The broad pattern occurred in **18/27 failures and 15/23 passes**
with gaps and one shared run. Six of those 18 failures had an
action target in the old annotations, two an instance and one a
period. Nine had no annotation. The optional opening added at least
one link in six and all missing links in four of the 18. It gave
no new link in the other 12. Among the 15 passes the corresponding
counts were five, four and ten. No gain need involve the same fact
as the digit mismatch.

Of the [12 failures beyond paging](YEAR_AND_CONSTRAINTS.md#starting-groups-and-intersections)
without a successful hints-only search, nine had no shared non-year
run. Three had one. Two of those three lacked that run in all sources
of at least one missing fact. The prior annotations describe one
action target and one instance. The other ten cases remain outside
that narrower observation. Do not equate any of these results with
a failed search or authorization to transfer a rule.

### Recount

[Overlap](scope/overlap.csv) covers the 482 early searches. Join
persona and task to the two frozen tables, [tasks](dolphinbench-2026-12-25/tasks.csv),
[reach](scoring/reach.csv) and [openings](dolphinbench-2026-12-25/openings.csv).
A blank is inapplicable. Lack columns count missing fact occurrences
with no listed alternative containing the reference, its numeric
part, or the one shared run respectively. Compare prior_facts_first_query
and prior_facts_with_source against facts for the three coverage groups.
Use new_to_prior from hints to count extra links at the same cutoff.
Only the private archive supports rechecking the underlying joins.

We checked stored source counts, first-page counts and earlier primary
links against the recorded IDs. The 36 traces without a checked
request have an undefined cutoff. They were kept out of the early
groups. The strict test needs an independent reference set spanning
written forms and meanings before reuse. Check alternative evidence
first. Keep the original grades and literal matching rules.
