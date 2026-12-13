"""Compile the incident agents into a sequential StepSpec."""

from mn_sdk.blueprint.steps import (
    InputSpec,
    OutputSpec,
    StepSpec,
    agent,
    flow_output,
    run_input,
    sequence,
)

STEP = StepSpec(
    input=InputSpec(fields={"incident": run_input("incident")}),
    flow=sequence(agent("normalizer"), agent("summarizer")),
    output=OutputSpec(
        fields={
            "result": flow_output("result"),
            "observations": flow_output("observations"),
        }
    ),
)
