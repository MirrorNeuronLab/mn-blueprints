"""Exercise the canary deployment feature on the execution host."""

import json
import os
import time

demo = os.environ["MN_BLUEPRINT_ID"]
step = os.environ["MN_WORKFLOW_STEP_ID"]
result = {"demo": demo, "step": step}
events = []


events.append(
    {
        "type": "demo_canary_candidate_ready",
        "payload": {"revision": os.environ.get("MN_DEMO_REVISION", "v1")},
    }
)
time.sleep(float(os.environ.get("MN_DEMO_SERVICE_SECONDS", "15")))
result["candidate"] = {
    "ready": True,
    "revision": os.environ.get("MN_DEMO_REVISION", "v1"),
}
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
