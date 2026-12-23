# MCP Job Collaboration

Demonstrates one MirrorNeuron feature: **cross-job MCP collaboration**.

Every launched instance publishes its own status, knowledge, and staged or
final results to a job-scoped SQLite exchange and serves that exchange through a
read-only Streamable HTTP MCP server. The `serve` step reads the exchange back
with an MCP client: first the draft, then only new revisions until the final
result. Meanwhile the `collaborate` step discovers peer jobs with the same goal
through the runtime registry.

A step's sandbox keeps it away from another job's port, so a job normally
discovers its peers without reading their exchanges.
The matching MCP client and server skill sources are bundled as payload
packages so the demo does not depend on an unpublished package-index version.

## Validate

```bash
mn blueprint validate .
```

## Run a collaborating pair

Launch the two jobs within about 30 seconds of each other, with one shared goal.
Core reserves a port for each of them:

```bash
mn blueprint run . --offline --fake-llm --detached \
  --run-id mcp-collab-a --follow-seconds 1 \
  --set collaboration.goal_id=demo-pair-1 \
  --set collaboration.role=research \
  --set collaboration.require_peer=true

mn blueprint run . --offline --fake-llm --detached \
  --run-id mcp-collab-b --follow-seconds 1 \
  --set collaboration.goal_id=demo-pair-1 \
  --set collaboration.role=synthesis \
  --set collaboration.require_peer=true
```

The first job starts serving while the second launches. Both poll the runtime
service registry by `goal_id` and exclude their own run. With `require_peer`, a
job fails if it finds no peer within `peer_wait_seconds`.

For an authenticated server, set `MN_MCP_COLLABORATION_TOKEN` to the same
secret value in both job environments. The token is read from the environment
and must not be placed in blueprint inputs, service metadata, logs, or
artifacts.

## Single-job smoke test

The default `collaboration.require_peer=false` lets one job prove that its MCP
server and local exchange work without a peer:

```bash
mn blueprint run . --offline --fake-llm
```

## Expected evidence

Each run writes `peer_exchange.json`, `mcp_exchange.sqlite3`, and the standard
run-store artifacts. In a paired run, `discovered_run_ids` in
`peer_exchange.json` has the other run's ID. `mcp_readback` in `result.json`
shows that the MCP client read the `staged` draft and then the `final` result.
The publish worker submits digest-verified references to both exchange files.
Its source is in `components/publication` and can be rebuilt with Cargo for
`wasm32-wasip2`.

The server binds to loopback and has no authentication by default.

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
