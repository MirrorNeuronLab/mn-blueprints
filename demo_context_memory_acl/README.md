# Context Memory ACL

Demonstrates one MirrorNeuron feature: **Context Engine role ACLs**.

Prove that a restricted role cannot retrieve private memory, and loses a record when its
access is withdrawn.

In the `remember` step the operator stores a public, a private and a draft record. In the
`run` step the auditor sees the public record and the draft. The operator then removes the
auditor from the draft, and the auditor's next search and direct read must both miss it.

## Quick test

```bash
mn blueprint validate .
mn blueprint run . --offline --fake-llm
```

Default inputs are deterministic and require no GPU, external API, downloaded model, or connector account. Use `config/default.json` to select the `json`, `file`, or `env_json` adapter.

## Expected evidence

`result.json` lists what the auditor could see before and after the withdrawal, and which
direct reads were refused.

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
