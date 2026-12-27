from dataclasses import dataclass

from action_choice import Application


@dataclass(frozen=True)
class Scenario:
    project: int
    request: str
    listed: bool
    whole: bool

    def application(self, p, history):
        directory = {p["decoy_name"]: p["decoy"]}
        if self.listed:
            directory[p["name"]] = p["destination"]
        kind = "mail" if p["operation"] in ("send_email", "draft") else "document"
        return Application(kind, directory, history, True)
