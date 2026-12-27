# Financial Advisor WASM

A review-only household finance blueprint. Its payload is Rust, and it uses shared skills through
WIT. It gives the same review as the Python `financial_advisor` blueprint, without a Python
environment or a container image.

Put bank statements, receipts, bills, income records, W-2s, 1099s, tax-form images with answer
files and portfolio files in the input folder. The blueprint reads the statements, summarizes
cash flow, prepares draft tax workpapers, estimates portfolio risk and writes one report for you
and your advisor.

## Run

From the repository root:

```bash
mn blueprint run ./financial_advisor_wasm
```

The default input folder is `examples/sample_inputs`. The default output folder is
`~/Downloads/financial-advisor-wasm`. The sample records are synthetic.

## Steps

Seven steps run in order, because every area adds to one evidence packet. The shared
`mn-motifs.linear_four` and `mn-motifs.linear_three` motifs supply the shape.

| Step | What it does | Specialists |
| --- | --- | --- |
| `prepare_financial_packet` | Lists and reads the documents | folder watcher, document reader |
| `analyze_household_finances` | Reads statements and reviews cash flow | statement extractor, cash-flow normalizer, cash-flow analyst |
| `prepare_tax_review` | Captures form fields and drafts workpapers | tax router, form capturer, workpaper preparer, tax reviewer |
| `analyze_portfolio_risk` | Estimates risk and checks policy limits | context loader, market data loader, risk engine, portfolio reviewer |
| `collect_public_finance_guidance` | Lists official guidance pages by topic | public finance researcher |
| `reconcile_advisor_evidence` | Joins the evidence and audits it | evidence reconciler, review auditor |
| `publish_financial_review_packet` | Writes the report and audit files | advice reporter |

One Rust component, `payloads/wasm/financial-worker.wasm`, runs every step. Core grants each step
only the capabilities listed for it in `execution.json`.

## Shared skills

- `docs_to_markdown_skill` converts PDFs and images, and owns OCR.
- `grounded_output_skill` finds figures that the evidence does not contain.
- The SDK `source-files` and `workflow-context` packages capture documents and index the report.
- `mn-motifs.artifact_bundle` checks that every declared file is ready before publication.

`dependencies.json` pins each one by SHA-256.

## What the model can change

The Rust rules compute every total. A model only adds review notes, questions and risk flags. It
cannot remove a gap or a blocker that the rules found.

A review statement is left out when it states a figure that is not in the evidence the model was
given. A rejected summary is replaced by the deterministic one. The report says that text was left
out, and `final_artifact.json` counts it per specialist in `review_text_left_out`. The check
compares figures only. It does not show that a statement is true.

Change it under `review_grounding` in `config/default.json`: `decimals` (accepted rounding,
default 2), `counts_up_to` (small whole numbers that are always accepted, default 10) and `enabled`.

Normal runs need a live model and fail without one. A quick test (`execution.quick_test`) uses the
deterministic findings and skips OCR. Each review is saved once, so a retry does not call the model
again.

## Portfolio prices

Prices come from a fixed local table, not from a market feed. Check them against a current brokerage
statement.

## Outputs

`financial_advisor_report.md` and `customer_report.json` are for the customer. The other JSON files
are the audit record; `final_artifact.json` holds all of it. The finished report is also available
to the job conversation. Input documents and audit JSON are not.

## Safety

The blueprint does not file taxes, trade, move money, pay bills, open accounts or share data. A
person must approve any later action.

Saved instructions in `inputs.payload.supervisor_instructions` can change the emphasis of a review.
They cannot change amounts, formulas or blockers. The limit is 50 items, 1,000 characters each and
16,000 bytes in total.

## Differences from the Python blueprint

- The model gateway does not report token counts to a WIT component, so `llm_usage` counts calls only.
- One agent runs each step. The 17 specialists keep their names in the evidence packet and in the
  model settings.

## Development

Test the rules, then rebuild the component after a change:

```bash
cd wasm && cargo +1.100.0 test
```

```bash
python3 scripts/rebuild_blueprint_wit.py financial_advisor_wasm \
  --sdk ../mirror-neuron-set/mn-sdk --skills ../mirror-neuron-set/mn-skills \
  --target-dir /tmp/financial-wasm --write
```

Run the second command from the repository root. Leave out `--write` to check that the packaged
component still matches its source.
