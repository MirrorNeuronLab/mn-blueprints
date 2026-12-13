# Openshell Worker

Demonstrates one MirrorNeuron feature: **OpenShell isolation**.

Validate a small configuration in a deny-network OpenShell sandbox.

## Run on a prepared sandbox

Use a dedicated sandbox with this blueprint’s image and policy on a gateway
registered with the execution node. On an experimental runtime that expects
a prepared sandbox name, run from the blueprint directory.

```sh
python3 ../scripts/run_prepared_demo.py --sandbox <sandbox-name> . --offline
```

## Quick test

```bash
mn blueprint validate .
mn blueprint run . --offline --fake-llm
```

Default inputs are deterministic and require no GPU, external API, downloaded model, or connector account. Use `config/default.json` to select the `json`, `file`, or `env_json` adapter.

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
