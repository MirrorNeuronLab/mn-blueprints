"""Exercise the retry recovery feature on the execution host."""

import json
import os
import hashlib
from pathlib import Path


def main():
    demo = os.environ["MN_BLUEPRINT_ID"]
    step = os.environ["MN_WORKFLOW_STEP_ID"]
    result = {"demo": demo, "step": step}
    events = []

    def retry_marker() -> Path:
        key = f"{demo}:{step}:{os.environ['MN_RUN_ID']}"
        digest = hashlib.sha256(key.encode("utf-8")).hexdigest()[:20]
        return Path("/tmp") / f"mn-blueprint-retry-{digest}.marker"

    marker = retry_marker()
    if not marker.exists():
        marker.write_text("retry requested\n", encoding="utf-8")
        result["retry_attempts"] = 1
        print(
            json.dumps(
                {
                    "events": events,
                    "next_state": result,
                    "retry_reason": "simulated transport error",
                },
                sort_keys=True,
            )
        )
        raise SystemExit(23)
    marker.unlink(missing_ok=True)
    result["retry_attempts"] = 2
    events.append(
        {
            "type": "workflow_step_retry_recovered",
            "payload": {"attempts": 2, "reason": "simulated transport error"},
        }
    )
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
