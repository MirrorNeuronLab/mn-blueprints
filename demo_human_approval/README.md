# Human Approval

Demonstrates one MirrorNeuron feature: **Human-control gate**.

Request and audit approval for a harmless mock action.

## Quick test

```bash
mn blueprint run . --offline --detached
mn run human list <run-id>
mn run human respond <run-id> demo-approval --decision approve
```

Respond while the request is pending. The default window is 15 seconds.
A rejected or expired approval fails the gate. A successful report includes
the receipt returned by the runtime interaction authority.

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
