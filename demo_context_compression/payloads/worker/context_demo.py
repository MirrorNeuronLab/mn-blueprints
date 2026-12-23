"""Authenticated Markdown memory demonstrations; no model or token estimates."""

from contextlib import contextmanager
import hashlib
import os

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


REQUIRED = "run:fact-0"


def store_facts(context):
    """Store the facts and return a digest of each, for the step that reads them."""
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
    return {
        "sources": {"run:" + identity: digest(body) for identity, body in bodies.items()},
        "bytes": sum(len(body.encode()) for body in bodies.values()),
    }


def digest(text):
    return hashlib.sha256(text.encode()).hexdigest()


def compile_facts(context, stored):
    """Admit evidence that an earlier step stored, within three byte budgets."""
    sources = stored["sources"]

    with clients(context) as (owner, _):

        def admit(budget):
            compiled = owner.compile_evidence(
                {
                    "version": "mn.context.evidence.v2",
                    "task": "goal-1 Preserve source-qualified runtime evidence.",
                    "source_mode": "markdown",
                    "lexical_only": True,
                    "record_scope": list(sources),
                    "sources": [{"source_id": REQUIRED, "required": True}],
                    "context_budget_utf8_bytes": budget,
                }
            )
            items = [i for bundle in compiled["bundles"] for i in bundle["items"]]
            size = sum(len(item["content"].encode()) for item in items)
            if size > budget:
                raise AssertionError(f"Admission used {size} bytes of {budget}")
            return compiled["status"], items, size

        # The required source does not fit, so nothing may be admitted in its place.
        small_status, small_items, _ = admit(1024)
        if small_status != "insufficient_budget" or small_items:
            raise AssertionError("A budget below the required source was not refused")

        budget = 2048
        status, items, selected_bytes = admit(budget)
        selected = "\n".join(item["content"] for item in items)
        if "goal-1" not in selected or "source:fact-0" not in selected:
            raise AssertionError("Bounded admission lost its goal or required source")
        _, more_items, more_bytes = admit(2 * budget)
        if more_bytes <= selected_bytes:
            raise AssertionError("A larger budget did not admit more evidence")

        for item in items + more_items:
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
        for identity, expected in sources.items():
            if digest(owner.read_complete(identity)["text"]) != expected:
                raise AssertionError("Admission changed the complete stored source")
        return {
            "contract": "mn.context.evidence.v2",
            "admission_status": status,
            "budget_bytes": budget,
            "input_bytes": stored["bytes"],
            "selected_bytes": selected_bytes,
            "small_budget_status": small_status,
            "sources_by_budget": {
                "1024": 0,
                str(budget): len({i["handle"]["source_id"] for i in items}),
                str(2 * budget): len({i["handle"]["source_id"] for i in more_items}),
            },
            "goal_preserved": True,
            "source_refs_preserved": True,
            "exact_citations": True,
            "complete_sources_preserved": True,
            "generation_calls": 0,
        }


def run_compression_demo(context):
    return compile_facts(context, store_facts(context))
