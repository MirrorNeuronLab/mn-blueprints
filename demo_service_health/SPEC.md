# Specification: Service Health

- Blueprint id: `demo_service_health`
- Standard: `1.0`
- Primary runtime feature: `Service registration and health`
- Scenario: A service fails one of Core's health checks. A parallel step sees it become healthy, critical and healthy in the registry, and can't discover it while it is critical.
- Inputs: deterministic mock object; `json`, `file`, and `env_json` adapters are also supported.
- Output: compact JSON result and standard local run-store artifacts.
- Runtime budget: 60 seconds after warm setup, no GPU, and no public network dependency.
- Port rule: Core reserves a free port for the listener (`MN_PORT_HEALTH`).
- Success: manifest validation passes, the runtime reaches the expected terminal state, and feature-specific events or allocation state are present.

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
