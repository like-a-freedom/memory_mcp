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

```python
import re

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
unknown = r"# *[0-9]+|[\w./-]*[a-z_/.-][0-9][\w./-]*|[0-9]+[a-z_][\w-]*"

def scan(text):
    found = set()
    uncertain = False
    def take(m):
        nonlocal uncertain
        if m['label']:
            key = re.sub('pull +request', 'pr', m['label']), m['num'], ''
        else:
            key = m['prefix'] + m['sep'], m['digits'], m['tail']
        if m['prefix'] in reserved or (not m['hash'] and re.fullmatch(year,key[1])):
            uncertain = True
        else:
            found.add(key)
        return ' '
    rest = codes.sub(take,text.lower())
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
        bucket='literal' if key[0][-1] in '-_' else 'typed'
    else:
        bucket='numbers' if any(flags) or bare else 'absent'
    status='no_search' if not args else 'unresolved'
    if args and bucket in ('typed','literal'):
        fields={k:scan(args.get(k,'')) for k in ('query','hints')}
        hits=[k for k,v in fields.items() if key in v[0]]
        status='both' if len(hits)==2 else hits[0] if hits else 'absent'
        if not hits and bucket=='typed':
            weak=[k for k in fields if key[1] in scan(re.sub(r'# *(?=[0-9])',' ',args.get(k,'')))[3]]
            if weak:
                status='digits_'+('both' if len(weak)==2 else weak[0])
    return bucket,status,*flags,int(bool(bare)),len(refs),int(uncertain)
```

[Digit overlap](scope/runs.csv) SHA-256
`e0255fe616b12efd5c7ab7a6a31f582f9cc8229ce450a9c5a039a88f44bced72`.
With all 596 traces before the cutoff check, 377 had no shared
non-year run, including those without a search. Exactly one run
matched in 166 and more than one in 53. No values are exported.
