# Air-gapped blueprint

The workflow formats the local note with its bundled Python skill, sends the
prompt and schema through the Rust model agent, then publishes the analysis
through the Rust artifact agent. Both agent components ship in
`payloads/wasm/packages` with SHA-256 pins in `dependencies.json`. The
disconnected machine can prepare them from this package.

## Run

Place `gemma-4-E2B-it-UD-Q4_K_XL.gguf` and `model.mmproj` alongside the
license in `payloads/models/gemma4-e2b/` before exporting a real-model bundle.
The default admission requirements include 12 GiB of disk and 8 GiB of RAM.
Use a runtime with the local model backend configured.

```sh
mn blueprint validate .
mn blueprint run . --offline --set 'inputs.payload.note=The field gateway slowed down after a cache rollout.'
```

The result contains the analysis, model identifier and network policy.
`mn run result <run-id>` retrieves the published report.

## Move a paused job

```sh
mn job pause <job-id>
mn job backup <job-id> --air-gapped --output ./backups
mn job restore demo_air_gapped --input ./backups/<backup>.mn-airgap-backup.zip
```

The restore target needs a compatible platform, runtime, Python and local model
backend. Include the weights and projector when backing up a real-model run.
