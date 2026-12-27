# Financial Advisor WASM Spec

## Goal

Review one household's statements, tax records and portfolio in a sandboxed Rust worker, and write a
report for a person to check.

## Inputs

- A local folder of statements, receipts, bills, income records, tax forms, tax-form images with
  answer files, and portfolio JSON.
- Optional tax year, filing status, taxpayer profile, portfolio, benchmark weights and risk policy.
- Customer purpose, objective, horizon, liquidity, risk tolerance, tax objective, required liquid
  reserve, other accounts and sale-tax context. A missing field stays visible and blocks any
  statement about suitability.

## Workflow

`prepare_financial_packet` → `analyze_household_finances` → `prepare_tax_review` →
`analyze_portfolio_risk` → `collect_public_finance_guidance` → `reconcile_advisor_evidence` →
`publish_financial_review_packet`

Each step reads the committed evidence packet of the step before it and commits a new one. A packet
is bound to the configuration it was made with. The compiler owns routing and completion.

## Rules

- Totals, workpapers, risk estimates and blockers are deterministic.
- A model review cannot remove a deterministic finding.
- A model statement with an unsupported figure is left out and counted.
- A normal run fails when no model answers. It never presents fallback text as live advice.
- A saved review is reused on retry. It is rejected if its evidence or configuration changed.
- Identifiers, card numbers and email addresses are masked before a model sees them.
- Publication requires a completed audit.

## Outputs

`bank_statement_extraction.json`, `household_finance_summary.json`, `cash_flow_llm_review.json`,
`tax_review_packet.json`, `tax_form_ocr_capture.json`, `tax_llm_review.json`,
`portfolio_risk_review.json`, `portfolio_llm_review.json`, `customer_report.json`,
`action_ledger.json`, `artifact_quality.json`, `run_health.json`, `financial_advisor_report.md`,
`final_artifact.json` and `result.json`.

## Not included

Filing taxes, trading, moving money, paying bills, opening accounts, and sending reports elsewhere.
