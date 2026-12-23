# Validation

2026-12-09, macOS, Rust 1.100.0 (`wasm32-wasip3`), native `mn-sdk` debug build
and the MirrorNeuron Wasmtime runner.

- `scripts/rebuild_blueprint_wit.py litigation_analyst_wasm` built the worker
  and the `source-files` and `membrane` SDK packages, and verified the skill
  pins.
- `mn-sdk prepare` compiled six steps and the child round workflow (planner
  plus four task templates) to Wasmtime workers. It composed the worker with
  the SDK packages, the email-archive and docs-to-markdown skills, and the
  `actor_review` and `artifact_bundle` motifs.
- `tests/test_litigation_analyst_wasm.py` (3 tests) ran every step and every
  round task through the runner on `examples/approval_reversal_case`. Memory
  calls reached the real Membrane component through the mn-sdk host. It
  checked:
  - the privileged source was excluded and its sentinel never appeared;
  - the graph's amounts and transaction reference, with every citation
    pointing at a recorded passage;
  - two rounds of 8 and 4 tasks, with the parallel tasks writing to one job;
  - three reviewed findings whose citations resolve to byte spans;
  - the bundle check;
  - a rejected approval stopping the run.
- The model in the test is a stand-in that quotes the passages it was shown.
  Finding quality on a real model was not evaluated.

Not covered: a run through Core with a live model, and the EMC2 sample.

## 2026-12-11 startup repair

- Rebuilt the worker and its pinned source-files and Membrane SDK bridges from
  the current mn-sdk checkout. Spark's running native host embeds the current
  Membrane engine pin.
- The three end-to-end Wasmtime tests pass against the real Membrane component,
  using the desktop's actual bundled TX-104 sample selections. Capture requests
  now use the admitted folder and inventory-relative filename.
- Core's 13 focused Wasmtime tests pass, including mixed directory/file inputs,
  a single-file input, digest mismatch and filename mismatch. Core compiles with
  warnings treated as errors.
- Live Spark run `run_law-d87e9cf7` passed source intake (six sources ingested,
  one excluded) and graph construction (12 nodes, 14 edges), then entered
  first-use Inkling 2 Mini downloading for question drafting. The download
  advanced from 1.74 GB to 1.98 GB during observation. The original empty-folder
  failure and subsequent flat-file staging failure were reproduced before repair.
- All 10 catalog manifest-contract tests pass. The final rebuild reproduces all
  three packaged components and four WIT dependency pins.
- The broader Core suite reached 1,157 passing tests and 9 skips before a Python
  OpenShell fixture failed because its interpreter could not import `grpc`.

A missing input folder is now rejected by declarative input validation before
job creation. The live run still requires its normal supervisor approval before
investigation; no live review draft has been produced yet.


## 2026-12-11 runtime lifecycle repair

- Reproduced the archive error on Spark: model preparation held a shared
  residency lock after its run stopped, while cleanup calls waited indefinitely
  for the exclusive lock and exhausted all 16 native resource providers.
- The SDK now checks the run/attempt during model readiness, exits preparation
  when execution is paused or terminal, and bounds cleanup lock waits while
  retaining ownership for a retry. Hugging Face repository blob growth now
  reaches the download inactivity watchdog. Cached model files are retained.
- The live pause/resume check also exposed a missing Wasmtime runner control
  profile. Explicit resume can restart an interrupted invocation only when the
  worker declares idempotency and passes Core's retry-safety checks. Committed
  outbox replay and uncertain-effect protection remain enforced.
- Deployed the Core adapter and all six SDK modules to Spark. The Core image,
  source checkout and installed SDK retain the repair across runtime restarts.
- Litigation run `run_law-c80d3c8c` passed start, two pauses with confirmed
  cleanup, two resumes in the same attempt, cancellation and repeated archive.
  The retained job `job_law-1b3d95d5` is archived at revision 15, data generation 1;
  its admission reservation is unreserved and no native resources remain owned
  by the litigation runs.
- A disposable Rust/WASI 0.3 job on Spark completed after pause/resume, rejected
  starts while archived, restored to active, cancelled on archive from both
  paused and running states, and passed repeated pause/resume/cancel/archive
  requests. Terminal reservations were released. The disposable jobs were
  deleted after verification; litigation data and history were retained.
- The 20 focused SDK model tests and 35 model-residency reference tests pass.
  Core's 37 focused lifecycle tests pass, as do the runner control checks and
  all five durable invocation replay tests. Core formatting, shell syntax and
  compilation with warnings treated as errors pass.
- With the SDK source import path configured, the full Core suite passes:
  1,657 tests passed and 26 optional fixtures skipped. The five durable
  invocation replay tests were run separately and all passed.

These checks establish runtime lifecycle behavior, not live model finding
quality. The litigation run was deliberately stopped during model preparation;
no legal review approval was supplied and no live review report was produced.
