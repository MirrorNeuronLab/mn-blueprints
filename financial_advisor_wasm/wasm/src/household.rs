//! Household cash flow and draft tax workpapers.
use crate::finance::{self, money, number};
use crate::py::{self, Obj, list, text, truthy};
use crate::review::{self, Findings, Review};
use anyhow::Result;
use serde_json::{Value, json};
use std::collections::BTreeSet;

const CASH_PROMPT: &str = include_str!("../../payloads/prompts/cash-flow-llm-review.md");
const TAX_PROMPT: &str = include_str!("../../payloads/prompts/tax-llm-review.md");

pub fn documents(state: &Value) -> Vec<Value> {
    list(&state["workflow"]["financial_document_reader"]["documents"]).to_vec()
}

fn kind_in(document: &Value, kinds: &[&str]) -> bool {
    document["kind"].as_str().is_some_and(|k| kinds.contains(&k))
}

/// An object with only these keys.
pub fn select(value: &Value, keys: &[&str]) -> Value {
    keys.iter().map(|k| (k.to_string(), value[*k].clone())).collect::<Obj>().into()
}

pub fn strings(value: &Value) -> Vec<String> {
    list(value).iter().map(text).collect()
}

/// Unique, sorted and not empty.
pub fn refs(values: impl IntoIterator<Item = String>) -> Vec<String> {
    values.into_iter().filter(|s| !s.is_empty()).collect::<BTreeSet<_>>().into_iter().collect()
}

pub fn cash_flow(bank: &Value, documents: &[Value]) -> Value {
    let totals = &bank["totals"];
    let (income, fees) = (number(&totals["deposits"]), number(&totals["fees"]));
    let expenses = number(&totals["withdrawals"]) + fees;
    let pending = number(&bank["pending_classification_total"]);
    let income_documents = documents.iter().filter(|d| kind_in(d, &["income_document", "w2", "1099_int", "1099_r"])).count();
    let flags: Vec<&str> = [
        (income <= 0.0 && income_documents > 0, "income_documents_present_but_no_bank_deposits_detected"),
        (fees > 0.0, "bank_fees_detected_for_review"),
        (expenses > income && income > 0.0, "expenses_exceed_detected_income"),
        (pending != 0.0, "card_payment_or_transfer_requires_customer_classification"),
    ].into_iter().filter_map(|(raised, flag)| raised.then_some(flag)).collect();
    let mut result = select(bank, &["statement_count", "statement_periods", "account_names", "account_coverage", "fee_review", "closing_balance"]);
    for (key, value) in py::dict(&json!({
        "income_total": income, "expense_total": expenses, "fee_total": fees,
        "net_cash_flow": income - expenses, "preliminary_net_cash_flow": income - expenses,
        "confirmed_spending_and_fees_total": py::round2((expenses - pending).max(0.0)),
        "pending_classification_total": py::round2(pending), "income_document_count": income_documents, "risk_flags": flags,
        "summary": format!("Detected {} income-like deposits and {} expenses/fees.", money(&json!(income)), money(&json!(expenses))),
    })) {
        result[key] = value;
    }
    result
}

pub fn cash_flow_review(config: &Value, state: &mut Value) -> Result<Value> {
    let work = state["workflow"].clone();
    let (cash, bank, docs) = (&work["cash_flow_normalizer"], &work["bank_statement_extractor"], &work["financial_document_reader"]);
    let income = number(&cash["income_total"]);
    let rows = list(&bank["statements"]).iter().flat_map(|s| list(&s["transactions"]));
    let gaps = [
        (!truthy(&bank["statement_count"]), "No bank statements were available for cash-flow validation."),
        (income <= 0.0, "No income-like deposits were detected in statement evidence."),
        (truthy(&cash["income_document_count"]) && income <= 0.0, "Income documents exist but did not reconcile to detected deposits."),
        (!truthy(&cash["statement_periods"]), "Statement dates were not available, so the cash-flow period is unknown."),
        (cash["account_coverage"] != "one_statement_and_one_account", "Account coverage is incomplete or spans more than one statement scope."),
        (truthy(&cash["pending_classification_total"]), "A card payment or transfer is included in withdrawals but not confirmed as household spending."),
    ];
    let mut bank_context = select(bank, &["statement_count", "totals", "opening_balance", "closing_balance", "net_cash_flow"]);
    bank_context["transaction_count"] = rows.clone().count().into();
    let context = json!({
        "cash_flow_normalizer": cash, "bank_statement_extractor": bank_context,
        "document_reader": select(docs, &["document_count", "kind_counts", "warnings"]),
        "review_constraints": ["Do not alter deterministic income, expense, fee, or net cash-flow totals.",
                               "Only identify review gaps, risks, and human follow-up questions."],
    });
    let found = Findings {
        key_findings: vec![
            format!("Detected {} income-like deposits and {} expenses/fees.", money(&cash["income_total"]), money(&cash["expense_total"])),
            format!("Net cash flow is {} based on deterministic statement parsing.", money(&cash["net_cash_flow"])),
            format!("{} remains transfer or card-payment classification pending.", money(&cash["pending_classification_total"])),
        ],
        review_questions: &["Do statement totals match the source bank statement pages?",
                            "Are any recurring withdrawals, fees, bills, or transfers missing from the parsed evidence?"],
        evidence_gaps: gaps.into_iter().filter_map(|(open, gap)| open.then(|| gap.to_owned())).collect(),
        risk_flags: strings(&cash["risk_flags"]),
        next_steps: &["Compare parsed deposits, withdrawals, and fees against source statements.",
                      "Confirm whether flagged cash-flow items require human budgeting or records review."],
        source_refs: refs(rows.map(|r| text(&r["source_ref"])).chain(strings(&docs["source_refs"]))),
    };
    review::artifact(config, state, "cash_flow_llm_analyst",
        "Cash-flow LLM analyst reviewed deterministic cash-flow totals for gaps, recurring-risk signals, and human questions.",
        CASH_PROMPT, context, found)
}

pub fn route_tax_documents(inputs: &Value, documents: &[Value]) -> Value {
    let mut groups = Obj::new();
    let mut count = 0;
    for document in documents.iter().filter(|d| kind_in(d, &["w2", "1099_int", "1099_r", "investment_tax_document", "tax_form_image", "tax_form_answer_file"])) {
        count += 1;
        let row = json!({"source_ref": document["source_ref"], "kind": document["kind"], "text_preview": py::cut(&text(&document["text"]), 500)});
        groups.entry(text(&document["kind"])).or_insert(json!([])).as_array_mut().expect("group").push(row);
    }
    let mut missing = vec![];
    if !groups.contains_key("w2") { missing.push("W-2"); }
    if !groups.keys().any(|k| k.starts_with("1099")) { missing.push("1099 evidence"); }
    json!({"tax_year": inputs["tax_year"], "filing_status": inputs["filing_status"], "tax_document_count": count, "groups": groups,
           "missing_recommended_forms": missing, "warnings": ["draft_review_only_not_for_filing"]})
}

fn stem(document: &Value) -> String {
    let name = text(&document["source_ref"]);
    name.rsplit_once('.').map_or(name.clone(), |(stem, _)| if stem.is_empty() { name.clone() } else { stem.to_owned() })
}

/// Pair each tax-form image with its answer file. A form is ready only when it has real tax fields.
pub fn capture_tax_forms(documents: &[Value]) -> Value {
    const UNMATCHED: &str = "answer_file_without_matching_source_image";
    const NO_FIELDS: &str = "substantive_tax_fields_not_extracted";
    let mut answers: Vec<(String, &Value)> = vec![];
    for document in documents.iter().filter(|d| d["kind"] == "tax_form_answer_file" && d["data"].is_object()) {
        answers.retain(|(name, _)| *name != stem(document));
        answers.push((stem(document), document));
    }
    let answer_for = |name: &str| answers.iter().find(|(found, _)| found == name).map(|(_, document)| *document);
    let mut images: Vec<&Value> = vec![];
    for document in documents {
        let paired = matches!(document["suffix"].as_str(), Some(".png" | ".jpg" | ".jpeg" | ".pdf")) && answer_for(&stem(document)).is_some();
        if (document["kind"] == "tax_form_image" || paired) && !images.iter().any(|i| i["source_ref"] == document["source_ref"]) {
            images.push(document);
        }
    }
    let read = |answer: Option<&Value>| {
        let data = answer.map_or(Value::Null, |a| a["data"].clone());
        let class = finance::tax_form_class(&data);
        let class = if class.is_empty() { "tax_form".to_owned() } else { class };
        let mut fields = finance::structured_values(&data);
        if !fields.iter().any(|f| f["field"] == "form_type") {
            fields.insert(0, json!({"field": "form_type", "value": class}));
        }
        let substantive = finance::substantive_fields(&fields);
        let (status, label) = if substantive.is_empty() { ("identified_only", "Identified") } else { ("extracted", "Extracted") };
        json!({"form_type": class, "answer_file": answer.map(|a| a["source_ref"].clone()), "captured_fields": fields,
               "substantive_field_count": substantive.len(), "substantive_fields": substantive,
               "field_capture_status": status, "readiness_status": label})
    };
    let (mut forms, mut warnings) = (vec![], vec![]);
    for image in &images {
        let answer = answer_for(&stem(image));
        let mut form = read(answer);
        let mut notes = list(&image["warnings"]).to_vec();
        if answer.is_none() { notes.push("missing_companion_answer_file".into()); }
        if form["substantive_field_count"] == 0 { notes.push(NO_FIELDS.into()); }
        warnings.extend(notes.iter().map(text));
        let locations: Vec<Value> = list(&form["captured_fields"]).iter().map(|f| json!({"field": f["field"], "source_ref": image["source_ref"],
            "answer_file": form["answer_file"], "location": "full_page_or_companion_label", "page": 1})).collect();
        let (method, validation, confidence) = if answer.is_some() {
            ("image_metadata_plus_companion_answer_file", "matched_companion_answer_file", 0.82)
        } else {
            ("image_metadata_only", "needs_manual_ocr_or_answer_file", 0.48)
        };
        for (key, value) in [("source_ref", image["source_ref"].clone()), ("ocr_required", true.into()), ("extraction_method", method.into()),
                             ("validation_status", validation.into()), ("confidence", confidence.into()),
                             ("field_locations", locations.into()), ("warnings", notes.into())] {
            form[key] = value;
        }
        forms.push(form);
    }
    for (name, answer) in &answers {
        if images.iter().any(|i| stem(i) == *name) {
            continue;
        }
        let mut form = read(Some(answer));
        warnings.push(UNMATCHED.into());
        if form["substantive_field_count"] == 0 { warnings.push(NO_FIELDS.into()); }
        for (key, value) in [("source_ref", answer["source_ref"].clone()), ("ocr_required", false.into()),
                             ("extraction_method", "companion_answer_file_only".into()), ("validation_status", "needs_source_image_review".into()),
                             ("confidence", 0.62.into()), ("field_locations", json!([])), ("warnings", json!([UNMATCHED]))] {
            form[key] = value;
        }
        forms.push(form);
    }
    let sources = |test: fn(&Value) -> bool| forms.iter().filter(|f| test(f)).map(|f| f["source_ref"].clone()).collect::<Vec<_>>();
    let review = sources(|f| f["validation_status"] != "matched_companion_answer_file" || truthy(&f["warnings"]) || f["substantive_field_count"] == 0);
    let incomplete = sources(|f| f["substantive_field_count"] == 0);
    json!({
        "tax_form_count": forms.len(), "answer_file_count": answers.len(), "ocr_required_count": images.len(),
        "substantive_field_count": forms.iter().filter_map(|f| f["substantive_field_count"].as_u64()).sum::<u64>(),
        "readiness_status": if incomplete.is_empty() && review.is_empty() { "extracted_pending_reconciliation" } else { "incomplete" },
        "review_required_sources": review, "incomplete_sources": incomplete, "forms": forms,
        "status_definitions": {
            "identified": "Form type or image presence recognized.",
            "extracted": "One or more substantive tax fields were captured.",
            "reconciled": "Captured fields agree with the source image and supplied records.",
            "complete": "All expected forms and substantive fields are present and reconciled.",
        },
        "warnings": refs(warnings), "review_only": true,
        "recommended_action": "review_captured_tax_form_fields_against_source_images_before_tax_use",
    })
}

/// Wages, withholding, interest and retirement distributions named in the document text.
fn tax_totals(documents: &[Value]) -> [f64; 4] {
    let mut totals = [0.0; 4];
    for document in documents {
        let body = text(&document["text"]);
        let (slot, labels, withheld): (usize, &[&str], &[&str]) = match document["kind"].as_str() {
            Some("w2") => (0, &["wages"], &["federal income tax withheld"]),
            Some("1099_int") => (2, &["interest income"], &["federal income tax withheld"]),
            Some("1099_r") => (3, &["taxable amount", "gross distribution"], &["federal income tax withheld"]),
            _ => continue,
        };
        totals[slot] += finance::named_amount(&body, labels);
        totals[1] += finance::named_amount(&body, withheld);
    }
    totals
}

pub fn tax_workpapers(config: &Value, state: &mut Value) -> Result<Value> {
    let documents = documents(state);
    let (router, capture) = (state["workflow"]["tax_document_router"].clone(), state["workflow"]["tax_form_ocr_capturer"].clone());
    let [wages, withholding, interest, distributions] = tax_totals(&documents);
    let income = wages + interest + distributions;
    let mut routed = select(&router, &["tax_year", "filing_status", "tax_document_count", "missing_recommended_forms"]);
    routed["groups"] = sources_by_form(&router);
    let mut captured = select(&capture, &["tax_form_count", "substantive_field_count", "readiness_status", "review_required_sources", "incomplete_sources"]);
    captured["forms"] = list(&capture["forms"]).iter()
        .map(|f| select(f, &["source_ref", "form_type", "substantive_field_count", "readiness_status"])).collect::<Vec<_>>().into();
    let finding = review::ask(config, state, Review {
        step: "tax_workpaper_preparer", summary: "Draft tax workpapers prepared for human review.", prompt: TAX_PROMPT,
        context: json!({
            "deterministic_workpaper_totals": {"wages": wages, "interest_income": interest, "retirement_distributions": distributions,
                                               "draft_income_total": income, "federal_withholding": withholding},
            "routed_tax_documents": routed, "tax_form_ocr_capture": captured,
            "review_constraints": ["Do not change draft tax totals.", "Do not mark anything filing-ready.",
                                   "Only identify completeness issues, source-review needs, and manager-review questions."],
        }),
        fallback: json!({}),
    })?;
    let mut blockers = strings(&router["missing_recommended_forms"]);
    if truthy(&capture["review_required_sources"]) { blockers.push("Tax form OCR capture requires source-image review".into()); }
    blockers.extend(strings(&capture["incomplete_sources"]).iter().map(|s| format!("Substantive tax fields were not extracted from {s}")));
    if income <= 0.0 { blockers.push("No taxable-income source values detected".into()); }
    let blockers = py::unique_strings(blockers);
    let included: Vec<&Value> = documents.iter().filter(|d| kind_in(d, &["w2", "1099_int", "1099_r"])).map(|d| &d["source_ref"]).collect();
    let excluded = refs(list(&capture["forms"]).iter().filter(|f| f["substantive_field_count"] == 0).map(|f| py::text_or_empty(&f["form_type"])));
    Ok(json!({
        "tax_year": router["tax_year"], "filing_status": router["filing_status"],
        "workpapers": {
            "wages": wages, "interest_income": interest, "retirement_distributions": distributions, "draft_income_total": income,
            "federal_withholding": withholding, "included_source_refs": included,
            "coverage_status": if excluded.is_empty() && blockers.is_empty() { "complete" } else { "incomplete" },
            "excluded_form_types": excluded,
            "draft_income_scope": "W-2, 1099-INT, and 1099-R text fields only; unextracted forms are excluded",
        },
        "tax_form_ocr_capture": select(&capture, &["tax_form_count", "answer_file_count", "review_required_sources", "incomplete_sources", "readiness_status"]),
        "readiness_status": if blockers.is_empty() { "review_required" } else { "incomplete" },
        "manager_review": {"required": true, "blockers": blockers, "review_only": true},
        "actor_finding": finding, "warnings": ["draft_tax_packet_not_ready_to_file"],
    }))
}

fn sources_by_form(router: &Value) -> Value {
    py::dict(&router["groups"]).into_iter()
        .map(|(kind, rows)| (kind, list(&rows).iter().map(|r| r["source_ref"].clone()).collect::<Vec<_>>().into())).collect::<Obj>().into()
}

pub fn tax_review(config: &Value, state: &mut Value) -> Result<Value> {
    let work = state["workflow"].clone();
    let (router, capture, paper) = (&work["tax_document_router"], &work["tax_form_ocr_capturer"], &work["tax_workpaper_preparer"]);
    let incomplete = strings(&capture["incomplete_sources"]);
    let mut gaps: Vec<String> = strings(&router["missing_recommended_forms"]).iter().map(|f| format!("Missing recommended tax evidence: {f}")).collect();
    if truthy(&capture["review_required_sources"]) { gaps.push("One or more OCR/answer-file packets require source-image review.".into()); }
    gaps.extend(incomplete.iter().map(|s| format!("{s} was identified, but no substantive tax fields were extracted; any draft income total may be incomplete.")));
    if number(&paper["workpapers"]["draft_income_total"]) <= 0.0 {
        gaps.push("Draft income total is zero or unavailable in deterministic tax workpapers.".into());
    }
    let mut routed = select(router, &["tax_year", "filing_status", "missing_recommended_forms"]);
    routed["source_refs_by_form"] = sources_by_form(router);
    let context = json!({
        "tax_document_router": routed,
        "tax_form_ocr_capturer": select(capture, &["tax_form_count", "substantive_field_count", "review_required_sources", "incomplete_sources", "readiness_status"]),
        "tax_workpaper_preparer": select(paper, &["workpapers", "manager_review", "readiness_status"]),
        "review_constraints": ["Do not change wages, interest, distributions, withholding, or draft-income totals.",
                               "Do not give legal/tax filing advice.", "Do not mark OCR capture as filing-ready."],
    });
    let routed_refs = py::dict(&router["groups"]).into_values().flat_map(|rows| list(&rows).iter().map(|r| text(&r["source_ref"])).collect::<Vec<_>>());
    let found = Findings {
        key_findings: vec![
            format!("Draft tax income total is {}.", money(&paper["workpapers"]["draft_income_total"])),
            format!("{} tax-form image/answer packet(s) were identified; {} substantive field(s) were captured.",
                    text(&capture["tax_form_count"]), text(&capture["substantive_field_count"])),
        ],
        review_questions: &["Are the routed tax documents complete for the taxpayer's situation?",
                            "Have OCR captured fields been checked against source images and companion answer files?",
                            "Should any manager blockers remain before tax-preparation downstream use?"],
        evidence_gaps: gaps,
        risk_flags: strings(&paper["manager_review"]["blockers"]).into_iter().chain(strings(&capture["warnings"])).collect(),
        next_steps: &["Review missing-form and OCR blockers with a qualified human reviewer.",
                      "Reconcile draft tax totals to source forms before any tax filing workflow."],
        source_refs: refs(routed_refs.chain(list(&capture["forms"]).iter().map(|f| text(&f["source_ref"])))),
    };
    review::artifact(config, state, "tax_llm_reviewer",
        "Tax LLM reviewer checked draft workpapers, OCR capture, missing-form blockers, and filing-boundary constraints.", TAX_PROMPT, context, found)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn document(name: &str, kind: &str, suffix: &str, data: Value) -> Value {
        json!({"source_ref": name, "kind": kind, "suffix": suffix, "text": "", "data": data, "warnings": []})
    }

    #[test]
    fn a_form_needs_an_answer_file_with_real_fields() {
        let labelled = json!({"form_type": "sch_e_2"});
        let filled = json!({"form_type": "sch_e_2", "rents_received": 1200});
        let forms = capture_tax_forms(&[
            document("a.png", "tax_form_image", ".png", Value::Null), document("b.png", "tax_form_image", ".png", Value::Null),
            document("b.json", "tax_form_answer_file", ".json", labelled), document("c.png", "tax_form_image", ".png", Value::Null),
            document("c.json", "tax_form_answer_file", ".json", filled), document("d.json", "tax_form_answer_file", ".json", json!({"form_type": "w2"})),
        ]);
        assert_eq!((&forms["tax_form_count"], &forms["answer_file_count"], &forms["substantive_field_count"]), (&json!(4), &json!(3), &json!(1)));
        assert_eq!(forms["incomplete_sources"], json!(["a.png", "b.png", "d.json"]));
        assert_eq!(forms["forms"][2]["readiness_status"], "Extracted");
        assert_eq!(forms["forms"][3]["validation_status"], "needs_source_image_review");
        assert_eq!(forms["readiness_status"], "incomplete");
    }

    #[test]
    fn tax_totals_come_from_named_lines() {
        let mut w2 = document("w2.txt", "w2", ".txt", Value::Null);
        w2["text"] = "Form W-2 Wage and Tax Statement\nBox 1 wages: 72000.00\nBox 2 federal income tax withheld: 9100.00".into();
        assert_eq!(tax_totals(&[w2.clone()]), [72000.0, 9100.0, 0.0, 0.0]);
        let routed = route_tax_documents(&json!({"tax_year": 2025}), &[w2]);
        assert_eq!((&routed["tax_document_count"], &routed["missing_recommended_forms"]), (&json!(1), &json!(["1099 evidence"])));
    }

    #[test]
    fn spending_over_income_is_flagged() {
        let bank = json!({"totals": {"deposits": 100.0, "withdrawals": 150.0, "fees": 5.0}, "pending_classification_total": 50.0});
        let cash = cash_flow(&bank, &[]);
        assert_eq!((&cash["net_cash_flow"], &cash["confirmed_spending_and_fees_total"]), (&json!(-55.0), &json!(105.0)));
        assert_eq!(cash["risk_flags"], json!(["bank_fees_detected_for_review", "expenses_exceed_detected_income", "card_payment_or_transfer_requires_customer_classification"]));
    }
}
