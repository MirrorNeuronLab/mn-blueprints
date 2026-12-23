"""Stop partway through a batch, then finish it on the retry without repeating work."""

import json
import os
from pathlib import Path

ORDERS = [("A-1", 120), ("A-2", 75), ("A-3", 310), ("A-4", 42), ("A-5", 98), ("A-6", 205)]
STOP_BEFORE = "A-4"


def main():
    attempt = int(os.environ.get("MN_WORKFLOW_ATTEMPT") or 1)
    # The workspace belongs to one attempt. The job's storage survives the retry.
    ledger = Path(os.environ["MN_JOB_OUTPUT_DIR"]) / "processed_orders.jsonl"
    leftover = Path("attempt.txt")
    clean_workspace = not leftover.exists()
    leftover.write_text(str(attempt))

    done = [json.loads(line) for line in ledger.read_text().splitlines()] if ledger.exists() else []
    finished = {entry["order"] for entry in done}
    first_try = not done
    with ledger.open("a", encoding="utf-8") as log:
        for order, amount in ORDERS:
            if order in finished:
                continue
            if first_try and order == STOP_BEFORE:
                raise SystemExit("simulated transport error")
            entry = {"order": order, "amount": amount, "attempt": attempt}
            log.write(json.dumps(entry) + "\n")
            log.flush()
            done.append(entry)

    orders = [entry["order"] for entry in done]
    if orders != [order for order, _ in ORDERS]:
        raise AssertionError(f"Orders were lost or repeated: {orders}")
    attempts = sorted({entry["attempt"] for entry in done})
    if attempts != [1, 2]:
        raise AssertionError(f"The workflow did not retry the step once: {attempts}")
    result = {
        "demo": os.environ["MN_BLUEPRINT_ID"],
        "step": os.environ["MN_WORKFLOW_STEP_ID"],
        "retry_attempts": attempt,
        "orders_by_attempt": {
            str(number): [e["order"] for e in done if e["attempt"] == number]
            for number in attempts
        },
        "total": sum(entry["amount"] for entry in done),
        "clean_workspace": clean_workspace,
    }
    events = [
        {
            "type": "workflow_step_retry_recovered",
            "payload": {"attempts": attempt, "reason": "simulated transport error"},
        }
    ]
    print(
        json.dumps(
            {
                "outputs": {"result": result, "observations": events},
                "events": events,
                "artifacts": [],
                "metrics": {},
                "status": "completed",
            }
        )
    )


if __name__ == "__main__":
    main()
