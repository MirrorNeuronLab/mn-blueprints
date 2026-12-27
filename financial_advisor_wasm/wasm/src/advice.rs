//! Public guidance, evidence reconciliation and the review audit.
use crate::household::{select, strings};
use crate::py::{self, list, text, truthy};
use crate::review::{self, Review};
use anyhow::Result;
use serde_json::{Value, json};
use std::collections::BTreeSet;

const AUDIT_PROMPT: &str = include_str!("../../payloads/prompts/advisor-review-auditor.md");
pub const REVIEWS: [(&str, &str); 3] =
    [("cash_flow", "cash_flow_llm_analyst"), ("tax", "tax_llm_reviewer"), ("portfolio", "portfolio_llm_reviewer")];

/// Official pages for the reader, chosen by generic topic. Nothing private leaves the run.
pub fn public_guidance(work: &Value) -> Value {
    let sources = json!([
        {"title": "Consumer.gov managing your money", "url": "https://consumer.gov/managing-your-money", "topic": "budget and cash-flow review"},
        {"title": "Consumer Financial Protection Bureau bank accounts", "url": "https://www.consumerfinance.gov/consumer-tools/bank-accounts/",
         "topic": "bank statements, fees, and account review"},
        {"title": "IRS records you should keep", "url": "https://www.irs.gov/businesses/small-businesses-self-employed/recordkeeping",
         "topic": "tax record organization"},
        {"title": "Investor.gov risk tolerance",
         "url": "https://www.investor.gov/introduction-investing/general-resources/news-alerts/alerts-bulletins/investor-bulletins/assessing-risk",
         "topic": "portfolio risk education"},
    ]);
    let (cash, tax, portfolio) = (&work["cash_flow_llm_analyst"], &work["tax_llm_reviewer"], &work["portfolio_llm_reviewer"]);
    let mut topics = vec!["budget and cash-flow review", "bank account fee review"];
    topics.extend([
        (truthy(&cash["risk_flags"]) || truthy(&cash["review_questions"]), "cash-flow evidence gaps and review questions"),
        (truthy(&work["tax_workpaper_preparer"]["manager_review"]["blockers"]), "tax records and missing form review"),
        (truthy(&tax["evidence_gaps"]), "tax evidence gap review"),
        (truthy(&work["tax_form_ocr_capturer"]["tax_form_count"]), "tax form OCR field validation review"),
        (truthy(&work["portfolio_risk_engine"]["policy_violations"]), "portfolio concentration and risk tolerance review"),
        (truthy(&portfolio["evidence_gaps"]), "portfolio market evidence verification"),
    ].into_iter().filter_map(|(open, topic)| open.then_some(topic)));
    let flags: BTreeSet<String> = [cash, tax, portfolio].into_iter()
        .flat_map(|r| strings(&r["risk_flags"]).into_iter().chain(strings(&r["evidence_gaps"]))).collect();
    json!({
        "topics": topics, "source_refs": list(&sources).iter().map(|s| s["url"].clone()).collect::<Vec<_>>(), "sources": sources,
        "warnings": ["public_research_uses_generic_topics_only", "source_summaries_are_for_review_context_not_personalized_action"],
        "cash_flow_flags": strings(&work["cash_flow_normalizer"]["risk_flags"]), "llm_review_flags": flags,
    })
}

pub fn reconcile(work: &Value) -> Value {
    let mut warnings: Vec<String> = vec![];
    for step in ["financial_document_reader", "bank_statement_extractor", "cash_flow_normalizer", "cash_flow_llm_analyst", "tax_document_router",
                 "tax_form_ocr_capturer", "tax_workpaper_preparer", "tax_llm_reviewer", "portfolio_context_loader", "portfolio_market_data_loader",
                 "portfolio_risk_engine", "portfolio_llm_reviewer", "public_finance_researcher"] {
        for field in ["warnings", "risk_flags", "evidence_gaps", "screening_threshold_flags"] {
            warnings.extend(strings(&work[step][field]));
        }
    }
    if truthy(&work["portfolio_context_loader"]["customer_profile_status"]["missing_fields"]) {
        warnings.push("customer_investment_profile_incomplete".into());
    }
    let missing: Vec<&String> = warnings.iter()
        .filter(|w| w.starts_with("no_") || ["missing", "incomplete", "not_extracted"].iter().any(|n| w.contains(n))).collect();
    let row = |domain: &str, summary: Value, sources: Value| json!({"domain": domain, "summary": summary, "source_refs": sources});
    let counted = |step: &str, field: &str, label: &str| json!(format!("{} {label}", text(&work[step][field])));
    let named = |rows: &Value| Value::from(list(rows).iter().map(|r| r["source_ref"].clone()).collect::<Vec<_>>());
    let review = |domain: &str, step: &str| row(domain, work[step]["summary"].clone(), work[step]["source_refs"].clone());
    let routed: Vec<Value> = py::dict(&work["tax_document_router"]["groups"]).into_values().flat_map(|rows| list(&named(&rows)).to_vec()).collect();
    let evidence = [
        row("bank_statement", counted("bank_statement_extractor", "statement_count", "bank statement(s) extracted."), named(&work["bank_statement_extractor"]["statements"])),
        row("cash_flow", work["cash_flow_normalizer"]["summary"].clone(), work["financial_document_reader"]["source_refs"].clone()),
        review("cash_flow_llm_review", "cash_flow_llm_analyst"),
        row("tax", counted("tax_document_router", "tax_document_count", "tax document(s) routed."), routed.into()),
        row("tax_form_ocr_capture", counted("tax_form_ocr_capturer", "tax_form_count", "tax form image/answer packet(s) captured for review."), named(&work["tax_form_ocr_capturer"]["forms"])),
        review("tax_llm_review", "tax_llm_reviewer"),
        row("portfolio", counted("portfolio_context_loader", "holding_count", "holding(s) reviewed."), work["portfolio_market_data_loader"]["source_refs"].clone()),
        review("portfolio_llm_review", "portfolio_llm_reviewer"),
    ];
    json!({"evidence": evidence, "contradictions": [], "missing_evidence": missing, "warnings": warnings.iter().collect::<BTreeSet<_>>()})
}

/// The start of each review, for a reviewer that reads several.
pub fn briefs(work: &Value, chars: usize, sources: usize) -> Value {
    let start = |value: &Value, n: usize| Value::from(list(value).iter().take(n).cloned().collect::<Vec<_>>());
    REVIEWS.iter().map(|(lane, step)| {
        let review = &work[*step];
        (lane.to_string(), json!({"summary": py::cut(&py::text_or_empty(&review["summary"]), chars), "evidence_gaps": start(&review["evidence_gaps"], 2),
                                  "risk_flags": start(&review["risk_flags"], 2), "source_refs": start(&review["source_refs"], sources)}))
    }).collect::<py::Obj>().into()
}

fn audit_issues(work: &Value) -> Vec<&'static str> {
    let capture = &work["tax_form_ocr_capturer"];
    let open = |field: &str| REVIEWS.iter().any(|(_, step)| truthy(&work[*step][field]));
    [
        (truthy(&work["advisor_evidence_reconciler"]["missing_evidence"]), "missing_evidence_requires_review"),
        (truthy(&work["tax_workpaper_preparer"]["manager_review"]["blockers"]), "tax_manager_review_blockers_present"),
        (truthy(&capture["review_required_sources"]), "tax_form_ocr_capture_review_required"),
        (truthy(&capture["incomplete_sources"]), "tax_substantive_fields_missing"),
        (truthy(&work["portfolio_risk_engine"]["policy_violations"]), "portfolio_policy_violations_present"),
        (truthy(&work["portfolio_context_loader"]["customer_profile_status"]["missing_fields"]), "portfolio_suitability_not_assessable"),
        (open("evidence_gaps"), "llm_review_evidence_gaps_present"),
        (open("risk_flags"), "llm_review_risk_flags_present"),
    ].into_iter().filter_map(|(found, issue)| found.then_some(issue)).collect()
}

pub fn audit(config: &Value, state: &mut Value) -> Result<Value> {
    let work = state["workflow"].clone();
    let reconciled = &work["advisor_evidence_reconciler"];
    let issues = audit_issues(&work);
    let evidence: Vec<Value> = list(&reconciled["evidence"]).iter().map(|row| {
        let mut brief = select(row, &["domain"]);
        brief["summary"] = py::cut(&py::text_or_empty(&row["summary"]), 120).into();
        brief["source_refs"] = list(&row["source_refs"]).iter().take(2).cloned().collect::<Vec<_>>().into();
        brief
    }).collect();
    let finding = review::ask(config, state, Review {
        step: "advisor_review_auditor", summary: "Advisor packet audited for evidence, math, and blocked action boundaries.", prompt: AUDIT_PROMPT,
        context: json!({
            "issues": issues, "blocked_actions": crate::report::BLOCKED_ACTIONS, "llm_reviews": briefs(&work, 240, 3), "reconciled_evidence": evidence,
            "missing_evidence": list(&reconciled["missing_evidence"]).iter().take(4).collect::<Vec<_>>(),
            "review_constraints": ["Confirm LLM reviews did not alter deterministic math.", "Confirm blocked actions remain blocked.",
                                   "Only add human-review blockers and caveats."],
        }),
        fallback: json!({}),
    })?;
    Ok(json!({"quality_score": (0.9 - 0.08 * issues.len() as f64).max(0.35), "issues": issues, "review_required": true, "actor_finding": finding,
              "blocked_actions_confirmed": crate::report::BLOCKED_ACTIONS, "warnings": ["human_review_required_before_downstream_action"]}))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_evidence_reaches_the_audit() {
        let mut work = json!({"bank_statement_extractor": {"statement_count": 0, "warnings": ["no_bank_statement_detected"]},
                              "tax_llm_reviewer": {"evidence_gaps": ["W-2 missing"]}});
        let reconciled = reconcile(&work);
        assert_eq!(reconciled["missing_evidence"], json!(["no_bank_statement_detected", "W-2 missing"]));
        assert_eq!(reconciled["evidence"][0]["summary"], "0 bank statement(s) extracted.");
        work["advisor_evidence_reconciler"] = reconciled;
        assert_eq!(audit_issues(&work), ["missing_evidence_requires_review", "llm_review_evidence_gaps_present"]);
        assert_eq!(public_guidance(&work)["topics"], json!(["budget and cash-flow review", "bank account fee review", "tax evidence gap review"]));
    }
}
