# Demo contract

- ID: `demo_openshell_code_generation`.
- Reusable capability: `mirrorneuron-opencode-skill`, bundled as source at
  `payloads/skills/opencode_skill` with snapshot version `0.0.0`.
- Both runners upload the worker and skill trees as sibling directories.
- Runtime: `MirrorNeuron.Runner.DockerWorker`, which runs each step in an OpenShell
  sandbox; no native coding fallback.
- Default model: `opencode/muse-spark-1.3-contributor-free`.
- Input: bundled pizza prompt and configurable sandbox project folder.
- Output: self-contained `index.html`, generation identity, verification,
  and SHA-256. Both launch paths export to `~/Download/demo_openshell_code_generation`.
- Generation writes HTML and generation metadata to the job's shared output folder,
  `MN_JOB_OUTPUT_DIR`. Verification reads them there from its own workspace and adds
  verification metadata. The standalone script uses the worker's `artifacts/` folder.
- Only generation can reach the network, and only `opencode.ai` on port 443. The
  runtime policy names hosts, not request paths or programs. The standalone script's
  `openshell-policy.yaml` is narrower.
- Failure: model/tool errors, failed process, missing HTML, or invalid structure
  stop the run. No automatic retries or paid-model fallback.
- Live requirements: Docker, OpenShell gateway, downloadable image assets,
  and permitted OpenCode Zen API. Python tests require none of these.
