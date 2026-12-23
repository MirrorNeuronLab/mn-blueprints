"""Shared by the steps: the probe plan and the job's storage."""

import json
import os
from dataclasses import asdict
from pathlib import Path

from mn_sdk.blueprint.steps import StepContext, send_output

step = StepContext.from_environment()
# What the health endpoint answers to Core's first, second and later probes.
PLAN = [200, 503, 200]


def path(name):
    return Path(os.environ["MN_JOB_OUTPUT_DIR"]) / name


def finish(result, event):
    events = [{"type": event, "payload": result}]
    outputs = {"result": result, "observations": events}
    print(json.dumps(asdict(send_output(outputs, events=events))))
