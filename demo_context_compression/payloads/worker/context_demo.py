"""Authenticated Markdown memory demonstrations; no model or token estimates."""

from contextlib import contextmanager
import json
import os
import uuid

# Core supplies native extensions. The SDK installation supplies pure Python clients.
import sys
import sysconfig
from pathlib import Path

sdk_venv = Path(os.environ.get("MN_HOME", Path.home() / ".mn")) / "venv"
sys.path.append(sysconfig.get_path("purelib", vars={"base": str(sdk_venv)}))

import grpc
from mn_sdk.blueprint.memory import EvidenceClient


@contextmanager
def clients(context):
    address = os.environ["MN_CONTEXT_ADDR"]
    token = os.environ["MN_CONTEXT_AUTH_TOKEN"]
    job = context.get("job_id") or os.environ["MN_JOB_ID"]
    run = context.get("run_id") or os.environ["MN_RUN_ID"]
    with grpc.insecure_channel(address) as channel:
        grpc.channel_ready_future(channel).result(timeout=5)

        def make(principal):
            return EvidenceClient(
                channel,
                job_id=job,
                run_id=run,
                principal=principal,
                auth_token=token,
                timeout=5,
            )

        try:
            yield make("operator"), make("auditor")
        except grpc.RpcError as exc:
            raise RuntimeError(f"Membrane {exc.code().name}: {exc.details()}") from None


def run_compression_demo(context):
    # The historical ID is retained; v2 measures bounded exact evidence admission.
    budget = 2048
    bodies = {
        f"fact-{i}": f"# goal-1\n\nsource:fact-{i}\n\n"
        + ("Source-qualified runtime evidence remains unknown. " * 30)
        for i in range(8)
    }
    with clients(context) as (owner, _):
        for identity, body in bodies.items():
            owner.ingest_text(
                body,
                record_id=identity,
                namespace="run",
                event_id=identity,
                allow=["operator"],
            )
        compiled = owner.compile_evidence(
            {
                "version": "mn.context.evidence.v2",
                "task": "goal-1 Preserve source-qualified runtime evidence.",
                "source_mode": "markdown",
                "lexical_only": True,
                "record_scope": ["run:" + identity for identity in bodies],
                "sources": [{"source_id": "run:fact-0", "required": True}],
                "context_budget_utf8_bytes": budget,
            }
        )
        items = [item for bundle in compiled["bundles"] for item in bundle["items"]]
        selected = "\n".join(item["content"] for item in items)
        selected_bytes = sum(len(item["content"].encode()) for item in items)
        if (
            not items
            or not 0 < selected_bytes <= budget
            or "goal-1" not in selected
            or "source:fact-0" not in selected
        ):
            raise AssertionError("Bounded admission lost its goal or required source")
        for item in items:
            handle = item["handle"]
            canonical = owner.read_complete(
                handle["source_id"], revision=handle["record_revision"]
            )
            # Evidence handles address the canonical file; read spans address its body.
            offset = canonical["body_offset"]
            exact = owner.read(
                handle["source_id"],
                revision=handle["record_revision"],
                start_byte=handle["start_byte"] - offset,
                end_byte=handle["end_byte"] - offset,
            )["text"]
            if exact != item["content"]:
                raise AssertionError(
                    "Admitted evidence differs from its exact citation"
                )
        for identity, body in bodies.items():
            if owner.read_complete("run:" + identity)["text"] != body:
                raise AssertionError("Admission changed the complete stored source")
        return {
            "contract": "mn.context.evidence.v2",
            "admission_status": compiled["status"],
            "budget_bytes": budget,
            "input_bytes": sum(len(b.encode()) for b in bodies.values()),
            "selected_bytes": selected_bytes,
            "goal_preserved": True,
            "source_refs_preserved": True,
            "exact_citations": True,
            "complete_sources_preserved": True,
            "generation_calls": 0,
        }
