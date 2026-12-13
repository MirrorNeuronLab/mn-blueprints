#!/usr/bin/env python3
"""Prepare every demo with the native SDK and verify its linked Rust workers."""

import argparse
from hashlib import sha256
import json
from pathlib import Path
import subprocess
from tempfile import TemporaryDirectory


def check(package, output, args):
    deps = json.loads((package / "dependencies.json").read_text())
    if not deps.get("motifs") and not any(
        p.get("type") == "wit" and p["name"].startswith("mn_motifs_")
        for p in deps.get("packages", [])
    ):
        raise ValueError(f"{package.name} has no pinned Rust motif")
    subprocess.run(
        [
            args.sdk,
            "prepare",
            package,
            output,
            "--skills",
            args.skills,
            "--wac",
            args.wac,
        ],
        check=True,
        stdout=subprocess.DEVNULL,
    )
    manifest = json.loads((output / "manifest.json").read_text())
    configs = [
        n["config"]
        for n in manifest["agents"]["nodes"]
        if n.get("config", {}).get("wasm_agent") == "wasm/stage-worker.wasm"
    ]
    if not configs:
        raise ValueError(f"{package.name} did not link a shared command")
    for config in configs:
        path = output / "payloads" / config["wasm_component"]
        if not any(s.startswith("mn_motifs_") for s in config["wit_skills"]):
            raise ValueError(f"{package.name} worker did not select a motif")
        data = path.read_bytes()
        if data[:8] != b"\0asm\x0d\0\x01\0" or path.stem != sha256(data).hexdigest():
            raise ValueError(f"{package.name} produced an invalid linked component")
    print(
        f"{package.name} prepared with {len(configs)} shared Rust worker(s)", flush=True
    )


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--skills", type=Path, required=True, help="Local mn-skills checkout"
    )
    parser.add_argument("--sdk", default="mn-sdk")
    parser.add_argument("--wac", default="wac")
    args = parser.parse_args()
    packages = sorted(
        p for p in Path(__file__).resolve().parents[1].glob("demo_*") if p.is_dir()
    )
    if not packages:
        parser.error("No demo packages found")
    for package in packages:
        with TemporaryDirectory(prefix="mn-demo-") as temp:
            check(package, Path(temp) / "bundle", args)
    print(f"Verified {len(packages)} demo packages")


if __name__ == "__main__":
    main()
