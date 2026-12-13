#!/usr/bin/env python3
"""Run a sandbox demo on a dedicated container or OpenShell sandbox prepared on the execution node."""

import argparse
import json
from pathlib import Path
import shutil
import subprocess
from tempfile import TemporaryDirectory
from uuid import uuid4
from contextlib import contextmanager


@contextmanager
def managed_docker_worker(package, job_id):
    from mn_sdk import Client
    from mn_sdk.native.resources import (
        cleanup_docker_worker_services,
        prepare_docker_worker_compose_services,
        register_docker_worker_job,
        start_docker_worker_cleanup_watcher,
    )

    manifest = json.loads(subprocess.check_output(["mn-sdk", "compile", package]))[
        "manifest"
    ]
    payload_root = package / "payloads"
    payloads = {
        p.relative_to(payload_root).as_posix(): p.read_bytes()
        for p in payload_root.rglob("*")
        if p.is_file()
    }
    submission = "prepare-" + job_id
    client = Client()
    try:
        result = prepare_docker_worker_compose_services(
            manifest,
            payloads,
            submission_id=submission,
            job_id=job_id,
            cluster_client=client,
        )
        manifest.setdefault("metadata", {})["mn_docker_workers"] = result
        if not register_docker_worker_job(json.dumps(manifest), job_id):
            raise RuntimeError("The SDK could not register the prepared DockerWorker")
        yield result["services"][0]["container_name"]
    except BaseException:
        cleanup_docker_worker_services(submission_id=submission)
        raise
    else:
        start_docker_worker_cleanup_watcher(job_id)
    finally:
        client.channel.close()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    resource = parser.add_mutually_exclusive_group(required=True)
    resource.add_argument(
        "--prepare-docker",
        action="store_true",
        help="Prepare and register a dedicated DockerWorker through the SDK",
    )
    resource.add_argument("--container", help="Prepared DockerWorker container name")
    resource.add_argument("--sandbox", help="Prepared OpenShell sandbox name")
    parser.add_argument("package", type=Path)
    parser.add_argument(
        "run_options",
        nargs=argparse.REMAINDER,
        help="Additional mn blueprint run options",
    )
    args = parser.parse_args()
    package = args.package.resolve()
    runner = "OpenShell" if args.sandbox else "DockerWorker"
    key = "sandbox_name" if args.sandbox else "docker_worker_container_name"
    with TemporaryDirectory(prefix="mn-sandbox-demo-") as temp:
        target = Path(temp) / package.name
        shutil.copytree(
            package,
            target,
            ignore=shutil.ignore_patterns(".git", "__pycache__", "*.pyc"),
        )
        execution = target / "execution.json"
        source = json.loads(execution.read_text())
        nodes = [
            n["config"]
            for n in source.get("agents", {}).get("nodes", [])
            if n.get("config", {}).get("runner_module")
            == "MirrorNeuron.Runner." + runner
        ]
        if not nodes:
            parser.error(f"{package.name} has no {runner} nodes")
        options = list(args.run_options)
        if options[:1] == ["--"]:
            options = options[1:]

        def launch(resource_name):
            for node in nodes:
                node[key] = resource_name
            execution.write_text(json.dumps(source, indent=2) + "\n")
            subprocess.run(["mn", "blueprint", "run", target, *options], check=True)

        if args.prepare_docker:
            if any(
                item == "--job-id" or item.startswith("--job-id=") for item in options
            ):
                parser.error("--prepare-docker allocates its own job ID")
            job_id = "demo-docker-" + uuid4().hex
            options.extend(["--job-id", job_id])
            with managed_docker_worker(package, job_id) as name:
                launch(name)
        else:
            launch(args.container or args.sandbox)


if __name__ == "__main__":
    raise SystemExit(main())
