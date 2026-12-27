//! Money, statement and tax-field rules shared by the financial reviews.
use crate::py::{self, text, truthy};
use regex::Regex;
use serde_json::{Value, json};
use std::sync::LazyLock;

pub const MANUAL_OCR: &str =
    "Document appears image-only or has too little embedded text; LLM OCR is required before values can be trusted.";
const PROFILE_FIELDS: [&str; 10] = [
    "account_purpose", "investment_objective", "time_horizon", "expected_withdrawal_date", "risk_tolerance",
    "liquidity_needs", "tax_objective", "amount_that_must_remain_liquid", "other_investment_accounts",
    "tax_consequences_of_selling",
];

pub fn pattern(source: &str) -> Regex {
    Regex::new(source).expect("pattern")
}

/// `float(value or 0)`.
pub fn number(value: &Value) -> f64 {
    if truthy(value) { py::to_float(value).unwrap_or(0.0) } else { 0.0 }
}

pub fn money(value: &Value) -> String {
    format!("${}", py::grouped(number(value), 2))
}

pub fn any(haystack: &str, needles: &[&str]) -> bool {
    needles.iter().any(|n| haystack.contains(n))
}

/// The last amount in a statement line.
pub fn amount_from_line(line: &str) -> Option<f64> {
    static AMOUNT: LazyLock<Regex> = LazyLock::new(|| pattern(r"[-+]?\$?\d[\d,]*(?:\.\d{2})?"));
    let found = AMOUNT.find_iter(line).last()?;
    py::parse_float(&found.as_str().replace(['$', ','], ""))
}

/// The amount on the first line that names one of the labels.
pub fn named_amount(body: &str, labels: &[&str]) -> f64 {
    body.lines()
        .filter(|line| {
            let line = line.to_lowercase();
            !(line.starts_with("form ") && any(&line, &["1099", "w-2", "w2"])) && any(&line, labels)
        })
        .find_map(amount_from_line)
        .unwrap_or(0.0)
}

pub fn statement_context(body: &str) -> Value {
    static PERIOD: LazyLock<Regex> =
        LazyLock::new(|| pattern(r"(?i)statement\s+period\s*:\s*(\d{4}-\d{2}-\d{2})\s+to\s+(\d{4}-\d{2}-\d{2})"));
    static ACCOUNT: LazyLock<Regex> = LazyLock::new(|| pattern(r"(?im)^account\s*:\s*(.+)$"));
    let period = match PERIOD.captures(body) {
        Some(m) => json!({"start": &m[1], "end": &m[2], "label": format!("{} to {}", &m[1], &m[2]), "status": "verified_from_statement_text"}),
        None => json!({"start": null, "end": null, "label": null, "status": "missing"}),
    };
    let account = ACCOUNT.captures(body).map(|m| m[1].trim().to_owned());
    json!({"statement_period": period, "account_scope": if account.is_some() { "one_account" } else { "unknown" }, "account_name": account})
}

/// What a statement line shows, and what still needs the customer.
pub fn classify_transaction(description: &str, direction: &str) -> Value {
    let lowered = description.to_lowercase();
    let (class, status, spending, reason) = if lowered.contains("card payment") {
        ("transfer_or_card_payment_pending", "pending_customer_confirmation", false,
         "The underlying card activity is not available, so this may duplicate spending already counted elsewhere.")
    } else if direction == "fee" {
        ("bank_fee", "observed", true, "A bank fee was explicitly identified in the statement text.")
    } else if direction == "deposit" && lowered.contains("payroll") {
        ("payroll_deposit", "observed", false, "The statement description identifies this as payroll.")
    } else if direction == "deposit" {
        ("deposit_unconfirmed_as_income", "needs_context", false,
         "A deposit is not automatically earned income without account context.")
    } else {
        ("statement_withdrawal", "observed", true,
         "The statement describes this as a withdrawal, but household spending intent remains a human-review question.")
    };
    json!({"classification": class, "classification_status": status, "confirmed_spending": spending, "reason": reason})
}

fn is_answer_file(data: &Value) -> bool {
    data["source_dataset"] == "hyturing/US_tax_forms_donut"
        || ["ground_truth", "gt_parse", "form_type", "taxpayer_name", "taxpayer_id", "field_locations"]
            .iter()
            .any(|key| data.get(key).is_some())
}

pub fn classify_document(name: &str, suffix: &str, body: &str, data: &Value) -> &'static str {
    let haystack = format!("{name}\n{body}").to_lowercase();
    let form_name = any(&name.to_lowercase(),
        &["tax_form", "tax-form", "w2", "w-2", "1099", "sch_", "schedule", "form_", "irs"]);
    if data.is_object() && (data.get("portfolio").is_some() || data.get("holdings").is_some()) {
        return "portfolio";
    }
    if is_answer_file(data) {
        return "tax_form_answer_file";
    }
    if form_name && matches!(suffix, ".png" | ".jpg" | ".jpeg" | ".pdf") {
        return "tax_form_image";
    }
    let kinds: [(&str, &[&str]); 8] = [
        ("w2", &["form w-2", "wage and tax statement"]),
        ("1099_int", &["1099-int", "interest income"]),
        ("1099_r", &["1099-r", "gross distribution"]),
        ("investment_tax_document", &["1099-div", "1099-b", "brokerage statement"]),
        ("bank_statement", &["bank statement", "opening balance", "closing balance", "withdrawal", "deposit"]),
        ("receipt", &["receipt", "merchant", "subtotal", "purchase"]),
        ("bill_or_invoice", &["invoice", "bill", "amount due", "due date"]),
        ("income_document", &["paystub", "payroll", "salary", "wage", "income"]),
    ];
    kinds.iter().find(|(_, words)| any(&haystack, words)).map_or("financial_document", |(kind, _)| kind)
}

/// The form class an answer file states.
pub fn tax_form_class(data: &Value) -> String {
    let truth = &data["ground_truth"];
    [&data["form_type"], &data["label"], &data["class"], &truth["gt_parse"]["class"], &truth["gt_parse"]["form_type"],
     &truth["class"], &truth["form_type"]]
        .into_iter().map(py::clean).find(|s| !s.is_empty()).unwrap_or_default()
}

/// Labels and dataset metadata identify an image. They are not captured tax values.
fn is_substantive(field: &str, value: &Value) -> bool {
    static INDEX: LazyLock<Regex> = LazyLock::new(|| pattern(r"\[\d+\]$"));
    let name = field.trim().to_lowercase();
    if name.is_empty() || value.is_null() || value == "" {
        return false;
    }
    let leaf = INDEX.replace(name.rsplit('.').next().unwrap_or_default(), "").into_owned();
    !(matches!(leaf.as_str(), "source_dataset" | "source_row" | "label" | "class" | "form_type" | "tax_form_type")
        || leaf.starts_with("ground_truth")
        || any(&name, &[".gt_parse.", "source_dataset", "source_row", "ground_truth", "field_locations"]))
}

pub fn substantive_fields(fields: &[Value]) -> Vec<Value> {
    fields.iter().filter(|f| is_substantive(&py::text_or_empty(&f["field"]), &f["value"])).cloned().collect()
}

/// Up to 24 named values from an answer file.
pub fn structured_values(data: &Value) -> Vec<Value> {
    const LIMIT: usize = 24;
    fn add(prefix: &str, value: &Value, out: &mut Vec<Value>) {
        if out.len() >= LIMIT {
            return;
        }
        match value {
            Value::Object(map) => {
                for (key, item) in map {
                    add(&if prefix.is_empty() { key.clone() } else { format!("{prefix}.{key}") }, item, out);
                }
            }
            Value::Array(items) if !items.is_empty() && !items.iter().take(5).any(|v| v.is_object() || v.is_array()) => {
                let joined = items.iter().take(5).map(text).collect::<Vec<_>>().join(", ");
                out.push(json!({"field": prefix, "value": py::cut(&joined, 180)}));
            }
            Value::Array(items) => {
                for (index, item) in items.iter().take(3).enumerate() {
                    add(&format!("{prefix}[{index}]"), item, out);
                }
            }
            Value::Null => {}
            Value::String(s) if s.is_empty() => {}
            other if !prefix.is_empty() => out.push(json!({"field": prefix, "value": py::cut(&text(other), 180)})),
            _ => {}
        }
    }
    let mut out = vec![];
    add("", data, &mut out);
    out.truncate(LIMIT);
    out
}

pub fn profile_status(profile: &Value) -> Value {
    let (provided, missing): (Vec<&str>, Vec<&str>) = PROFILE_FIELDS.into_iter().partition(|field| match &profile[*field] {
        Value::Null => false,
        Value::String(s) => !s.is_empty(),
        Value::Array(a) => !a.is_empty(),
        Value::Object(o) => !o.is_empty(),
        _ => true,
    });
    let questions: &[&str] = if missing.is_empty() { &[] } else { &[
        "What is this money for, and when might it be needed?",
        "What temporary portfolio decline could you tolerate?",
        "What amount must remain readily available?",
        "Are there other investment accounts not included here?",
        "Would selling create tax consequences that should be considered?",
    ] };
    json!({"status": if missing.is_empty() { "complete" } else { "not_assessable" },
           "missing_fields": missing, "provided_fields": provided, "questions": questions})
}

/// Mask identifiers and bound text before a model sees it.
pub fn redact(value: &Value) -> Value {
    static RULES: LazyLock<[(Regex, &str); 4]> = LazyLock::new(|| [
        (pattern(r"\b\d{3}[- ]?\d{2}[- ]?\d{4}\b"), "[REDACTED-SSN]"),
        (pattern(r"\b(?:\d[ -]*?){13,19}\b"), "[REDACTED-CARD]"),
        (pattern(r"\b\d{9,18}\b"), "[REDACTED-ID]"),
        (pattern(r"[A-Za-z0-9._%+-]+@[A-Za-z0-9.-]+\.[A-Za-z]{2,}"), "[REDACTED-EMAIL]"),
    ]);
    match value {
        Value::Object(map) => map.iter().map(|(k, v)| (k.clone(), redact(v))).collect::<py::Obj>().into(),
        Value::Array(items) => items.iter().take(50).map(redact).collect::<Vec<_>>().into(),
        Value::String(s) => {
            let masked = RULES.iter().fold(s.clone(), |s, (rule, mask)| rule.replace_all(&s, *mask).into_owned());
            py::cut(&masked, 1000).into()
        }
        other => other.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn statement_lines_are_read_and_classified() {
        assert_eq!(amount_from_line("Deposit Payroll ACME 01/15 $5,200.00"), Some(5200.0));
        assert_eq!(amount_from_line("No amount"), None);
        assert_eq!(named_amount("Form 1099-INT Interest income 7\nBox 1 interest income: 12.44", &["interest income"]), 12.44);
        assert_eq!(classify_transaction("Withdrawal Card Payment 600.00", "withdrawal")["classification_status"], "pending_customer_confirmation");
        let context = statement_context("Account: Everyday Checking\nStatement period: 2025-01-01 to 2025-01-31");
        assert_eq!((&context["account_name"], &context["statement_period"]["label"]), (&json!("Everyday Checking"), &json!("2025-01-01 to 2025-01-31")));
        assert_eq!(statement_context("x")["statement_period"]["status"], "missing");
    }

    #[test]
    fn a_form_label_is_not_a_captured_tax_value() {
        let data = json!({"ground_truth": {"gt_parse": {"class": "sch_e_2"}}, "label": "sch_e_2", "source_row": 1});
        assert_eq!(tax_form_class(&data), "sch_e_2");
        assert!(substantive_fields(&structured_values(&data)).is_empty());
        let filled = structured_values(&json!({"rents_received": 1200, "class": "sch_e"}));
        assert_eq!(substantive_fields(&filled), [json!({"field": "rents_received", "value": "1200"})]);
    }

    #[test]
    fn identifiers_are_masked() {
        let masked = redact(&json!({"a": ["SSN 123-45-6789", "card 4111 1111 1111 1111", "id 1234567890", "mail a@b.co"], "n": 5}));
        assert_eq!(masked, json!({"a": ["SSN [REDACTED-SSN]", "card [REDACTED-CARD]", "id [REDACTED-ID]", "mail [REDACTED-EMAIL]"], "n": 5}));
    }

    #[test]
    fn documents_are_classified_by_name_text_and_data() {
        let kind = |name: &str, suffix: &str, body: &str, data: Value| classify_document(name, suffix, body, &data);
        assert_eq!(kind("a.json", ".json", "", json!({"portfolio": {}})), "portfolio");
        assert_eq!(kind("a.json", ".json", "", json!({"form_type": "w2"})), "tax_form_answer_file");
        assert_eq!(kind("sch_e.png", ".png", "", Value::Null), "tax_form_image");
        assert_eq!(kind("a.txt", ".txt", "Form W-2", Value::Null), "w2");
        assert_eq!(kind("a.txt", ".txt", "Opening balance 5", Value::Null), "bank_statement");
        assert_eq!(kind("a.txt", ".txt", "hello", Value::Null), "financial_document");
    }
}
