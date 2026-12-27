# MirrorNeuron Runtime Demo Blueprints

All 29 demo packages use Rust/WASI components from `mn-motifs`. The SDK links
the digest-pinned agents at preparation time. Feature-specific stages use the
runtime they demonstrate, including BEAM, Python 3.12, Docker and OpenShell.
The shared publisher writes the run result and its evidence through Core.

The streaming, service health, checkpoint replay, scatter/gather and tool-call demos use the experimental Python SDK with its Wasm extra. The branch and fallback demos bind their existing steps in `workflow.motifs`. Their package READMEs identify the matching callbacks or graph bindings.

| Blueprint | Category | Primary feature |
|---|---|---|
| `demo_air_gapped` | Execution | Offline agent and model bundle |
| `demo_openshell_code_generation` | Execution | Generate and verify HTML inside OpenShell |
| `demo_native_beam_agent` | Execution | Native BEAM module agent |
| `demo_hostlocal_worker` | Execution | HostLocal execution |
| `demo_docker_worker` | Execution | DockerWorker execution |
| `demo_openshell_worker` | Execution | OpenShell isolation |
| `demo_python_sdk_workflow` | Execution | Python SDK compilation |
| `demo_dag_linear` | Workflow DAG | Linear DAG |
| `demo_dag_fork_join` | Workflow DAG | Parallel fork/join |
| `demo_dag_scatter_gather` | Workflow DAG | Runtime scatter/gather |
| `demo_dag_conditional_branch` | Workflow DAG | Conditional branching |
| `demo_dynamic_workflow` | Workflow DAG | Bounded dynamic DAG patching |
| `demo_dag_failure_fallback` | Workflow DAG | Failure-triggered fallback |
| `demo_dag_quorum` | Workflow DAG | Quorum trigger |
| `demo_human_approval` | Collaboration | Human-control gate |
| `demo_llm_tool_call` | Collaboration | LLM tool orchestration |
| `demo_mcp_collaboration` | Collaboration | Cross-job MCP collaboration |
| `demo_context_memory_acl` | Memory | Context Engine role ACLs |
| `demo_context_compression` | Memory | CompileContext compression |
| `demo_stream_backpressure` | Runtime Operations | Stream backpressure |
| `demo_executor_pool` | Runtime Operations | Executor lease capacity |
| `demo_service_health` | Runtime Operations | Service registration and health |
| `demo_resource_allocation` | Runtime Operations | Resource-aware placement |
| `demo_retry_recovery` | Runtime Operations | Step retry policy |
| `demo_checkpoint_replay` | Runtime Operations | Checkpoint resume |
| `demo_periodic_schedule` | Runtime Operations | Periodic scheduling |
| `demo_event_trigger` | Runtime Operations | Event-triggered jobs |
| `demo_observability_trace` | Runtime Operations | Run-store observability |
| `demo_canary_deployment` | Runtime Operations | Canary promotion |

## Blueprint repositories

These product blueprints are maintained in their own public repositories and pinned
here as Git submodules. `index.json` controls their catalog publication.

| Blueprint | Repository |
|---|---|
| `financial_advisor` | [mn-blueprint-financial_advisor](https://github.com/MirrorNeuronLab/mn-blueprint-financial_advisor) |
| `research_assistant` | [mn-blueprint-research_assistant](https://github.com/MirrorNeuronLab/mn-blueprint-research_assistant) |
| `microduck_controller` | [mn-blueprint-microduck_controller](https://github.com/MirrorNeuronLab/mn-blueprint-microduck_controller) |
| `ros_amr_controller` | [mn-blueprint-ros_amr_controller](https://github.com/MirrorNeuronLab/mn-blueprint-ros_amr_controller) |

Clone the catalog with its pinned packages:

```bash
git clone --recurse-submodules https://github.com/MirrorNeuronLab/mn-blueprints.git
```

To update an existing `development` checkout and all its submodules:

```bash
./scripts/git-pull-all.sh
```

The script pulls the catalog first, then each submodule's latest `development`,
and clones any submodule that is missing. It only fast-forwards. A repository
with diverged commits, conflicting local changes or another branch is left as
it is and listed at the end.

To load the exact commits recorded by the catalog instead, run:

```bash
git submodule update --init --recursive
```

Use `development` for local work in the catalog and each submodule. Create the
branch from the current commit if it does not exist yet.

The commit-and-push script stages all non-ignored changes and pushes each
submodule's `development` branch before committing its updated pin in the
parent repository.

```bash
./scripts/git-push-all.sh "Describe the changes"
```

Submodule URLs use public HTTPS and development origins may use SSH. Local
development reads the checked-out folders without fetching or changing their
revisions.

When the production runtime is ready, run the release script from a clean
`development` catalog checkout:

```bash
./scripts/sync-development-to-main.sh --dry-run
./scripts/sync-development-to-main.sh
```

The script fetches the current production `main` into a disposable checkout and
replays pending public changes onto it. Already cherry-picked changes are a
successful no-op. Production `index.json`, `.gitmodules`, and root `README.md`
are preserved; development-only packages and private submodules are excluded.
Private repositories are never checked out or pushed by this command. Add new
public catalog entries and change production policy explicitly on `main`.

The dry run changes no source refs or remote branches. Publication uses an
ordinary fast-forward push and leaves `development` and its submodules intact.
Conflicts and development merge commits stop before publication for explicit
review. Commit or stash catalog changes before running either mode.

Run the offline Git integration checks with:

```bash
python3 -B scripts/test_promote_public_catalog.py
```

## Verify and run the demos

Use the tools installed by `install_dev.sh --use-experimental-sdk`. From this
checkout, set the paths to the local motif and skill catalogs. Preparing the
suite checks all demo folders, including the two outside the published index.

```sh
export PATH="$HOME/.mn/bin:$PATH"
export MN_MOTIFS_ROOT=/path/to/mn-motifs
export MN_SDK_PYTHON="$HOME/.mn/venv/bin/python"
python3 scripts/run_demo_suite.py --skills /path/to/mn-skills
mn blueprint run ./demo_dag_linear --offline --fake-llm
```

Use each demo’s README for its operator workflow. The context demos use the
authenticated Context Engine. The human approval demo waits for a decision.
Docker and OpenShell require prepared worker resources on the execution node.
The offline Gemma run requires locally supplied model files.

## Canonical packages

`index.json` is an ordered list of published package paths. Names, descriptions,
versions, requirements, and product information come from each package's documents.
Catalog reads validate data without importing Python code or preparing resources.
All folders and ZIPs use `https://mirrorneuron.io/schemas/blueprint/v1/manifest.schema.json`.
Use `mn_sdk.blueprints.read_blueprint`, `resolve_config`, and `compile_blueprint`;
`open_blueprint` adds ZIP extraction and `export_blueprint` preserves the full package.
External dependencies remain declared; offline vendoring is optional.

## Dependency ranges

Python blueprints declare the SDK once in `packages`, as `mn-sdk>=0.1.5` with the
extras their workers use. The earlier `mirrorneuron-python-sdk`, `mn-python-sdk-*`
and `mn-blueprint-blocks` names are retired. Other MirrorNeuron Python dependencies
use at least `>=1.3.47`. Bundled demo distributions are versioned
`1.3.47` and their declarations use the same minimum. Third-party libraries retain
their own version families (for example `numpy>=2.3.5,<3.0`). Package identity
versions and container image digests remain concrete artifact identities.

## Rust workers and shared skills

`financial_advisor_wasm`, `research_assistant` and `ros_amr_controller` run Rust components from
`payloads/wasm/` and use shared skills and motifs through WIT. Their source is in `wasm/`, and
`dependencies.json` pins each skill, motif and SDK package by SHA-256. After a source change,
rebuild the component and its pins:

```bash
python3 scripts/rebuild_blueprint_wit.py research_assistant \
  --sdk ../mirror-neuron-set/mn-sdk --skills ../mirror-neuron-set/mn-skills \
  --target-dir /tmp/blueprint-wasm --write
```

`financial_advisor_wasm` is the Rust version of `financial_advisor`. It is not in `index.json`.

## Runtime activity

Use `mn_sdk.report_activity(message, kind="action", level="info",
owner_blueprint=..., step_id=..., run_dir=...)` for actual domain work and
observed findings. `kind` is `action`, `result`, `finding`, `milestone`, or
`diagnostic`; `level` is `debug`, `info`, `warning`, or `error`.
Use `mn_sdk.activity_operation(message, completed=...)` around a synchronous
domain operation when action/result reporting is sufficient. Do not define
blueprint-local formatters, publishers, stdout prefixes, or event clocks.
The SDK supplies the canonical `mn.runtime.event.v1` envelope with identity,
UTC timestamp, blueprint owner, run, step, and agent attribution. Existing
shell/native protocol records are normalized by Core at publication.
Only report observed facts; unchanged frame sampling and model bookkeeping
belong in diagnostics. Full outputs remain in artifacts.
