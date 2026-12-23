"""Check two configurations, and measure what the step's sandbox refuses."""

import json
import os
import socket
import subprocess
from pathlib import Path

HERE = Path(__file__).resolve().parent


def problems(config):
    found = []
    if not isinstance(config.get("name"), str) or not config["name"]:
        found.append("name must be a non-empty string")
    if type(config.get("workers")) is not int or not 1 <= config["workers"] <= 8:
        found.append("workers must be between 1 and 8")
    if config.get("network") != "deny":
        found.append("network must be deny")
    return found


def refused_write(folder):
    target = Path(folder) / "mn-demo-write"
    try:
        target.write_text("x")
    except OSError as exc:
        return type(exc).__name__
    target.unlink()
    raise AssertionError(f"The sandbox let the step write to {folder}")


def refused_https(url):
    """The step's proxy must answer for the policy. No connection at all also counts."""
    run = subprocess.run(
        ["curl", "--silent", "--show-error", "--max-time", "10", "--output", "/dev/null", url],
        capture_output=True,
        text=True,
    )
    if run.returncode == 0:
        raise AssertionError(f"The sandbox let the step reach {url}")
    return run.stderr.strip()


def refused_socket(address):
    try:
        socket.create_connection(address, timeout=5).close()
    except OSError as exc:
        return type(exc).__name__
    raise AssertionError(f"The sandbox let the step connect to {address}")


def main():
    checked = {
        name: problems(json.loads((HERE / f"{name}.json").read_text()))
        for name in ("valid_config", "invalid_config")
    }
    if checked["valid_config"] or len(checked["invalid_config"]) != 2:
        raise AssertionError(f"The configuration checks are wrong: {checked}")
    if os.getuid() == 0:
        raise AssertionError("The step runs as root")
    own_file = Path("scratch.txt")
    own_file.write_text("the workspace is writable")
    result = {
        "runner": "docker_worker",
        "config_valid": True,
        "rejected_config": checked["invalid_config"],
        "network_policy": "deny-all",
        "user_id": os.getuid(),
        "workspace_writable": own_file.read_text() != "",
        "refused": {
            "write /usr": refused_write("/usr"),
            "write /etc": refused_write("/etc"),
            "https": refused_https("https://example.com"),
            "socket": refused_socket(("1.1.1.1", 443)),
        },
    }
    events = [{"type": "openshell_policy_verified", "payload": result["refused"]}]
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
