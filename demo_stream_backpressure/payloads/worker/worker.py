#!/usr/bin/env python3
"""Emit a bounded burst and record the ordered drain observed by the consumer."""

import json
import os
import time
from pathlib import Path

from mn_sdk.blueprint.motifs import process_stream_item, run_checkpointed_step, stream_messages


def document(name):
    path = os.environ.get(name)
    return json.loads(Path(path).read_text()) if path else {}


step = os.environ.get("MN_WORKFLOW_STEP_ID", "produce")
burst_size = int(os.environ.get("MN_STREAM_BURST_SIZE", "10"))
bound = int(os.environ.get("MN_STREAM_QUEUE_BOUND", "3"))
stream_id = "bounded-burst-v1"
events = [{"type": "demo_step_observed", "payload": {"step": step}}]
result = {"demo": "demo_stream_backpressure", "step": step, "deterministic": True}
state = document("MN_CONTEXT_FILE").get("agent_state") or {}
output = {"events": events, "next_state": state}

if step == "produce":
    values = (i * 10 for i in range(burst_size))
    output["emit_messages"] = list(stream_messages(values, stream_id, "consume"))
    result["producer"] = {"stream_id": stream_id, "emitted": burst_size, "queue_bound": bound}
    events.append({"type": "stream_burst_emitted", "payload": result["producer"]})
    output["complete_step"] = result
else:
    payload = document("MN_INPUT_FILE")
    item = payload.get("stream_item") or payload
    if "sequence" not in item or "stream_id" not in item:
        events.append(
            {
                "type": "stream_control_message_ignored",
                "payload": {"status": "waiting_for_stream_items"},
            }
        )
    else:

        def process(record):
            time.sleep(int(os.environ.get("MN_STREAM_CONSUME_DELAY_MS", "60")) / 1000)
            return record["value"]

        def emit(value, key):
            run_checkpointed_step(json.dumps(key), json.dumps(value), lambda _: value)

        def checkpoint(cursor):
            state["stream_backpressure"] = cursor

        cursor = state.get("stream_backpressure")
        if cursor and "processed_sequences" in cursor:
            sequences = cursor["processed_sequences"]
            if sequences != list(range(len(sequences))):
                raise ValueError("Saved burst contains a sequence gap")
            cursor = {
                "stream_id": cursor["stream_id"],
                "next_sequence": len(sequences),
                "duplicates": cursor["duplicates"],
                "closed": len(sequences) == burst_size,
            }
        delivery = process_stream_item(
            item, cursor, process=process, emit=emit, checkpoint=checkpoint
        )
        saved = delivery["checkpoint"]
        events.append(
            {
                "type": "stream_item_processed",
                "payload": {
                    "sequence": item["sequence"],
                    "processed_count": saved["next_sequence"],
                    "queue_bound": bound,
                    "duplicate": delivery["duplicate"],
                },
            }
        )
        if delivery["drained"]:
            count = saved["next_sequence"]
            result["backpressure"] = {
                "producer_emitted": count,
                "consumer_processed": count,
                "queue_bound": bound,
                "policy": "block",
                "drained_sequences": list(range(count)),
                "duplicates": saved["duplicates"],
            }
            events.extend(
                [
                    {
                        "type": "stream_burst_emitted",
                        "payload": {"emitted": count, "stream_id": stream_id, "queue_bound": bound},
                    },
                    {"type": "stream_drain_completed", "payload": result["backpressure"]},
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

print(json.dumps(output, sort_keys=True))
