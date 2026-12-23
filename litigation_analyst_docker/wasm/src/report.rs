//! The review draft: reviewed findings with their exact cited passages,
//! unexamined questions, exclusions and limits. The artifact-bundle motif
//! checks that every declared deliverable was committed before publication.
use crate::mirror_neuron::{motifs::artifact_bundle, run::artifacts};
use crate::{memory, store};
use anyhow::{Context, Result, ensure};
use serde_json::{Map, Value, json};

const DECLARED: &[(&str, bool)] = &[
    ("final_report.md", true),
    ("run_summary.md", true),
    ("findings.json", true),
    ("case/review_questions.json", true),
    ("case/case_graph.json", true),
    ("case/source_inventory.json", true),
];

fn bundle(committed: Option<Vec<&str>>) -> Result<Value> {
    let declared: Vec<Value> = DECLARED.iter().map(|(id, required)| json!({"id": id, "required": required})).collect();
    let raw = artifact_bundle::decide(&json!({"declared": declared, "committed": committed}).to_string())
        .map_err(anyhow::Error::msg)?;
    Ok(serde_json::from_str(&raw)?)
}

fn line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

pub fn write(config: &Value, investigation: &Value) -> Result<Value> {
    bundle(None)?;
    let reviews: Vec<&Value> = investigation["rounds"].as_array().into_iter().flatten()
        .flat_map(|r| r["reviews"].as_array().into_iter().flatten()).collect();
    let inventory = store::read(&investigation["inventory"], "json")?;
    let mut findings = Vec::new();
    for review in &reviews {
        let id = review["finding_id"].as_str().context("review without a finding")?.to_owned();
        let item = memory::read(std::slice::from_ref(&id))?.into_iter().next().context("the finding is no longer in memory")?;
        let detail: Value = serde_json::from_str(item["fields"]["detail"].as_str().context("finding detail")?)?;
        let ids: Vec<String> = detail["citations"].as_array().into_iter().flatten()
            .filter_map(|c| c["item_id"].as_str().map(str::to_owned)).collect();
        let passages = memory::read(&ids)?;
        let citations: Vec<Value> = detail["citations"].as_array().into_iter().flatten().map(|c| {
            let source = passages.iter().find(|p| p["id"] == c["item_id"]);
            json!({"item_id": c["item_id"], "quote": c["quote"],
                "source_id": source.map(|p| p["meta"]["source"].clone()), "span": source.map(|p| p["raw"]["span"].clone())})
        }).collect();
        findings.push(json!({"question_id": review["question_id"], "question": review["question"],
            "finding_id": id, "review": if review["accepted"] == true {"accepted"} else {"rejected"},
            "citations_intact": review["citations_intact"], "reviewer": review["reviewer"],
            "status": detail["status"], "finding": detail["finding"], "citations": citations,
            "qualifications": detail["qualifications"], "gaps": detail["gaps"]}));
    }
    ensure!(!findings.is_empty(), "the investigation produced no findings");
    let name = config["matter_name"].as_str().unwrap_or("Litigation investigation");
    let mut md = format!("# {}\n\nDraft for legal review. Not legal advice. Findings are limited to the supplied materials.\n\n", line(name));
    for f in &findings {
        md += &format!("## {}: {}\n\n**Review:** {} · **Status:** {}\n\n{}\n\n",
            f["question_id"].as_str().unwrap_or(""), line(f["question"].as_str().unwrap_or("")),
            f["review"].as_str().unwrap_or(""), f["status"].as_str().unwrap_or(""), f["finding"].as_str().unwrap_or("").trim());
        for c in f["citations"].as_array().into_iter().flatten() {
            md += &format!("> \"{}\" — `{}`\n\n", line(c["quote"].as_str().unwrap_or("")), c["source_id"].as_str().unwrap_or("unknown"));
        }
        for (title, field) in [("Qualifications", "qualifications"), ("Records to obtain", "gaps")] {
            let rows: Vec<&str> = f[field].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
            if !rows.is_empty() {
                md += &format!("**{title}:**\n\n{}\n\n", rows.iter().map(|r| format!("- {}", line(r))).collect::<Vec<_>>().join("\n"));
            }
        }
    }
    let unexamined: Vec<&Value> = investigation["unexamined_questions"].as_array().into_iter().flatten().collect();
    if !unexamined.is_empty() {
        md += "## Questions not yet investigated\n\n";
        for q in &unexamined {
            md += &format!("- {}: {}\n", q["id"].as_str().unwrap_or(""), line(q["question"].as_str().unwrap_or("")));
        }
        md += "\n";
    }
    let excluded: Vec<&Value> = inventory["sources"].as_array().into_iter().flatten().filter(|s| s["status"] == "excluded").collect();
    if !excluded.is_empty() {
        md += "## Excluded sources\n\nThese sources were withheld from the investigation and are not cited.\n\n";
        for s in &excluded {
            md += &format!("- `{}`: {}\n", s["source_id"].as_str().unwrap_or(""), line(s["exclusion"]["reason"].as_str().unwrap_or("")));
        }
        md += "\n";
    }
    let mut files = Map::new();
    let mut add = |reference: Value| -> Result<()> {
        let path = reference["path"].as_str().context("invalid output receipt")?.to_owned();
        files.insert(path, reference);
        Ok(())
    };
    add(store::write_text("final_report.md", "markdown", &md)?)?;
    let accepted = findings.iter().filter(|f| f["review"] == "accepted").count();
    let summary = format!("# Run summary\n\n- Sources ingested: {}\n- Sources excluded: {}\n- Questions investigated: {}\n- Findings accepted on review: {accepted}\n- Questions not yet investigated: {}\n- Rounds: {}\n",
        inventory["sources"].as_array().map_or(0, |s| s.iter().filter(|r| r["status"] == "ingested").count()),
        excluded.len(), findings.len(), unexamined.len(), investigation["rounds"].as_array().map_or(0, Vec::len));
    add(store::write_text("run_summary.md", "markdown", &summary)?)?;
    add(store::commit("findings.json", "json", &json!({"schema_version": "mn.litigation.findings.v1", "findings": findings,
        "unexamined_questions": unexamined}))?)?;
    for reference in [&investigation["questions_ref"], &investigation["graph"], &investigation["inventory"]] {
        add(reference.clone())?;
    }
    let receipt = bundle(Some(files.keys().map(String::as_str).collect()))?;
    artifacts::publish(&Value::Object(files.clone()).to_string()).map_err(anyhow::Error::msg)?;
    Ok(json!({"accepted_findings": accepted, "findings": findings.len(), "bundle": receipt,
        "published_files": {"schema_version": "mn.published_files/v1", "files": files}}))
}
