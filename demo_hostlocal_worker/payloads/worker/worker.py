"""Normalize the incident on the execution host."""

import json
import os
from pathlib import Path


def main():
    message = json.loads(Path(os.environ["MN_INPUT_FILE"]).read_text())
    fields = message.get("outputs", message)
    payload = fields.get("input", fields)
    incident = payload.get("incident", {"service": "checkout", "severity": 2})
    result = {
        "runner": "host_local",
        "incident": {
            "service": str(incident["service"]).strip().lower(),
            "severity": int(incident["severity"]),
        },
        "normalized": True,
    }
    events = [{"type": "demo_step_observed", "payload": {"step": "run"}}]
    print(
        json.dumps(
            {
                "outputs": {"result": result, "observations": events},
                "events": events,
                "artifacts": [],
                "metrics": {},
                "status": "completed",
            }
        )
    )


if __name__ == "__main__":
    main()
