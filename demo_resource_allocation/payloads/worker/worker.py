"""Exercise the resource allocation feature on the execution host."""

import json
import os


def main():
    demo = os.environ["MN_BLUEPRINT_ID"]
    step = os.environ["MN_WORKFLOW_STEP_ID"]
    result = {"demo": demo, "step": step}
    events = []
    raw = os.environ.get("MN_ALLOCATION_JSON", "{}")
    try:
        allocation = json.loads(raw)
    except json.JSONDecodeError:
        allocation = {"raw": raw}
    result["allocation"] = allocation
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
