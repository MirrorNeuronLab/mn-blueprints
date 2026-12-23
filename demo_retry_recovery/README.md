# Retry Recovery

Demonstrates one MirrorNeuron feature: **Step retry policy**.

Stop partway through a batch, then finish it on the retry without repeating work.

The first attempt processes three of six orders and stops with an error. The step's retry
policy in `workflow.json` starts a second attempt in a new workspace. It reads the ledger
in the job's storage and processes only the other three.

## Quick test

```bash
mn blueprint validate .
mn blueprint run . --offline --fake-llm
```

Default inputs are deterministic and require no GPU, external API, downloaded model, or connector account. Use `config/default.json` to select the `json`, `file`, or `env_json` adapter.

## Expected evidence

`result.json` lists the orders that each attempt processed. The step fails if an order is
missing or repeated, or if the workflow did not start exactly one more attempt.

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
