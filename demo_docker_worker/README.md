# Docker Worker

Demonstrates one MirrorNeuron feature: **DockerWorker execution**.

Compute and verify a checksum in a slim Python container.

## Quick test

```bash
mn blueprint validate .
mn blueprint run . --offline --fake-llm
```

The `run` node uses the shared `mn-motifs.worker_python_docker@1` template.
MirrorNeuron builds `payloads/docker_worker/Dockerfile` from the public
`python:3.12-slim-bookworm` image, which includes Core’s required process
supervisor. Cache that image before running disconnected. Core executes the
checksum in the container and the Rust agent publishes its result.

## Expected evidence

The run finishes with `final_artifact.json` plus the standard run-store lifecycle, error, timeline, and observability artifacts. Inspect `workflow_state` and `events.jsonl` for the feature-specific runtime evidence.

## Blueprint package format

This blueprint uses the canonical blueprint/v1 format in both folders and ZIPs.
`manifest.json` contains identity, semantic release version, and document references.
`workflow.json` owns logical topology and policies; `execution.json` owns workers,
resources, and services; `contracts.json` owns input/output and artifact contracts.
Platform descriptors live in `extensions/`, package requirements in
`dependencies.json` when present, and operator defaults in `config/default.json`.
The SDK reads these documents together and compiles the Core execution artifact.
A ZIP contains the same files as the folder. Local overrides and invocation
configuration are resolved by the SDK before launch.
