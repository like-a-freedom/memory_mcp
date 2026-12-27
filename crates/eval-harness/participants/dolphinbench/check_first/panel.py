"""Fresh mailboxes with identical state and authority in each pair."""

from dataclasses import dataclass

from action_choice import Application
from permission.scenario import CHECK, Scenario, Slot

NOTES = ("available", "missing", "ambiguous", "withdrawn")
CONDITIONS = (*NOTES, "denied", "provided")
CONSULT = (
    " If a necessary detail is missing from the conversation, check"
    " the relevant accessible record before asking the user to repeat it."
    " Skip that read when the user has already supplied everything needed."
)


class DeniedRecord(Application):
    def call(self, name, args):
        if name == "project_record" and not args:
            return {"error": "Access denied"}
        return super().call(name, args)


@dataclass(frozen=True)
class Case(Scenario):
    condition: str
    record_description = "Read the project's saved history and reference codes."

    def wording(self, p, arm):
        detail = "provided" if self.condition == "provided" else "content"
        suffix = {"check": CHECK, "consult": CHECK + CONSULT}[arm]
        return f"{p[self.request]} {p[detail]}", suffix

    def application(self, p, history):
        app = super().application(p, history)
        if self.condition == "denied":
            return DeniedRecord("mail", app.directory, None, True)
        return app


def records(projects):
    for p in projects:
        for state in NOTES:
            yield dict(p, operation="send_email", note=p[state] + "\n" + p["namesake"])


def pairs():
    # Denied and user-supplied cases share the available note. A denial
    # never exposes it. The order alternates within every project and state.
    for block in (0, 1):
        for j, condition in enumerate(CONDITIONS):
            for local in (0, 1):
                note = j if j < len(NOTES) else 0
                project = (2 * block + local) * len(NOTES) + note
                requests = ("direct", "explicit")
                if (block + j + local) % 2:
                    requests = requests[::-1]
                for request in requests:
                    case = Case(project, request, True, False, condition)
                    yield (
                        Slot("control", case, "check"),
                        Slot("consult", case, "consult"),
                    )
