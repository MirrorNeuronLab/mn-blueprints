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


def store_records(context):
    """The operator stores one public, one private and one shared draft record."""
    records = {
        "shared": ("# shared\n\nPublic observation.", ["operator", "auditor"]),
        "private": ("# shared\n\nPRIVATE_APPROVAL_" + uuid.uuid4().hex, ["operator"]),
        "draft": ("# shared\n\nDraft observation.", ["operator", "auditor"]),
    }
    with clients(context) as (owner, _):
        return {
            "revisions": {
                identity: owner.ingest_text(
                    text,
                    record_id=identity,
                    namespace="run",
                    event_id=identity,
                    allow=allow,
                )["revision"]
                for identity, (text, allow) in records.items()
            }
        }


def audit_records(context, stored):
    """The auditor reads what an earlier step stored, before and after a withdrawal."""
    with clients(context) as (owner, auditor):

        def visible():
            result = auditor.recall("shared")
            return result, sorted(r["handle"]["source_id"] for r in result["records"])

        def denied(source_id, **options):
            try:
                auditor.read(source_id, **options)
            except grpc.RpcError as exc:
                if exc.code() not in {
                    grpc.StatusCode.NOT_FOUND,
                    grpc.StatusCode.PERMISSION_DENIED,
                }:
                    raise
                return True
            return False

        private = owner.read_complete("run:private")["text"].split()[-1]
        if not private.startswith("PRIVATE_APPROVAL_"):
            raise AssertionError("Restricted record was not stored")
        _, before = visible()
        if before != ["run:draft", "run:shared"]:
            raise AssertionError(f"The auditor should see both shared records: {before}")

        # Removing the auditor from the record takes effect for its next read.
        draft = owner.read_complete("run:draft")["text"]
        owner.ingest_text(
            draft,
            record_id="draft",
            namespace="run",
            event_id="withdraw-draft",
            expected_version=stored["revisions"]["draft"],
            allow=["operator"],
        )
        result, ids = visible()
        if "run:shared" not in ids:
            raise AssertionError("ACL check has no positive public visibility")
        if "run:private" in ids or private in json.dumps(result):
            raise AssertionError("Private record leaked in retrieval or witness")
        if "run:draft" in ids or not denied("run:draft"):
            raise AssertionError("The auditor can still read the withdrawn record")
        if not denied("run:private"):
            raise AssertionError("Private direct read was allowed")
        if owner.read_complete("run:draft")["text"] != draft:
            raise AssertionError("Withdrawing access changed the operator's record")
        return {
            "auditor_visible_before": before,
            "auditor_visible_ids": ids,
            "withdrawn_read_denied": True,
            "private_hidden": True,
            "private_read_denied": True,
            "public_visible": True,
            "contract": "mn.context.text.v1",
        }


def run_acl_demo(context):
    return audit_records(context, store_records(context))
