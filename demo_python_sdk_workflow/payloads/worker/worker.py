"""Invoke one incident agent selected by the Python StepSpec."""

import json
import os
from pathlib import Path
from incident import normalize, summarize


def main():
    incoming = json.loads(Path(os.environ["MN_INPUT_FILE"]).read_text())
    fields = incoming.get("outputs", incoming)
    role = os.environ["MN_WORKFLOW_AGENT_ID"]
    if role == "normalizer":
        result = normalize(fields["incident"])
        events = []
    elif role == "summarizer":
        result = summarize(fields["result"])
        events = [
            {
                "type": "python_workflow_compiled",
                "payload": {"agents": ["normalizer", "summarizer"]},
            }
        ]
    else:
        raise ValueError(f"Unknown incident specialist {role}")
    print(
        json.dumps(
            {
                "outputs": {"result": result, "observations": events},
                "artifacts": [],
                "metrics": {},
                "status": "completed",
            }
        )
    )


if __name__ == "__main__":
    main()
