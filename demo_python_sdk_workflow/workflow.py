"""Decorated Python SDK example using the packaged incident operations."""

from mn_sdk import agent, workflow
from payloads.worker.incident import normalize, summarize


class IncidentAgents:
    @agent.defn(name="normalize", type="map", runner="host_local", timeout_seconds=10)
    def normalize(self, incident=None):
        return normalize(
            incident if incident is not None else {"service": "checkout", "severity": 2}
        )

    @agent.defn(
        name="summarize", type="reduce", runner="host_local", timeout_seconds=10
    )
    def summarize(self, incident=None):
        return summarize(
            incident
            if incident is not None
            else {"service": "checkout", "severity": 2, "normalized": True}
        )


@workflow.defn(name="demo_python_sdk_workflow_v2", recovery_mode="local_restart")
class DemoPythonSdkWorkflow:
    def __init__(self):
        self.agents = IncidentAgents()

    @workflow.run
    def run(self):
        return self.agents.summarize(
            self.agents.normalize({"service": "checkout", "severity": 2})
        )
