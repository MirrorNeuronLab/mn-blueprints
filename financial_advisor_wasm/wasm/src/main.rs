//! WASI command for every Financial Advisor step. The rules here compute each total; a model only
//! reviews them. Document conversion and the figure check cross pinned WIT skills. The worker holds
//! no host access; Core grants each operation its imports.
mod advice;
mod finance;
mod household;
mod intake;
mod portfolio;
#[allow(dead_code)] // Shared with procurement_manager_wasm, unchanged.
mod py;
mod report;
mod review;
#[allow(dead_code)]
mod store;

use anyhow::{Result, bail, ensure};
use mn_sdk_worker::Invocation;
use py::truthy;
use serde_json::{Value, json};
use std::{path::Path, process::ExitCode};

wit_bindgen::generate!({path: "wit", world: "financial-worker", generate_all});

/// Save one specialist's result in the packet.
fn save(config: &Value, state: &mut Value, step: &str, result: Value) {
    state["model_profiles_used"][step] = review::model_profile(config, step);
    state["workflow"][step] = py::sorted_keys(result);
}

/// The evidence packet without per-run settings that only this step uses.
fn configuration(config: &Value) -> String {
    let mut shared = py::dict(config);
    for key in ["operation", "inputs_payload", "payload_path"] {
        shared.shift_remove(key);
    }
    py::fingerprint(&shared.into())
}

fn prepare(inv: &Invocation) -> Result<Value> {
    const STARTED: &str = "financial/intake-start.json";
    store::beacon(1, "Reading the approved financial documents");
    let config = &inv.config;
    let mut inputs = Value::Object(py::dict(&config["inputs_payload"]));
    for (key, value) in py::dict(inv.step_input()) {
        if truthy(&value) {
            inputs[key] = value;
        }
    }
    let folder = py::or(&inputs["document_folder"], &inputs["input_folder"]).clone();
    ensure!(truthy(&folder), "Financial review requires a staged document folder");
    inputs["document_folder"] = folder;
    if inputs["supervisor_instructions"].is_null() {
        inputs["supervisor_instructions"] = json!([]);
    }
    intake::validate_instructions(&inputs["supervisor_instructions"])?;
    let configured = configuration(config);
    let identity = py::sorted_keys(json!({"request_identity": py::fingerprint(&inputs), "configuration": configured}));
    let started = match store::optional(STARTED)? {
        Some(started) => {
            ensure!(started["identity"] == identity, "Financial intake request changed during capture");
            started
        }
        None => {
            let started = json!({"identity": identity, "created_at": review::now_iso()});
            store::commit(STARTED, "financial_intake_start", &started)?;
            started
        }
    };
    let (watcher, reader) = intake::read_folder(config, &inputs, Path::new("/job/inputs"))?;
    let mut state = json!({
        "configuration": configured, "created_at": started["created_at"],
        "supervisor_instruction_revision": py::fingerprint(&inputs["supervisor_instructions"]), "inputs": py::sorted_keys(inputs),
        "workflow": {}, "actor_findings": {}, "model_profiles_used": {}, "review_text_left_out": {},
    });
    save(config, &mut state, "financial_folder_watcher", watcher);
    save(config, &mut state, "financial_document_reader", reader);
    Ok(state)
}

fn run() -> Result<()> {
    let inv = Invocation::load(Path::new("/job"))?;
    let config = &inv.config;
    let operation = inv.operation()?;
    if operation == "prepare-packet" {
        let state = prepare(&inv)?;
        return finish(operation, &state, json!({}));
    }
    let previous = store::upstream(&inv, "previous")?;
    let mut state = store::read(&previous["state"], "financial_evidence", None)?;
    ensure!(state["configuration"] == configuration(config), "Financial evidence was captured under different configuration");
    let state = &mut state;
    let mut extra = json!({});
    match operation {
        "review-household" => {
            store::beacon(1, "Reviewing household cash flow");
            let documents = household::documents(state);
            let bank = intake::bank_statements(&documents);
            let cash = household::cash_flow(&bank, &documents);
            save(config, state, "bank_statement_extractor", bank);
            save(config, state, "cash_flow_normalizer", cash);
            let review = household::cash_flow_review(config, state)?;
            save(config, state, "cash_flow_llm_analyst", review);
        }
        "review-tax" => {
            store::beacon(1, "Preparing draft tax workpapers");
            let documents = household::documents(state);
            let routed = household::route_tax_documents(&state["inputs"], &documents);
            save(config, state, "tax_document_router", routed);
            save(config, state, "tax_form_ocr_capturer", household::capture_tax_forms(&documents));
            let papers = household::tax_workpapers(config, state)?;
            save(config, state, "tax_workpaper_preparer", papers);
            store::beacon(2, "Reviewing the tax evidence");
            let review = household::tax_review(config, state)?;
            save(config, state, "tax_llm_reviewer", review);
        }
        "review-portfolio" => {
            store::beacon(1, "Estimating portfolio risk");
            let context = portfolio::load(state);
            let market = portfolio::market_data(&context, &state["created_at"]);
            save(config, state, "portfolio_context_loader", context);
            save(config, state, "portfolio_market_data_loader", market);
            let risk = portfolio::risk(config, state)?;
            save(config, state, "portfolio_risk_engine", risk);
            store::beacon(2, "Reviewing the portfolio evidence");
            let review = portfolio::risk_review(config, state)?;
            save(config, state, "portfolio_llm_reviewer", review);
        }
        "collect-guidance" => {
            let guidance = advice::public_guidance(&state["workflow"]);
            save(config, state, "public_finance_researcher", guidance);
        }
        "reconcile-evidence" => {
            store::beacon(1, "Reconciling the financial evidence");
            let reconciled = advice::reconcile(&state["workflow"]);
            save(config, state, "advisor_evidence_reconciler", reconciled);
            let audit = advice::audit(config, state)?;
            save(config, state, "advisor_review_auditor", audit);
        }
        "publish-packet" => {
            store::beacon(1, "Writing the financial report");
            save(config, state, "financial_advice_reporter", json!({"review_only": true}));
            extra = report::publish(config, state, inv.run_id()?)?;
        }
        other => bail!("unknown financial operation: {other}"),
    }
    finish(operation, state, extra)
}

fn finish(operation: &str, state: &Value, mut result: Value) -> Result<()> {
    result["status"] = "completed".into();
    result["state"] = store::commit(&format!("financial/{operation}.json"), "financial_evidence", state)?;
    store::finish(operation, &result)
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("Financial worker failed: {error:#}");
            ExitCode::FAILURE
        }
    }
}
