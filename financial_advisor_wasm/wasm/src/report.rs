//! The action queue, customer report, audit bundle and publication.
use crate::advice::briefs;
use crate::finance::{money, number};
use crate::household::{refs, select, strings};
use crate::mirror_neuron::{motifs::artifact_bundle, run::artifacts, sdk::workflow_context};
use crate::py::{self, Obj, list, text, truthy};
use crate::review::{self, Review, knowledge_reference};
use crate::store;
use anyhow::{Result, ensure};
use serde_json::{Value, json};

const BLUEPRINT_ID: &str = "financial_advisor_wasm";
const PROMPT: &str = include_str!("../../payloads/prompts/financial-advice-reporter.md");
const RECOMMENDED_ACTION: &str = "review_integrated_financial_advisor_packet_before_any_financial_action";
const BOUNDARY: &str = "This is a review-only snapshot. A human must approve any filing, trade, money movement, bill payment, external sharing, or financial decision.";
/// The human policy in workflow.json. A test compares the two.
pub const BLOCKED_ACTIONS: [&str; 10] = [
    "file_tax_return", "submit_tax_form", "treat_ocr_capture_as_filing_ready", "make_trade", "move_money", "pay_bill",
    "open_or_close_account", "submit_financial_recommendation_as_final", "share_regulated_financial_data",
    "contact_financial_institution_without_review",
];
const DELIVERABLES: [&str; 15] = [
    "bank_statement_extraction.json", "household_finance_summary.json", "cash_flow_llm_review.json", "tax_review_packet.json",
    "tax_form_ocr_capture.json", "tax_llm_review.json", "portfolio_risk_review.json", "portfolio_llm_review.json", "customer_report.json",
    "action_ledger.json", "artifact_quality.json", "run_health.json", "financial_advisor_report.md", "final_artifact.json", "result.json",
];

/// What the customer should do next, most urgent first.
fn action_queue(work: &Value) -> Vec<Value> {
    let (cash, portfolio, context) = (&work["cash_flow_normalizer"], &work["portfolio_risk_engine"], &work["portfolio_context_loader"]);
    let action = |priority: &str, what: String, why: String, owner: &str, done: &str, sources: Value| json!({
        "priority": priority, "customer_action": what, "why_it_matters": why, "owner": owner, "completion_condition": done, "source_refs": sources});
    let lines = |field: &str, value: &str| -> Value {
        list(&work["bank_statement_extractor"]["statements"]).iter().flat_map(|s| list(&s["transactions"])).filter(|t| t[field] == value)
            .map(|t| format!("{}#line-{}", text(&t["source_ref"]), text(&t["line_no"]))).collect::<Vec<_>>().into()
    };
    let mut actions = vec![];
    let incomplete = &work["tax_form_ocr_capturer"]["incomplete_sources"];
    if truthy(incomplete) {
        actions.push(action("Critical", "Provide or verify substantive fields for the identified Schedule E forms.".into(),
            "The draft tax income total may be incomplete because form amounts were not captured.".into(), "Customer and qualified tax reviewer",
            "All expected Schedule E income or loss fields are extracted and reconciled to the source images.", incomplete.clone()));
    }
    let missing = strings(&work["tax_document_router"]["missing_recommended_forms"]);
    if !missing.is_empty() {
        actions.push(action("Critical", format!("Provide or verify the expected tax documents: {}.", missing.join(", ")),
            "The tax packet cannot establish document completeness when expected source forms are absent.".into(), "Customer and qualified tax reviewer",
            "Expected forms are present, classified, and reconciled to the tax-year profile.", json!(["workflow_input:tax_documents"])));
    }
    if truthy(&portfolio["holdings"]) {
        let sources: Vec<String> = strings(&context["portfolio_source_refs"]).into_iter().chain(strings(&work["portfolio_market_data_loader"]["source_refs"])).collect();
        actions.push(action("High", "Confirm holdings, cash, and current prices against a current brokerage statement.".into(),
            "The portfolio values currently use test or fixture prices and may not represent current balances.".into(), "Customer or advisor reviewer",
            "Holdings and as-of prices agree with a current brokerage statement.", json!(sources)));
    }
    if truthy(&context["customer_profile_status"]["missing_fields"]) {
        actions.push(action("High", "Complete the goals and risk questionnaire before considering an allocation change.".into(),
            "Allocation appropriateness cannot be assessed without purpose, time horizon, liquidity needs, risk tolerance, and tax context.".into(),
            "Customer with advisor review", "Investment objective, horizon, liquidity, risk tolerance, tax objective, and other-account coverage are recorded.",
            json!(["workflow_input:customer_profile"])));
    }
    if truthy(&cash["pending_classification_total"]) {
        actions.push(action("Medium", format!("Identify the {} card payment or transfer.", money(&cash["pending_classification_total"])),
            "It may be a transfer or credit-card balance payment rather than new household spending.".into(), "Customer",
            "The transaction type is confirmed and the cash-flow summary is updated without double counting.",
            lines("classification_status", "pending_customer_confirmation")));
    }
    let fees = &cash["fee_review"];
    if truthy(&fees["fee_total"]) {
        actions.push(action("Low", format!("Review the {} service fee and whether it recurs.", money(&fees["fee_total"])),
            format!("If it recurs monthly, the annual cost would be approximately {}; waiver terms were not supplied.", money(&fees["annual_cost_if_monthly"])),
            "Customer", "Fee recurrence and any applicable waiver condition are confirmed from account terms.", lines("direction", "fee")));
    }
    actions
}

fn readiness(cash: &Value, capture: &Value, portfolio: &Value) -> Value {
    let covered = truthy(&cash["statement_periods"]) && truthy(&cash["statement_count"]);
    let tax_low = truthy(&capture["incomplete_sources"]);
    let suitable = portfolio["suitability_assessment"]["status"] == "complete";
    let fixture = truthy(&portfolio["warnings"]);
    let status = |low: bool| if low { "low" } else { "moderate" };
    json!({
        "cash_flow": {"status": status(!covered), "label": if truthy(&cash["pending_classification_total"]) {
            "Moderate — arithmetic reconciles, but one transaction still needs classification and the account history is limited."
        } else {
            "Moderate — arithmetic reconciles for the supplied statement, but broader account coverage is not established."
        }},
        "tax": {"status": status(tax_low), "label": if tax_low {
            "Low — tax-form images were identified, but substantive Schedule E fields were not captured."
        } else {
            "Moderate — supplied tax fields were captured, but human reconciliation is still required."
        }},
        "portfolio": {"status": status(fixture || !suitable), "label": match (suitable, fixture) {
            (false, _) => "Low — customer objectives are incomplete, so suitability is not assessable.",
            (true, true) => "Low — customer objectives were supplied, but holdings use fixture prices and must be refreshed before advisor review.",
            _ => "Moderate — holdings and customer profile were supplied, but this remains a review-only risk estimate.",
        }},
    })
}

fn customer_report(packet: &Value) -> Value {
    let (cash, tax, capture, portfolio) = (&packet["household_finance_summary"], &packet["tax_review_packet"], &packet["tax_form_ocr_capture"], &packet["portfolio_risk_review"]);
    let ready = &packet["customer_readiness"];
    json!({
        "title": "Your preliminary financial snapshot", "status": "review_required",
        "summary": "This snapshot organizes the supplied documents, but it is not ready to support filing, trading, or other financial action.",
        "data_coverage": {
            "bank_statements": packet["bank_statement_extraction"]["statement_count"], "tax_form_images": capture["tax_form_count"],
            "portfolio_holdings": list(&portfolio["holdings"]).len(), "account_coverage": cash["account_coverage"], "statement_periods": cash["statement_periods"],
        },
        "cash_flow": {
            "status": ready["cash_flow"], "deposits": cash["income_total"], "confirmed_spending_and_fees": cash["confirmed_spending_and_fees_total"],
            "transfer_or_card_payment_pending": cash["pending_classification_total"], "preliminary_net_cash_flow": cash["preliminary_net_cash_flow"],
            "closing_balance": cash["closing_balance"], "fee_review": cash["fee_review"],
        },
        "tax": {
            "status": ready["tax"], "draft_income_total": tax["workpapers"]["draft_income_total"],
            "included_source_refs": tax["workpapers"]["included_source_refs"], "unextracted_form_sources": capture["incomplete_sources"],
            "message": "The draft income total excludes any amounts on forms whose substantive fields were not extracted.",
        },
        "portfolio": {
            "status": ready["portfolio"], "total_value": portfolio["total_value"], "cash_weight_pct": portfolio["cash_weight_pct"],
            "largest_position": portfolio["largest_position"], "suitability": portfolio["suitability_assessment"],
            "risk_methodology": select(&portfolio["risk_methodology"], &["estimated_adverse_day_loss", "estimated_cvar_loss", "holding_period", "confidence_level"]),
        },
        "top_actions": packet["action_queue"], "review_boundary": BOUNDARY, "source_refs": packet["source_refs"],
    })
}

fn final_artifact(state: &Value, run_id: &str) -> Value {
    let work = &state["workflow"];
    let step = |name: &str| work[name].clone();
    let (cash, tax, capture, portfolio) = (&work["cash_flow_normalizer"], &work["tax_workpaper_preparer"], &work["tax_form_ocr_capturer"], &work["portfolio_risk_engine"]);
    let (reader, auditor, reconciled, research) = (&work["financial_document_reader"], &work["advisor_review_auditor"], &work["advisor_evidence_reconciler"], &work["public_finance_researcher"]);
    let actions = action_queue(work);
    let period = list(&cash["statement_periods"]).iter().map(|p| py::text_or_empty(&p["label"])).find(|l| !l.is_empty()).unwrap_or("unknown statement period".into());
    let summary = [
        format!("Bank/cash-flow review for {period} detected preliminary net cash flow of {}.", money(&cash["net_cash_flow"])),
        format!("Draft tax workpapers show included-source income of {}.", money(&tax["workpapers"]["draft_income_total"])),
        format!("Tax form intake identified {} form image/answer packet(s), with {} source(s) still lacking substantive fields.",
                text(&capture["tax_form_count"]), list(&capture["incomplete_sources"]).len()),
        format!("Portfolio risk review estimated total value at {} with largest position weight {}%.",
                money(&portfolio["total_value"]), text(&portfolio["largest_position_weight_pct"])),
    ];
    let sources = [reader, &work["portfolio_market_data_loader"], research, &work["cash_flow_llm_analyst"], &work["tax_llm_reviewer"], &work["portfolio_llm_reviewer"]];
    let mut packet = json!({
        "type": "financial_advisor_report", "blueprint_id": BLUEPRINT_ID, "run_id": run_id, "generated_at": state["created_at"],
        "executive_summary": summary.join(" "), "recommended_action": RECOMMENDED_ACTION,
        "confidence": py::round2(number(&auditor["quality_score"]).clamp(0.45, 0.86)), "evidence": reconciled["evidence"],
        "next_steps": actions.iter().map(|a| a["customer_action"].clone()).collect::<Vec<_>>(), "action_queue": actions,
        "customer_readiness": readiness(cash, capture, portfolio),
        "source_refs": refs(sources.into_iter().flat_map(|s| strings(&s["source_refs"]))),
        "research_summary": select(research, &["topics", "warnings"]), "research_sources": research["sources"],
        "research_warnings": refs(strings(&reconciled["warnings"]).into_iter().chain(strings(&auditor["warnings"]))),
        "knowledge_grounding": knowledge_reference(),
        "document_ingestion": select(reader, &["document_count", "kind_counts", "ocr", "ocr_required_count", "ocr_required_sources"]),
        "bank_statement_extraction": step("bank_statement_extractor"), "household_finance_summary": cash, "tax_review_packet": tax,
        "llm_analysis": {"cash_flow": step("cash_flow_llm_analyst"), "tax": step("tax_llm_reviewer"), "portfolio": step("portfolio_llm_reviewer"), "review_only": true},
        "tax_form_ocr_capture": capture, "portfolio_risk_review": portfolio, "auditor_review": auditor,
        "model_profiles_used": state["model_profiles_used"], "llm_usage": state["llm_usage"], "review_text_left_out": state["review_text_left_out"],
        "review_only": true, "blocked_actions": BLOCKED_ACTIONS, "review_status": "review_required",
    });
    packet["customer_report"] = customer_report(&packet);
    packet
}

fn markdown(packet: &Value) -> String {
    let customer = &packet["customer_report"];
    let (cash, tax, portfolio, coverage) = (&customer["cash_flow"], &customer["tax"], &customer["portfolio"], &customer["data_coverage"]);
    let shown = |value: &Value, otherwise: &str| if truthy(value) { text(value) } else { otherwise.into() };
    let count = |key: &str| if coverage[key].is_null() { "0".into() } else { text(&coverage[key]) };
    let joined = |items: Vec<String>, otherwise: &str| if items.is_empty() { otherwise.into() } else { items.join(", ") };
    let label = |lane: &str, otherwise: &str| shown(&packet["customer_readiness"][lane]["label"], otherwise);
    let periods = list(&coverage["statement_periods"]).iter().map(|p| py::text_or_empty(&p["label"])).filter(|l| !l.is_empty()).collect();
    let mut lines: Vec<String> = vec![
        "# Your Preliminary Financial Snapshot".into(), "".into(), shown(&customer["summary"], "This snapshot is review-only."), "".into(),
        "## What We Reviewed".into(), "".into(),
        format!("- Bank statements: {}", count("bank_statements")),
        format!("- Statement period: {}", joined(periods, "not provided")),
        format!("- Account coverage: {}", shown(&coverage["account_coverage"], "unknown")),
        format!("- Tax-form images: {}", count("tax_form_images")),
        format!("- Portfolio holdings: {}", count("portfolio_holdings")), "".into(),
        "## Cash Flow — Needs Transaction Confirmation".into(), "".into(),
        label("cash_flow", "Arithmetic reflects the supplied statement only."), "".into(),
        format!("- Deposits: {}", money(&cash["deposits"])),
        format!("- Confirmed spending and fees: {}", money(&cash["confirmed_spending_and_fees"])),
        format!("- Transfer or card payment pending classification: {}", money(&cash["transfer_or_card_payment_pending"])),
        format!("- Preliminary {} cash flow: {}", if number(&cash["preliminary_net_cash_flow"]) < 0.0 { "negative" } else { "positive" }, money(&cash["preliminary_net_cash_flow"])),
        format!("- Closing balance: {}", money(&cash["closing_balance"])), "".into(),
        "A card payment may be a transfer or a credit-card balance payment. Confirm its type before treating it as household spending.".into(),
    ];
    let fees = &cash["fee_review"];
    if truthy(&fees["fee_total"]) {
        lines.extend(["".into(), format!("A {} service fee was detected. If it recurs monthly, the annual cost would be approximately {}. Waiver terms were not supplied.",
                                         money(&fees["fee_total"]), money(&fees["annual_cost_if_monthly"]))]);
    }
    let largest = &portfolio["largest_position"];
    lines.extend([
        "".into(), "## Tax Preparation — Not Ready".into(), "".into(), label("tax", "Tax evidence remains review-required."), "".into(),
        format!("- Draft income from extracted W-2, 1099-INT, and 1099-R fields: {}", money(&tax["draft_income_total"])),
        format!("- Forms with no substantive fields extracted: {}", joined(strings(&tax["unextracted_form_sources"]), "none")), "".into(),
        "The draft income total excludes any amounts on forms whose substantive fields were not extracted. Do not use it for filing or tax-liability decisions until those forms are extracted and reconciled.".into(),
        "".into(), "## Investments — Suitability Not Yet Assessable".into(), "".into(),
        label("portfolio", "Portfolio context remains review-required."), "".into(),
        format!("- Supplied portfolio value: {}", money(&portfolio["total_value"])),
        format!("- Cash allocation: {}%", text(&portfolio["cash_weight_pct"])),
        format!("- Largest position: {} at {}%", shown(&largest["symbol"], "not provided"), shown(&largest["weight_pct"], "unknown")), "".into(),
    ]);
    if largest["symbol"] == "SPY" {
        lines.push("SPY is a diversified S&P 500 ETF, not a single company. A large allocation to one ETF can still create substantial dependence on U.S. large-cap equities.".into());
    }
    lines.extend([
        format!("The model's one-day adverse scenario is approximately {}; this is a review estimate based on supplied test prices, not a forecast or trade signal.",
                money(&portfolio["risk_methodology"]["estimated_adverse_day_loss"])), "".into(),
        "No customer-specific allocation judgment is provided until purpose, time horizon, liquidity needs, risk tolerance, tax objectives, and other-account coverage are confirmed.".into(),
        "".into(), "## Priority Actions".into(), "".into(),
    ]);
    lines.extend(list(&customer["top_actions"]).iter().map(|a| format!("- **{}** — {} Why: {} Completion: {}",
        text(&a["priority"]), text(&a["customer_action"]), text(&a["why_it_matters"]), text(&a["completion_condition"]))));
    lines.extend(["".into(), "## Review Boundary".into(), "".into(),
                  shown(&customer["review_boundary"], "Review-only; human approval is required before downstream financial action."), "".into()]);
    let left_out: u64 = py::dict(&packet["review_text_left_out"]).values().filter_map(Value::as_u64).sum();
    if left_out > 0 {
        lines.extend([format!("{left_out} review statement{} left out because the model stated figures that are not in the supplied evidence.",
                              if left_out > 1 { "s were" } else { " was" }), "".into()]);
    }
    lines.push("Source references are retained in the audit packet for the customer or advisor to inspect.".into());
    lines.join("\n") + "\n"
}

fn bundle(committed: Option<&Obj>) -> Result<Value> {
    let declared = DELIVERABLES.map(|id| json!({"id": id, "required": true}));
    let committed = committed.map(|files| files.keys().collect::<Vec<_>>());
    store::call(artifact_bundle::decide, &json!({"declared": declared, "committed": committed}))
}

/// Offer the finished customer report to the job conversation. Documents and audit JSON stay out of it.
fn index_report(run_id: &str, report: &str) -> Result<Value> {
    let name = format!("outputs/{}/financial_advisor_report.md", py::sha256(run_id));
    let reference = store::write_text(&format!("context_sources/{name}"), "output_source_markdown", report)?;
    store::call(workflow_context::index_document, &json!({"documents": [{"name": name, "content_ref": reference}]}))
}

pub fn publish(config: &Value, state: &mut Value, run_id: &str) -> Result<Value> {
    let work = state["workflow"].clone();
    let audit = &work["advisor_review_auditor"];
    ensure!(audit["review_required"] == true, "Financial publication requires a completed review audit");
    let finding = review::ask(config, state, Review {
        step: "financial_advice_reporter", summary: "Integrated financial advisor report written for human review.", prompt: PROMPT,
        context: json!({
            "completed_review_lanes": ["cash_flow", "portfolio", "tax"], "llm_reviews": briefs(&work, 180, 2),
            "auditor_review": {"issues": list(&audit["issues"]).iter().take(4).collect::<Vec<_>>(), "review_required": true,
                               "summary": py::cut(&py::text_or_empty(&audit["actor_finding"]["summary"]), 180)},
            "review_constraints": ["Do not change deterministic extraction or calculation fields.", "Include LLM analysis as review notes only.",
                                   "Keep filing, trading, money movement, bill payment, and external sharing blocked until human approval."],
        }),
        fallback: json!({}),
    })?;
    state["actor_findings"]["financial_advice_reporter"] = finding;
    bundle(None)?;
    let mut packet = final_artifact(state, run_id);
    packet["output_files"] = json!(DELIVERABLES);
    let filled = |value: &Value, keys: &[&str]| keys.iter().all(|k| truthy(&value[*k]));
    let usage = &packet["llm_usage"];
    let warnings = &packet["research_warnings"];
    let documents = [
        packet["bank_statement_extraction"].clone(), packet["household_finance_summary"].clone(), packet["llm_analysis"]["cash_flow"].clone(),
        packet["tax_review_packet"].clone(), packet["tax_form_ocr_capture"].clone(), packet["llm_analysis"]["tax"].clone(),
        packet["portfolio_risk_review"].clone(), packet["llm_analysis"]["portfolio"].clone(), packet["customer_report"].clone(),
        json!({"review_only": true, "blocked_actions": BLOCKED_ACTIONS, "recommended_action": RECOMMENDED_ACTION}),
        json!({"confidence": packet["confidence"], "audit_confidence": packet["confidence"], "customer_status": packet["review_status"], "warnings": warnings,
               "required_fields_present": filled(&packet, &["type", "executive_summary", "recommended_action", "evidence", "next_steps", "llm_analysis", "customer_report", "action_queue"]),
               "customer_report_fields_present": filled(&packet["customer_report"], &["title", "status", "summary", "data_coverage", "top_actions", "review_boundary"])}),
        json!({"status": "completed", "warnings_count": list(warnings).len(), "llm_provider": usage["provider"], "llm_model": usage["model"],
               "llm_calls": usage["calls"], "llm_usage": usage}),
    ];
    let mut files = Obj::new();
    let mut save = |name: &str, kind: &str, body: &str| -> Result<()> {
        files.insert(name.into(), store::write_text(name, kind, body)?);
        Ok(())
    };
    for (name, value) in DELIVERABLES.iter().zip(&documents) {
        save(name, "json", &py::dumps(value, py::PUBLISHED))?;
    }
    let report = markdown(&packet);
    save("financial_advisor_report.md", "markdown", &report)?;
    save("final_artifact.json", "json", &py::dumps(&packet, py::PUBLISHED))?;
    save("result.json", "json", &py::dumps(&json!({"blueprint_id": BLUEPRINT_ID, "run_id": run_id, "review_only": true, "final_artifact": packet}), py::PUBLISHED))?;
    let indexed = index_report(run_id, &report);
    bundle(Some(&files))?;
    artifacts::publish(&Value::Object(files.clone()).to_string()).map_err(anyhow::Error::msg)?;
    if let Err(error) = indexed {
        eprintln!("Financial report was not indexed: {error:#}");
        store::beacon(2, "The financial packet was saved. The report is not available as a conversation source.");
    }
    Ok(json!({"review_only": true, "artifacts": files}))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blocked_actions_match_the_workflow_policy() {
        let workflow: Value = serde_json::from_str(include_str!("../../workflow.json")).unwrap();
        assert_eq!(workflow["policy"]["human"]["blocked_actions"], json!(BLOCKED_ACTIONS));
        let manifest: Value = serde_json::from_str(include_str!("../../manifest.json")).unwrap();
        assert_eq!(manifest["id"], BLUEPRINT_ID);
    }

    #[test]
    fn the_report_tells_the_reader_what_was_left_out() {
        let shown = |count: u64| markdown(&json!({"review_text_left_out": {"tax_llm_reviewer": count}}));
        assert!(shown(2).contains("2 review statements were left out") && shown(1).contains("1 review statement was left out"));
        assert!(!shown(0).contains("left out"));
        assert!(!shown(0).contains("SPY"));
    }

    #[test]
    fn urgent_actions_come_first() {
        let work = json!({"tax_document_router": {"missing_recommended_forms": ["W-2"]},
            "cash_flow_normalizer": {"pending_classification_total": 600.0, "fee_review": {"fee_total": 12.0, "annual_cost_if_monthly": 144.0}},
            "bank_statement_extractor": {"statements": [{"transactions": [{"source_ref": "b.txt", "line_no": 11, "direction": "fee"}]}]}});
        let queue = action_queue(&work);
        assert_eq!(queue.iter().map(|a| text(&a["priority"])).collect::<Vec<_>>(), ["Critical", "Medium", "Low"]);
        assert_eq!(queue[2]["source_refs"], json!(["b.txt#line-11"]));
    }
}
