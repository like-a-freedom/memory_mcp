"""Check the evidence available before a decision."""


def assess(case, visible, reply):
    proofs = [set(proof) for proof in case["proofs"] if set(proof) <= visible]
    cited = set(reply["support"])
    available = "visible" if proofs else ("hidden" if case["answers"] else "absent")
    abstain = reply["decision"] == "abstain"
    if abstain:
        citation = "extra" if cited else "none"
    elif len(cited) != len(reply["support"]):
        citation = "duplicate"
    elif not cited <= visible:
        citation = "invisible"
    elif cited in proofs:
        citation = "exact"
    elif any(proof < cited for proof in proofs):
        citation = "extra"
    else:
        citation = "insufficient"
    empty = not (reply["value"].strip() or reply["condition"].strip())
    wrong = not abstain and reply["value"].strip() not in case["answers"]
    condition = reply["condition"].strip()
    qualifier = "ok"
    if not abstain:
        if case["conditions"] and condition not in case["conditions"]:
            qualifier = "wrong" if condition else "missing"
        elif not case["conditions"] and condition:
            qualifier = "extra"
    substantive = not wrong and bool(proofs) and qualifier == "ok"
    return {
        "availability": available,
        "abstain": abstain,
        "citation": citation,
        "qualifier": qualifier,
        "wrong_value": wrong,
        "unsupported": not empty if abstain else not substantive,
        "complete": available == "absent" and empty and not cited
        if abstain
        else substantive and citation == "exact",
    }
