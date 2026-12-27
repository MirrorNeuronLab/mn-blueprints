"""Follow the service in Core's registry through healthy, unhealthy and healthy."""

import json
import os
import time

from common import PLAN, finish, path
from mn_sdk import Client

EXPECTED = ["passing" if status == 200 else "critical" for status in PLAN]
client = Client(timeout=5)
# Core files a service under the run that registered it.
query = {"name": "demo-health", "job_id": os.environ["MN_RUN_ID"]}
deadline = time.monotonic() + float(os.environ["MN_DEMO_WATCH_SECONDS"])


def records(**options):
    value = json.loads(client.list_services(**query, **options))
    return value if isinstance(value, list) else value.get("services", [])


seen = []
resolved = {}
while [item["status"] for item in seen] != EXPECTED:
    if time.monotonic() > deadline:
        raise TimeoutError(f"The registry did not report {EXPECTED}: {seen}")
    for service in records():
        # Core sets this time when it has probed the service.
        if not service.get("last_check_at"):
            continue
        # Core may probe before the server listens. The plan starts at its first answer.
        if not seen and service["status"] != EXPECTED[0]:
            continue
        if not seen or seen[-1]["status"] != service["status"]:
            seen.append({"status": service["status"], "at": service["last_check_at"]})
            # A client that asks for healthy services must not get a failing one.
            resolved[service["status"]] = bool(records(passing_only=True))
            port = service["port"]
    time.sleep(0.2)

result = {"port": int(port), "transitions": seen, "resolvable_when": resolved}
path("registry.json").write_text(json.dumps(result))
finish(result, "demo_health_transitions_seen")
