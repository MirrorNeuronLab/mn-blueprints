"""Replay a duplicate delivery against a committed operation receipt."""

import json
import os
from pathlib import Path

from mn_sdk.blueprint.motifs import run_checkpointed_step


def document(name):
    path = os.environ.get(name)
    return json.loads(Path(path).read_text()) if path else {}


payload = document("MN_INPUT_FILE")
state = document("MN_CONTEXT_FILE").get("agent_state") or {}
events = [{"type": "demo_step_observed", "payload": {"step": "run"}}]
output = {"events": events, "next_state": state}
event_id = payload.get("event_id")

if not isinstance(event_id, str):
    ids = ["evt-1", "evt-2", "evt-2", "evt-3", "evt-4", "evt-5"]
    state.setdefault(
        "checkpoint_replay",
        {"seen_ids": [], "processed_deliveries": 0, "duplicates_ignored": 0, "checkpoint_count": 0},
    )
    events.append(
        {
            "type": "checkpoint_replay_seeded",
            "payload": {"deliveries": ids, "duplicate_event_id": "evt-2"},
        }
    )
    output["emit_messages"] = [
        {
            "to": "run",
            "type": "checkpoint_event",
            "payload": {"event_id": name, "ordinal": i, "terminal": i == len(ids)},
        }
        for i, name in enumerate(ids, start=1)
    ]
else:
    checkpoint = state["checkpoint_replay"]
    observed, replayed = run_checkpointed_step(event_id, "event-v1", lambda identity: identity)
    seen = checkpoint["seen_ids"]
    duplicate = replayed or observed in seen
    if observed not in seen:
        seen.append(observed)
    checkpoint["processed_deliveries"] += 1
    checkpoint["duplicates_ignored"] += int(duplicate)
    if checkpoint["processed_deliveries"] % 2 == 0 or duplicate:
        checkpoint["checkpoint_count"] += 1
        events.append({"type": "runtime_checkpoint_state_updated", "payload": checkpoint.copy()})
    events.append(
        {
            "type": "replayed_duplicate_ignored" if duplicate else "checkpoint_event_processed",
            "payload": {"event_id": event_id, "ordinal": payload.get("ordinal")},
        }
    )
    if payload.get("terminal"):
        summary = {**checkpoint, "resume_source": "persisted_executor_agent_state"}
        result = {
            "demo": "demo_checkpoint_replay",
            "step": "run",
            "deterministic": True,
            "checkpoint_replay": summary,
        }
        if checkpoint["duplicates_ignored"]:
            events.append(
                {
                    "type": "replayed_duplicate_ignored",
                    "payload": {
                        "count": checkpoint["duplicates_ignored"],
                        "source": "persisted_executor_agent_state",
                    },
                }
            )
        events.append({"type": "checkpoint_replay_completed", "payload": summary})
        output.update(
            complete_step=result,
            emit_messages=[
                {
                    "to": "publish",
                    "type": "run_done",
                    "payload": {"result": result, "observations": events},
                }
            ],
        )

print(json.dumps(output, sort_keys=True))
