"""Report the controlled workflow failure to the ledger."""

import json

print(
    json.dumps(
        {
            "events": [
                {
                    "type": "workflow_step_failed",
                    "payload": {"reason": "intentional dissenting sensor"},
                }
            ]
        }
    )
)
