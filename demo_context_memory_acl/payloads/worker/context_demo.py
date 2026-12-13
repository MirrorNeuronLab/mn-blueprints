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


def run_acl_demo(context):
    private = "PRIVATE_APPROVAL_" + uuid.uuid4().hex
    with clients(context) as (owner, auditor):
        owner.ingest_text(
            "# shared\n\nPublic observation.",
            record_id="shared",
            namespace="run",
            event_id="shared",
            allow=["operator", "auditor"],
        )
        owner.ingest_text(
            "# shared\n\n" + private,
            record_id="private",
            namespace="run",
            event_id="private",
            allow=["operator"],
        )
        if private not in owner.read_complete("run:private")["text"]:
            raise AssertionError("Restricted record was not stored")
        result = auditor.recall("shared")
        ids = [r["handle"]["source_id"] for r in result["records"]]
        if "run:shared" not in ids:
            raise AssertionError("ACL check has no positive public visibility")
        if "run:private" in ids or private in json.dumps(result):
            raise AssertionError("Private record leaked in retrieval or witness")
        try:
            auditor.read("run:private")
        except grpc.RpcError as exc:
            if exc.code() not in {
                grpc.StatusCode.NOT_FOUND,
                grpc.StatusCode.PERMISSION_DENIED,
            }:
                raise
        else:
            raise AssertionError("Private direct read was allowed")
        return {
            "auditor_visible_ids": ids,
            "private_hidden": True,
            "private_read_denied": True,
            "public_visible": True,
            "contract": "mn.context.text.v1",
        }
