"""Build the offline request using the skill shipped in this package."""

import json
import os
from pathlib import Path
import sys

sys.path.insert(
    0, str(Path(__file__).resolve().parent.parent / "skills/demo_airgap_skill/src")
)
from mn_demo_airgap_skill import build_analysis_prompt, finalize_report


def main():
    incoming = json.loads(Path(os.environ["MN_INPUT_FILE"]).read_text())
    fields = incoming.get("outputs", incoming)
    if os.environ["MN_WORKFLOW_STEP_ID"] == "prepare_note":
        system, prompt = build_analysis_prompt(fields["input"])
        outputs = {"result": {"system": system, "prompt": prompt}}
    else:
        result = finalize_report(fields["analysis"])
        outputs = {
            "result": result,
            "final_artifact": {
                "type": "air_gapped_analysis",
                "executive_summary": result["analysis"],
                "confidence": 0.8,
                "recommended_action": "Perform the three safe local checks from the analysis.",
                "source_refs": ["inputs.json", "events.jsonl", "result.json"],
                "next_steps": [],
            },
            "observations": [
                {
                    "type": "airgap_report_written",
                    "payload": {"model": result["model"], "network": result["network"]},
                }
            ],
        }
    print(
        json.dumps(
            {"outputs": outputs, "artifacts": [], "metrics": {}, "status": "completed"}
        )
    )


if __name__ == "__main__":
    main()
