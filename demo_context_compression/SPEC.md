# Specification: Context Compression

- Blueprint id: `demo_context_compression`
- Standard: `1.0`
- Primary runtime feature: `CompileEvidence v2 bounded admission`
- Scenario: Admit exact Markdown evidence within a UTF-8 byte budget while preserving the goal, required source references and complete stored originals. One step stores the evidence and another compiles it; a budget below the required source is refused.
- Inputs: deterministic mock object; `json`, `file`, and `env_json` adapters are also supported.
- Output: compact JSON result and standard local run-store artifacts.
- Runtime budget: 20 seconds after warm setup, no GPU, and no public network dependency.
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

## Current context contract

Authenticated Membrane v2 uses Markdown TextMemory v1 with per-job DuckDB. The
worker requires the trusted address/auth token and owns its run-scoped records.
Legacy AddItem/GetContext/CompileContext RPCs are removed. No model compressor,
Redis memory or estimated token count is used. ACL success requires public
visibility plus private retrieval/witness exclusion and denied direct reads.
Evidence admission requires exact revision/span citations and unchanged complete
stored bodies; its byte budget does not establish serving-token efficiency.
