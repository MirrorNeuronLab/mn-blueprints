# Service Health

Demonstrates one MirrorNeuron feature: **Service registration and health**.

Follow a service through healthy, unhealthy and healthy again in Core's registry.

The `serve` step runs an HTTP server with the `supervised_service` motif. Its `/health`
endpoint fails Core's second probe and passes every other one. The `watch` step runs at the
same time and reads the registry: a client that asks for healthy services must not get this
one while it fails. The `verify` step compares the server's answers with what the registry
reported. Core checks services about every 10 seconds, so a run takes about 40 seconds.

## Quick test

```bash
mn blueprint validate .
mn blueprint run . --offline --fake-llm
```

Default inputs are deterministic and require no GPU, external API, downloaded model, or connector account. Use `config/default.json` to select the `json`, `file`, or `env_json` adapter.

Core reserves a free port for the listener and passes it as `MN_PORT_HEALTH`.

## Expected evidence

`result.json` has the three status changes with the time of each check.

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
