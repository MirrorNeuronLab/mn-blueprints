"""Map records through Core and publish one ordered reduction."""

import json
import os
from pathlib import Path

from mn_sdk.blueprint.motifs import gather_item, scatter_items


def document(name):
    path = os.environ.get(name)
    return json.loads(Path(path).read_text()) if path else {}


def reduce_scores(rows):
    return {
        "mapped_items": len(rows),
        "collected_scores": rows,
        "score_total": sum(row["score"] for row in rows),
    }


payload = document("MN_INPUT_FILE")
context = document("MN_CONTEXT_FILE")
step_id = (context.get("workflow") or {}).get("step_id") or os.environ["MN_WORKFLOW_STEP_ID"]
step = step_id.split("[", 1)[0]
events = [{"type": "demo_step_observed", "payload": {"step": step_id}}]
result = {"demo": "demo_dag_scatter_gather", "step": step_id, "deterministic": True}
output = {"events": events}

if step == "scatter":
    records = payload.get("records", [1, 2, 3, 4, 5])
    items = [
        {"record_id": f"r-{i}", "value": value, "count": len(records)}
        for i, value in enumerate(records, start=1)
    ]
    events.append(scatter_items("worker", items, max_items=1000))
    result["scatter"] = {"requested_items": len(items), "target": "worker"}
    output["complete_step"] = result
    if not items:
        output["emit_messages"] = [
            {"to": "collect", "type": "empty_gather", "payload": {"count": 0}}
        ]
elif step == "worker":
    item = payload.get("item")
    if item is not None:
        value = item["value"]
        if not isinstance(value, (int, float)):
            raise ValueError("Mapped record value must be numeric")
        row = {
            "record_id": item["record_id"],
            "map_index": payload["map_index"],
            "score": value * value,
        }
        result["mapped_score"] = row
        events.append({"type": "mapped_record_scored", "payload": row})
        output["emit_messages"] = [
            {
                "to": "collect",
                "type": "worker_done",
                "body": {"mapped_score": row, "count": item["count"]},
            }
        ]
    output["complete_step"] = result
else:
    row = payload.get("mapped_score")
    if row is None and payload.get("count") != 0:
        events.append(
            {"type": "gather_control_message_ignored", "payload": {"reason": "no mapped item"}}
        )
    else:
        if row is not None:
            events.append({"type": "gather_item_received", "payload": row})
        group = gather_item(
            "scores",
            payload["count"],
            reduce_scores,
            index=row["map_index"] if row is not None else None,
            value={k: row[k] for k in ("record_id", "score")} if row else None,
        )
        if group["ready"]:
            result["gather"] = group["result"]
            events.extend(
                [
                    {
                        "type": "workflow_step_scattered_observed",
                        "payload": {"mapped_items": group["received"]},
                    },
                    {"type": "workflow_gather_completed", "payload": group["result"]},
                ]
            )
            output.update(
                complete_step=result,
                emit_messages=[
                    {
                        "to": "publish_result",
                        "type": "final_result",
                        "payload": {"result": result, "observations": events},
                    }
                ],
            )
        else:
            events.append(
                {
                    "type": "workflow_gather_waiting",
                    "payload": {
                        "received": group["received"],
                        "waiting_for": payload["count"] - group["received"],
                    },
                }
            )

print(json.dumps(output, sort_keys=True))
