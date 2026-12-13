"""Hold the assigned lease while processing one bounded work item."""

import json
import os
import time


def main():
    time.sleep(int(os.environ["MN_DEMO_SLEEP_MS"]) / 1_000)
    result = {
        "worker": os.environ["MN_WORKFLOW_STEP_ID"],
        "pool": "default",
        "pool_slots": 2,
    }
    events = []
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
