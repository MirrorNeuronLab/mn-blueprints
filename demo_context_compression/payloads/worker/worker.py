import json
import os
from pathlib import Path
from context_demo import run_compression_demo


def main():
    context = json.loads(Path(os.environ["MN_CONTEXT_FILE"]).read_text())
    result = run_compression_demo(context)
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
