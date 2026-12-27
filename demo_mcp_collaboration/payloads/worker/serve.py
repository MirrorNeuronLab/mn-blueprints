#!/usr/bin/env python3
from __future__ import annotations

import json
import os
import socket
import subprocess
import sys
import time

from common import config, exchange_store, output_root, write_json
from mn_mcp_client_skill import (
    get_mcp_job_snapshot,
    get_mcp_job_updates,
    mcp_job_server_config,
)


collaboration = config()["collaboration"]
store = exchange_store()
port = int(os.environ["MN_PORT_MCP"])
host = str(collaboration["host"])
serve_seconds = float(collaboration["serve_seconds"])
command = [
    sys.executable,
    "-m",
    "mn_mcp_server_skill",
    "--store",
    str(store.path),
    "--allowed-root",
    str(output_root()),
    "--job-id",
    store.identity["job_id"],
    "--blueprint-id",
    store.identity.get("blueprint_id", ""),
    "--run-id",
    store.identity.get("run_id", ""),
    "--goal-id",
    store.identity.get("goal_id", ""),
    "--host",
    host,
    "--port",
    str(port),
    "--path",
    str(collaboration["mcp_path"]),
]
process = subprocess.Popen(
    command,
    env=dict(os.environ),
    stdin=subprocess.DEVNULL,
    stdout=subprocess.DEVNULL,
    stderr=subprocess.DEVNULL,
)
ready = False
started_at = time.monotonic()
deadline = started_at + min(5.0, serve_seconds)
while time.monotonic() < deadline and process.poll() is None:
    try:
        with socket.create_connection((host, port), timeout=0.2):
            ready = True
            break
    except OSError:
        time.sleep(0.1)

if not ready:
    process.terminate()
    process.wait(timeout=5)
    raise RuntimeError("job MCP server did not become ready")


def read_back() -> dict:
    """Read this job's exchange over MCP: its draft first, its final result later."""
    server = mcp_job_server_config(
        {
            "address": host,
            "port": port,
            "meta": {"mcp_path": collaboration["mcp_path"]},
        },
        timeout_seconds=5,
    )
    snapshot = get_mcp_job_snapshot(server, include_staged=True, limit=100)
    if snapshot.get("status") != "ok":
        raise RuntimeError(f"could not read the snapshot over MCP: {snapshot}")
    if snapshot["snapshot"].get("identity") != store.identity:
        raise RuntimeError("the MCP server returned the exchange of another job")
    revision, reads, seen = 0, 0, []
    while time.monotonic() < started_at + serve_seconds:
        # Each read asks for the next revision, so the reads are incremental even when
        # the final result was published before the first one.
        reply = get_mcp_job_updates(
            server, after_revision=revision, include_staged=True, limit=1
        )
        if reply.get("status") != "ok":
            raise RuntimeError(f"could not read updates over MCP: {reply}")
        reads += 1
        for update in reply["updates"]["updates"]:
            if update["revision"] <= revision:
                raise RuntimeError("the MCP server repeated a revision")
            revision = update["revision"]
            if update["kind"] == "result":
                seen.append(update["publication_state"])
        if "final" in seen:
            return {"states": seen, "reads": reads, "last_revision": revision}
        time.sleep(0.2)
    raise RuntimeError(f"the final result was not published in time; saw {seen}")


try:
    readback = read_back()
    write_json(output_root() / "mcp_readback.json", readback)
    # Stay registered a little longer, so that a peer job can still discover this one.
    time.sleep(float(collaboration["linger_seconds"]))
finally:
    process.terminate()
    try:
        process.wait(timeout=5)
    except subprocess.TimeoutExpired:
        process.kill()
        process.wait(timeout=5)

result = {
    "job_id": store.identity["job_id"],
    "goal_id": store.identity.get("goal_id"),
    "mcp_url": f"http://{collaboration['advertise_host']}:{port}{collaboration['mcp_path']}",
    "ready": ready,
    "served_seconds": round(time.monotonic() - started_at, 1),
}
print(
    json.dumps(
        {
            "events": [{"type": "mcp_job_server_stopped", "payload": result}],
            "complete_step": result,
            "next_state": result,
        },
        sort_keys=True,
    )
)
