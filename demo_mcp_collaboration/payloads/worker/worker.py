#!/usr/bin/env python3
from __future__ import annotations

import hashlib
import json
import os
import sqlite3
from contextlib import closing

from common import config, exchange_store, load_json_file, output_root


def start() -> dict:
    collaboration = config()["collaboration"]
    role = str(collaboration["role"])
    store = exchange_store()
    status = store.publish_status(
        "working",
        stage="bootstrap",
        progress=0.1,
        summary=f"{role} job opened its collaboration exchange.",
        metadata={"role": role},
        idempotency_key="bootstrap-status-v1",
    )
    knowledge = store.publish_knowledge(
        f"{role}-brief",
        {
            "role": role,
            "goal_id": collaboration["goal_id"],
            "claim": f"{role} is contributing deterministic evidence to the shared goal.",
        },
        stage="bootstrap",
        summary="Synthetic role brief for peer jobs.",
        idempotency_key=f"{role}-brief-v1",
    )
    staged = store.publish_result(
        "collaboration-result",
        {
            "role": role,
            "state": "draft",
            "finding": f"Provisional {role} contribution.",
        },
        stage="draft",
        summary="A deliberately staged result that peers may inspect.",
        publication_state="staged",
        idempotency_key=f"{role}-draft-v1",
    )
    return {
        "job_id": store.identity["job_id"],
        "goal_id": collaboration["goal_id"],
        "role": role,
        "revisions": [status["revision"], knowledge["revision"], staged["revision"]],
        "publication_state": staged["publication_state"],
    }


def join() -> dict:
    store = exchange_store()
    collaboration = config()["collaboration"]
    role = str(collaboration["role"])
    peer_path = output_root() / "peer_exchange.json"
    peer_exchange = load_json_file(peer_path, {"peers": [], "peer_count": 0})
    final_result = {
        "job_id": store.identity["job_id"],
        "goal_id": collaboration["goal_id"],
        "role": role,
        "peer_count": int(peer_exchange.get("peer_count") or 0),
        "peer_job_ids": peer_exchange.get("peer_job_ids") or [],
        "discovered_run_ids": peer_exchange.get("discovered_run_ids") or [],
        "saw_staged_peer_result": bool(peer_exchange.get("saw_staged_peer_result")),
    }
    readback = json.loads((output_root() / "mcp_readback.json").read_text())
    if readback["states"] != ["staged", "final"] or readback["reads"] < 2:
        raise RuntimeError(f"the MCP client missed a published result: {readback}")
    store.publish_status(
        "completed",
        stage="finalize",
        progress=1.0,
        summary="The bounded collaboration window completed.",
        metadata={"peer_count": final_result["peer_count"]},
        publication_state="final",
        idempotency_key="final-status-v1",
    )
    snapshot = store.snapshot()
    updates = store.updates()
    result = {
        "mcp_collaboration": final_result,
        "local_exchange": snapshot,
        "local_updates": updates,
        "mcp_readback": readback,
        "peer_exchange": peer_exchange,
    }
    return result


def artifact_references() -> dict:
    root = output_root()
    # The server and collaboration stages have finished. Checkpoint the journal
    # before declaring the database as one portable file.
    with closing(sqlite3.connect(root / "mcp_exchange.sqlite3")) as connection:
        busy, _, _ = connection.execute("PRAGMA wal_checkpoint(TRUNCATE)").fetchone()
        if busy:
            raise RuntimeError("MCP exchange database could not be checkpointed")
    references = {}
    for name, kind in (
        ("peer_exchange.json", "json"),
        ("mcp_exchange.sqlite3", "sqlite3"),
    ):
        body = (root / name).read_bytes()
        references[name] = {
            "type": "artifact_ref",
            "version": "mn.committed_json/v1"
            if kind == "json"
            else "mn.committed_bytes/v1",
            "kind": kind,
            "path": name,
            "size_bytes": len(body),
            "sha256": hashlib.sha256(body).hexdigest(),
        }
    return references


step = os.environ.get("MN_WORKFLOW_STEP_ID", "start")
if step == "start":
    value = start()
elif step == "join":
    value = join()
else:
    raise RuntimeError(f"worker.py does not implement step {step}")

outputs = {"result": value}
if step == "join":
    outputs["artifact_refs"] = artifact_references()

print(
    json.dumps(
        {
            "events": [
                {
                    "type": "mcp_demo_step_completed",
                    "payload": {
                        "step": step,
                        "job_id": os.environ.get("MN_JOB_ID", ""),
                    },
                }
            ],
            "outputs": outputs,
            "artifacts": [],
            "metrics": {},
            "status": "completed",
            "complete_step": value,
            "next_state": value,
        },
        sort_keys=True,
    )
)
