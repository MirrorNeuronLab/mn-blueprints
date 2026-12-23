# Context Compression

Demonstrates one MirrorNeuron feature: **CompileContext compression**.

Admit stored evidence within a byte budget while preserving goals and source references.

The `remember` step stores eight facts in the run's memory. The `run` step, a separate
worker, compiles evidence from them with three budgets. The smallest can't hold the
required source, so Membrane must refuse it instead of dropping the source.

## Quick test

```bash
mn blueprint validate .
mn blueprint run . --offline --fake-llm
```

Default inputs are deterministic and require no GPU, external API, downloaded model, or connector account. Use `config/default.json` to select the `json`, `file`, or `env_json` adapter.

## Expected evidence

`result.json` records the status and the number of admitted sources for each budget. Each
admitted item is compared with the exact span that it cites, and each stored fact with the
digest that the `remember` step took.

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
