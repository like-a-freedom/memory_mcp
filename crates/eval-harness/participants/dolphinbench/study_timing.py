"""Time new observations only. Never replace a failed phase with its retry."""

from contextlib import contextmanager
from time import monotonic


@contextmanager
def measure(path, *, clock=monotonic, judge=None):
    if path is None:
        yield
        return
    from harness.runner import save
    from harness.submission import load_json

    previous = load_json(path.read_bytes()) if path.exists() else []
    if previous and previous[-1]["state"] == "complete":
        yield
        return
    started = clock()
    state = "failed"
    try:
        yield
        state = "complete"
    except TimeoutError:
        state = "timeout"
        raise
    except BaseExceptionGroup as group:
        if group.subgroup(TimeoutError):
            state = "timeout"
        raise
    finally:
        elapsed = (clock() - started) * 1000
        if isinstance(getattr(judge, "failure", None), TimeoutError):
            state = "timeout"
        save(path, [*previous, {"state": state, "ms": elapsed}])
