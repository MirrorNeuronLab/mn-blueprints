"""Compare what the service answered with what Core's registry reported."""

import json
import os

from common import finish, path, step

served = json.loads(path("served.json").read_text())
registry = json.loads(path("registry.json").read_text())
statuses = [item["status"] for item in registry["transitions"]]
if served["answers"][:3] != [200, 503, 200] or statuses != [
    "passing",
    "critical",
    "passing",
]:
    raise AssertionError(f"The registry disagrees with the service: {served} {registry}")
if registry["resolvable_when"] != {"passing": True, "critical": False}:
    raise AssertionError(f"Discovery ignored the service's health: {registry}")
if served["port"] != registry["port"]:
    raise AssertionError(f"The registry has another port: {served} {registry}")

finish(
    {
        "demo": os.environ["MN_BLUEPRINT_ID"],
        "step": step.step_id,
        "service": {"name": "demo-health", "port": served["port"], "healthy": True},
        "transitions": registry["transitions"],
        "hidden_while_critical": True,
        "probes_answered": len(served["answers"]),
    },
    "demo_health_service_ready",
)
