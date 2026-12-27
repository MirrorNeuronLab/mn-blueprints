//! The approved folder: document text, classification and bank transactions.
use crate::finance::{self, MANUAL_OCR, any, number};
use crate::mirror_neuron::{sdk::source_files, skills::docs_to_markdown};
use crate::py::{self, list, text};
use crate::review::quick_test;
use crate::store;
use anyhow::{Context, Result, ensure};
use serde_json::{Value, json};
use std::{
    fs,
    path::{Path, PathBuf},
};

const TEXT: [&str; 4] = [".txt", ".json", ".csv", ".md"];
const SCANS: [&str; 8] = [".pdf", ".png", ".jpg", ".jpeg", ".tif", ".tiff", ".bmp", ".webp"];
const MIN_TEXT_CHARS: usize = 40;

/// The `supervisor_instructions` declaration in contracts.json, plus its total size.
pub fn validate_instructions(instructions: &Value) -> Result<()> {
    const BOUNDS: &str = "Saved financial review instructions exceed the supported bounds";
    let items = instructions.as_array().context("supervisor_instructions must be a list")?;
    ensure!(items.len() <= 50 && instructions.to_string().len() <= 16_000, BOUNDS);
    let mut ids = vec![];
    for item in items {
        let item = item.as_object().context("each supervisor instruction must be an object")?;
        ensure!(item.keys().all(|k| matches!(k.as_str(), "id" | "kind" | "text")), "unexpected supervisor instruction field");
        let field = |key: &str| item.get(key).and_then(Value::as_str).with_context(|| format!("missing supervisor instruction {key}"));
        let id = field("id")?;
        ensure!((1..=80).contains(&id.len()) && id.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_' || c == b'-'),
                "invalid supervisor instruction id");
        ensure!(matches!(field("kind")?, "communication" | "work_rule"), "invalid supervisor instruction kind");
        ensure!((1..=1000).contains(&py::chars(field("text")?)), "invalid supervisor instruction text");
        ensure!(!ids.contains(&id), BOUNDS);
        ids.push(id);
    }
    Ok(())
}

fn suffix(path: &Path) -> String {
    path.extension().map(|e| format!(".{}", e.to_string_lossy().to_lowercase())).unwrap_or_default()
}

fn document_paths(root: &Path) -> Result<Vec<PathBuf>> {
    fn visit(dir: &Path, out: &mut Vec<PathBuf>) -> Result<()> {
        for entry in fs::read_dir(dir)? {
            let entry = entry?;
            let kind = entry.file_type()?;
            ensure!(!kind.is_symlink(), "Staged financial documents may not contain links");
            if entry.file_name().to_string_lossy().starts_with('.') {
                continue;
            }
            let path = entry.path();
            let supported = |s: String| TEXT.contains(&s.as_str()) || SCANS.contains(&s.as_str());
            if kind.is_dir() {
                visit(&path, out)?;
            } else if kind.is_file() && supported(suffix(&path)) {
                out.push(path);
            }
        }
        Ok(())
    }
    let mut out = vec![];
    visit(root, &mut out)?;
    out.sort_by(|a, b| a.components().cmp(b.components()));
    Ok(out)
}

/// Text of a PDF or image through the docs-to-markdown skill, which owns OCR.
fn convert(payload_path: &str, relative: &str, suffix: &str, bytes: &[u8]) -> Result<Value> {
    let digest = store::hash(bytes);
    let captured = store::call(source_files::capture_input,
        &json!({"relative_path": relative, "payload_path": payload_path, "size_bytes": bytes.len(), "sha256": digest}))?;
    let content = &captured["content"];
    ensure!(content["sha256"] == digest && content["size_bytes"] == bytes.len(), "Captured document differs from the staged file");
    let converted = store::call(docs_to_markdown::convert, &json!({"suffix": suffix, "content_ref": content}))?;
    ensure!(converted["original_sha256"] == digest, "Converted document differs from the staged file");
    Ok(converted)
}

fn read_document(relative: &str, bytes: &[u8], folder: &str, payload_path: &str, ocr: bool) -> Value {
    let path = Path::new(relative);
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let suffix = suffix(path);
    let mut warnings: Vec<Value> = vec![];
    let (mut body, mut data, mut method, mut ocr_required) = (String::new(), Value::Null, json!("image"), false);
    if TEXT.contains(&suffix.as_str()) {
        body = String::from_utf8_lossy(bytes).replace("\r\n", "\n").replace('\r', "\n");
        method = json!(if body.is_empty() { "unreadable_or_binary" } else { "embedded_text" });
        if suffix == ".json" && !body.is_empty() {
            match serde_json::from_str(&body) {
                Ok(value) => data = py::sorted_keys(value),
                Err(error) => warnings.push(format!("json_parse_error:{error}").into()),
            }
        }
    } else {
        // A PDF may hold embedded text, so it is converted even when OCR is off.
        if ocr || suffix == ".pdf" {
            match convert(payload_path, relative, &suffix, bytes) {
                Ok(converted) => {
                    body = py::text_or_empty(&converted["markdown"]);
                    method = py::or(&converted["extraction_method"], &json!("external")).clone();
                    warnings.extend(list(&converted["warnings"]).iter().map(|w| text(w).into()));
                }
                Err(error) => {
                    method = json!("ocr_error");
                    warnings.push(py::cut(&format!("ocr_document_read_error:{error:#}"), 500).into());
                }
            }
        }
        ocr_required = py::chars(body.trim()) < MIN_TEXT_CHARS;
        if ocr_required {
            warnings.push(MANUAL_OCR.into());
        }
    }
    let shown = format!("{}/{relative}", folder.trim_end_matches('/'));
    json!({
        "source_ref": name, "path": shown, "suffix": suffix,
        "kind": finance::classify_document(&name, &suffix, &body, &data), "text": py::cut(&body, 12_000), "data": data,
        "warnings": warnings, "ocr_required": ocr_required, "extraction_method": method,
        "fingerprint": {"path": shown, "name": name, "sha256": store::hash(bytes), "size_bytes": bytes.len(), "suffix": suffix},
    })
}

/// Read the staged copy of the approved folder. The configured folder only names the records.
pub fn read_folder(config: &Value, inputs: &Value, staged: &Path) -> Result<(Value, Value)> {
    ensure!(staged.is_dir(), "Financial review requires a staged document folder");
    let folder = text(&inputs["document_folder"]);
    let payload_path = py::text_or_empty(&config["payload_path"]);
    let settings = &config["ocr"];
    let quick = quick_test(config);
    let enabled = settings.get("enabled").is_none_or(py::truthy);
    let mut documents = vec![];
    for path in document_paths(staged)? {
        let relative = path.strip_prefix(staged)?.to_str().context("document name is not UTF-8")?;
        documents.push(read_document(relative, &fs::read(&path)?, &folder, &payload_path, enabled && !quick));
    }
    let (status, notes): (&str, &[&str]) = if quick {
        ("disabled_for_fake_or_quick_test", &["llm_ocr_skipped_for_explicit_fake_or_quick_test"])
    } else if !enabled {
        ("disabled", &["llm_ocr_disabled_by_configuration"])
    } else {
        ("ready_for_runtime_managed_first_use", &[])
    };
    let ocr = json!({"enabled": enabled, "configured": enabled && !quick, "status": status, "warnings": notes,
                     "trigger": format!("PDF/image with less than {MIN_TEXT_CHARS} embedded characters")});
    let mut kinds = py::Obj::new();
    for document in &documents {
        let count = kinds.entry(text(&document["kind"])).or_insert(json!(0));
        *count = (count.as_u64().unwrap_or(0) + 1).into();
    }
    let mut warnings = list(&ocr["warnings"]).to_vec();
    warnings.extend(documents.iter().flat_map(|d| list(&d["warnings"]).to_vec()));
    let refs = |test: fn(&Value) -> bool| documents.iter().filter(|d| test(d)).map(|d| d["source_ref"].clone()).collect::<Vec<_>>();
    let scans = refs(|d| d["ocr_required"] == true);
    let watcher = json!({
        "document_folder": folder, "output_folder": inputs["output_folder"], "file_count": documents.len(), "ready": true,
        "files": documents.iter().map(|d| d["fingerprint"].clone()).collect::<Vec<_>>(), "monitoring": py::dict(&inputs["monitoring"]),
    });
    let reader = json!({
        "document_count": documents.len(), "kind_counts": kinds, "source_refs": refs(|_| true), "warnings": warnings, "ocr": ocr,
        "ocr_required_count": scans.len(), "ocr_required_sources": scans, "documents": documents,
    });
    Ok((watcher, reader))
}

pub fn bank_statements(documents: &[Value]) -> Value {
    let (mut deposits, mut withdrawals, mut fees, mut opening, mut closing) = (0.0, 0.0, 0.0, 0.0, 0.0);
    let mut statements = vec![];
    for document in documents.iter().filter(|d| d["kind"] == "bank_statement") {
        let body = text(&document["text"]);
        if opening == 0.0 { opening = finance::named_amount(&body, &["opening balance"]); }
        if closing == 0.0 { closing = finance::named_amount(&body, &["closing balance"]); }
        let mut transactions = vec![];
        for (index, line) in body.lines().enumerate() {
            let Some(amount) = finance::amount_from_line(line) else { continue };
            let lowered = line.to_lowercase();
            let (direction, total) = if any(&lowered, &["deposit", "payroll"]) {
                ("deposit", &mut deposits)
            } else if lowered.contains("fee") {
                ("fee", &mut fees)
            } else if any(&lowered, &["withdrawal", "payment", "rent", "bill"]) {
                ("withdrawal", &mut withdrawals)
            } else {
                continue;
            };
            *total += amount;
            let mut row = finance::classify_transaction(line.trim(), direction);
            row["source_ref"] = document["source_ref"].clone();
            row["line_no"] = (index + 1).into();
            row["description"] = line.trim().into();
            row["amount"] = py::float(amount);
            row["direction"] = direction.into();
            transactions.push(row);
        }
        let mut statement = finance::statement_context(&body);
        statement["source_ref"] = document["source_ref"].clone();
        statement["opening_balance"] = py::float(opening);
        statement["closing_balance"] = py::float(closing);
        statement["transactions"] = transactions.into();
        statements.push(statement);
    }
    let rows: Vec<&Value> = statements.iter().flat_map(|s| list(&s["transactions"])).collect();
    let pending: f64 = rows.iter().filter(|r| r["classification_status"] == "pending_customer_confirmation").map(|r| number(&r["amount"])).sum();
    let fee_count = rows.iter().filter(|r| r["direction"] == "fee").count();
    let mut accounts: Vec<String> = statements.iter().map(|s| py::text_or_empty(&s["account_name"])).filter(|s| !s.is_empty()).collect();
    accounts.sort();
    accounts.dedup();
    let one = statements.len() == 1 && accounts.len() <= 1;
    json!({
        "statement_count": statements.len(), "totals": {"deposits": deposits, "withdrawals": withdrawals, "fees": fees},
        "opening_balance": opening, "closing_balance": closing, "net_cash_flow": deposits - withdrawals - fees,
        "statement_periods": statements.iter().map(|s| s["statement_period"].clone()).collect::<Vec<_>>(),
        "account_names": accounts,
        "account_coverage": if one { "one_statement_and_one_account" } else { "partial_or_multiple_accounts" },
        "pending_classification_total": py::round2(pending),
        "fee_review": {
            "fee_total": py::round2(fees), "fee_count": fee_count, "waiver_terms_status": "not_provided",
            "recurrence_status": if fee_count > 0 { "not_established" } else { "not_detected" },
            "annual_cost_if_monthly": if fee_count > 0 { py::round2(fees * 12.0) } else { 0.0 },
        },
        "warnings": if statements.is_empty() { json!(["no_bank_statement_detected"]) } else { json!([]) },
        "statements": statements,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const STATEMENT: &[u8] = include_bytes!("../../examples/sample_inputs/community_bank_statement.txt");

    #[test]
    fn the_sample_statement_reconciles() {
        let document = read_document("community_bank_statement.txt", STATEMENT, "/in/", "", false);
        assert_eq!((&document["kind"], &document["path"]), (&json!("bank_statement"), &json!("/in/community_bank_statement.txt")));
        let bank = bank_statements(&[document]);
        assert_eq!(bank["totals"], json!({"deposits": 5212.44, "withdrawals": 2805.58, "fees": 12.0}));
        assert_eq!(bank["pending_classification_total"], 600.0);
        assert_eq!(bank["fee_review"]["annual_cost_if_monthly"], 144.0);
        assert_eq!(bank["closing_balance"], 6594.86);
        assert_eq!(bank_statements(&[])["warnings"], json!(["no_bank_statement_detected"]));
    }

    #[test]
    fn a_scan_without_ocr_is_marked_for_review() {
        let scan = read_document("a/us_tax_form.png", b"png", "/in", "", false);
        assert_eq!((&scan["source_ref"], &scan["kind"], &scan["ocr_required"]), (&json!("us_tax_form.png"), &json!("tax_form_image"), &json!(true)));
        assert_eq!(scan["warnings"], json!([MANUAL_OCR]));
        let broken = read_document("a.json", b"{", "/in", "", false);
        assert!(text(&broken["warnings"][0]).starts_with("json_parse_error:"));
    }

    #[test]
    fn instructions_are_bounded() {
        let rule = json!({"id": "a-1", "kind": "work_rule", "text": "Lead with cash flow."});
        assert!(validate_instructions(&json!([rule])).is_ok());
        assert!(validate_instructions(&json!([rule, rule])).is_err());
        assert!(validate_instructions(&json!([{"id": "a b", "kind": "work_rule", "text": "x"}])).is_err());
    }
}
