"""Store memory in one step and use it in a later one."""

import json
import os
from pathlib import Path

from context_demo import compile_facts, store_facts


def main():
    step = os.environ["MN_WORKFLOW_STEP_ID"]
    context = json.loads(Path(os.environ["MN_CONTEXT_FILE"]).read_text())
    outputs = {}
    events = []
    if step == "remember":
        outputs["stored"] = store_facts(context)
    else:
        incoming = json.loads(Path(os.environ["MN_INPUT_FILE"]).read_text())
        fields = incoming.get("outputs", incoming)
        outputs["result"] = compile_facts(context, fields["stored"])
        events = [{"type": "context_evidence_admitted", "payload": outputs["result"]}]
        outputs["observations"] = events
    print(
        json.dumps(
            {
                "outputs": outputs,
                "events": events,
                "artifacts": [],
                "metrics": {},
                "status": "completed",
            }
        )
    )


if __name__ == "__main__":
    main()
