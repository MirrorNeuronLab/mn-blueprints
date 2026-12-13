"""Use a deterministic model fixture to invoke an actual local tool function."""

from __future__ import annotations
from dataclasses import asdict
import hashlib
import json
import os
from pathlib import Path

from mn_sdk.blueprint.motifs import run_bounded_tool_loop
from mn_sdk.blueprint.steps import send_output


def load_json(path_env: str, default):
    path = os.environ.get(path_env)
    if not path:
        return default
    try:
        return json.loads(Path(path).read_text(encoding="utf-8"))
    except Exception:
        return default


def mapping(value):
    return value if isinstance(value, dict) else {}


def deterministic_model_decision(payload: dict) -> dict:
    request = mapping(payload.get("forecast_request"))
    city = str(request.get("city", "Boston")).strip().title()
    day = str(request.get("day", "tomorrow")).strip().lower()
    return {
        "model": "deterministic-tool-fixture",
        "tool": "local_forecast",
        "arguments": {"city": city, "day": day},
        "reason": "forecast intent maps to the local_forecast capability",
    }


def local_forecast(arguments: dict) -> dict:
    city = arguments["city"]
    day = arguments["day"]
    seed = int(hashlib.sha256(f"{city}:{day}".encode("utf-8")).hexdigest()[:2], 16)
    baseline = {
        "Boston": (19, "clear"),
        "Seattle": (16, "overcast"),
        "Austin": (27, "sunny"),
    }.get(city, (20, "partly cloudy"))
    return {
        "city": city,
        "day": day,
        "high_c": baseline[0] + seed % 3,
        "condition": baseline[1],
        "provider": "local_fixture",
    }


def main():
    payload = mapping(load_json("MN_INPUT_FILE", {}))
    payload = payload.get("outputs", payload).get("input", payload)
    decision = deterministic_model_decision(payload)
    call_id = (
        "tool_"
        + hashlib.sha256(json.dumps(decision, sort_keys=True).encode("utf-8")).hexdigest()[:16]
    )
    requested = {"type": "llm_tool_call_requested", "payload": {"call_id": call_id, **decision}}
    session = run_bounded_tool_loop(
        lambda _trace: decision,
        {"local_forecast": lambda arguments, _key: local_forecast(arguments)},
        key=call_id,
        revision="forecast-v1",
        max_turns=1,
        max_calls=1,
    )
    tool_result = session["trace"][0]["result"]
    trace = {
        "call_id": call_id,
        "model": decision["model"],
        "tool": decision["tool"],
        "arguments": decision["arguments"],
        "result": tool_result,
        "invoked": True,
    }
    events = [requested, {"type": "llm_tool_call_completed", "payload": trace}]
    print(json.dumps(asdict(send_output({"result": {"tool_trace": trace}, "observations": events}, events=events))))


if __name__ == "__main__":
    main()
