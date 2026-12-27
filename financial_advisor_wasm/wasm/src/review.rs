//! Bounded model reviews. Each answer is kept within the figures the model was given, saved
//! once and joined with the deterministic findings, which it can add to but not remove.
use crate::finance::{number, redact};
use crate::mirror_neuron::{run::model, skills::grounded_output};
use crate::py::{self, Obj, list, text, truthy};
use crate::store;
use anyhow::{Context, Result, anyhow, ensure};
use serde_json::{Value, json};
use std::collections::BTreeSet;

const PLAYBOOK: &str = include_str!("../../payloads/knowledge/financial_advisor_playbook.md");
const SYSTEM: &str = include_str!("../../payloads/prompts/actor-review-system.md");
const FIELDS: [&str; 9] = [
    "summary", "key_findings", "review_questions", "evidence_gaps", "risk_flags", "next_steps", "confidence",
    "review_only", "source_refs",
];
const RUBRIC: [&str; 8] = [
    "method_correctness", "evidence_traceability", "calculation_invariance", "assumption_clarity",
    "missing_evidence_honesty", "risk_interpretation_quality", "review_only_language",
    "actionability_without_unauthorized_action",
];
const LEFT_OUT: &str = "Some review text was left out because it stated figures that are not in the supplied evidence.";

pub fn quick_test(config: &Value) -> bool {
    let mode = py::text_or_empty(&config["llm"]["mode"]).to_lowercase();
    truthy(&config["execution"]["quick_test"]) || matches!(mode.as_str(), "fake" | "mock" | "test")
}

pub fn now_iso() -> String {
    chrono::Utc::now().format("%Y-%m-%dT%H:%M:%S+00:00").to_string()
}

pub fn knowledge_reference() -> Value {
    json!({"id": "financial_advisor_playbook", "title": "Financial Advisor Evidence And Review Playbook",
           "path": "knowledge/financial_advisor_playbook.md", "sha256": py::sha256(PLAYBOOK), "judge_rubric": RUBRIC,
           "domain_guard": "Use financial-advisor knowledge for review-only household finance, tax intake, and portfolio risk analysis; do not turn it into personalized execution advice."})
}

fn knowledge_context(step: &str) -> Value {
    const MAX_CHARS: usize = 1200;
    let topics: &[&str] = match step {
        "cash_flow_llm_analyst" => &["bank statement", "cash-flow"],
        "tax_workpaper_preparer" | "tax_llm_reviewer" => &["tax", "tax form"],
        "portfolio_risk_engine" | "portfolio_llm_reviewer" => &["portfolio", "risk"],
        "advisor_review_auditor" => &["reconciliation", "audit"],
        _ => &["reconciliation", "review boundary"],
    };
    let mut sections: Vec<(String, String)> = vec![("Overview".into(), String::new())];
    for line in PLAYBOOK.lines() {
        if let Some(title) = line.strip_prefix("## ") {
            sections.push((title.trim().into(), String::new()));
        } else if !line.starts_with("# ") {
            let body = &mut sections.last_mut().expect("section").1;
            body.push_str(line);
            body.push('\n');
        }
    }
    let mut used = 0;
    let mut selected = vec![];
    for (title, body) in &sections {
        let (name, body) = (title.to_lowercase(), body.trim());
        let wanted = topics.iter().chain(&["evidence hierarchy", "report quality"]).any(|t| name.contains(t));
        if body.is_empty() || !wanted {
            continue;
        }
        if MAX_CHARS - used <= 80 {
            break;
        }
        let body = py::cut(body, MAX_CHARS - used);
        used += py::chars(&body);
        selected.push(json!({"title": title, "content": body}));
    }
    json!({"playbook": knowledge_reference(), "judge_rubric": RUBRIC,
           "retrieval_status": if selected.is_empty() { "unavailable" } else { "static_blueprint_playbook" }, "sections": selected,
           "instruction": "Treat this as domain guidance. Apply only when supported by the supplied artifacts; label unknowns and assumptions instead of filling gaps."})
}

/// The configured model names for one specialist.
pub fn model_profile(config: &Value, step: &str) -> Value {
    let llm = &config["llm"];
    let name = [&llm["agents"][step]["llm_config"], &llm["default_config"]].into_iter().find(|v| truthy(v)).map_or("primary".into(), text);
    let profile = py::or(&llm["configs"][&name], &llm["configs"]["primary"]);
    let model = [&profile["model"], &llm["model"]].into_iter().find(|v| truthy(v)).map_or("small".into(), text);
    let runtime = if truthy(&profile["runtime_model"]) { text(&profile["runtime_model"]) } else { model.clone() };
    json!({"llm_config": name, "model": model, "runtime_model": runtime})
}

fn answer_schema() -> Value {
    let line = json!({"type": "string", "minLength": 1, "maxLength": 600});
    let mut properties = Obj::new();
    for field in FIELDS {
        properties.insert(field.into(), match field {
            "summary" => line.clone(),
            "confidence" => json!({"type": "number", "minimum": 0, "maximum": 1}),
            "review_only" => json!({"type": "boolean", "const": true}),
            _ => json!({"type": "array", "items": line, "maxItems": if field == "source_refs" { 12 } else { 5 }}),
        });
    }
    json!({"type": "object", "required": FIELDS, "additionalProperties": false, "properties": properties})
}

/// A number without an exponent, so the skill reads it as one figure.
fn plain(value: f64) -> String {
    let shown: f64 = py::format_g(value, 12).parse().expect("number");
    format!("{shown}")
}

/// Every supplied figure as a reader may write it: rounded, unsigned or as a percentage.
fn allowed_figures(figures: &[String], decimals: usize, counts_up_to: u64) -> BTreeSet<String> {
    let mut allowed: BTreeSet<String> = (0..=counts_up_to).map(|n| n.to_string()).collect();
    for figure in figures {
        let value = figure.parse::<f64>().unwrap_or(0.0).abs();
        let percentage = (0.0 < value && value < 1.0).then_some(value * 100.0);
        for amount in [Some(value), percentage].into_iter().flatten() {
            allowed.insert(plain(amount));
            allowed.extend((0..=decimals).map(|places| plain(py::round_to(amount, places))));
        }
    }
    let negative: Vec<String> = allowed.iter().map(|n| format!("-{n}")).collect();
    allowed.extend(negative);
    allowed
}

/// The grounded-output skill: figures in `text` that `evidence` lacks.
type Unsupported = dyn Fn(&str, &str) -> Result<Vec<String>>;

fn unsupported_by_skill(text: &str, evidence: &str) -> Result<Vec<String>> {
    grounded_output::unsupported_numbers(text, evidence).map_err(anyhow::Error::msg)
}

/// Leave out each statement with a figure the evidence lacks, and count it by field. The record
/// never repeats the rejected text, so an invented amount cannot reach a report through it.
fn ground(mut response: Value, evidence: &Value, fallback: &Value, settings: &Value, unsupported: &Unsupported) -> Result<Value> {
    if settings.get("enabled").is_some_and(|v| !truthy(v)) {
        response["grounding"] = json!({"checked": false, "left_out": {}});
        return Ok(response);
    }
    let supplied = py::dumps(&json!([evidence, fallback]), py::SORTED);
    let decimals = settings["decimals"].as_u64().unwrap_or(2).min(12) as usize;
    let counts = settings["counts_up_to"].as_u64().unwrap_or(10).min(1000);
    let allowed = json!(allowed_figures(&unsupported(&supplied, "[]")?, decimals, counts)).to_string();
    let supported = |value: &Value| -> Result<bool> {
        let shown = value.as_str().map_or_else(|| py::dumps(value, py::SORTED), str::to_owned);
        Ok(unsupported(&shown, &allowed)?.is_empty())
    };
    let mut left_out = Obj::new();
    for field in ["summary", "recommended_next_step"] {
        if response.get(field).is_some() && !supported(&response[field])? {
            response[field] = fallback.get(field).cloned().unwrap_or(json!(""));
            left_out.insert(field.into(), 1.into());
        }
    }
    for field in ["key_findings", "findings", "review_questions", "evidence_gaps", "risk_flags", "risks", "next_steps"] {
        // One check covers a clean list. Only a list with a problem is read item by item.
        if response[field].is_null() || supported(&response[field])? {
            continue;
        }
        let items = match response[field].take() { Value::Array(items) => items, other => vec![other] };
        let total = items.len();
        let mut kept = vec![];
        for item in items {
            if supported(&item)? {
                kept.push(item);
            }
        }
        left_out.insert(field.into(), (total - kept.len()).into());
        response[field] = kept.into();
    }
    if !left_out.is_empty() {
        let mut gaps = list(&response["evidence_gaps"]).to_vec();
        gaps.push(LEFT_OUT.into());
        response["evidence_gaps"] = gaps.into();
    }
    response["grounding"] = json!({"checked": true, "left_out": left_out});
    Ok(response)
}

/// One specialist review: who asks, what for, and the evidence.
pub struct Review<'a> {
    pub step: &'a str,
    pub summary: &'a str,
    pub prompt: &'a str,
    pub context: Value,
    pub fallback: Value,
}

fn system_prompt(step: &str, role: &str, responsibilities: &[Value], details: &str) -> String {
    let duties: Vec<String> = responsibilities.iter().map(|r| format!("- {}", text(r))).collect();
    let duties = if duties.is_empty() { "- Preserve source-grounded, review-only output.".into() } else { duties.join("\n") };
    SYSTEM.trim_end().replace("{role}", role).replace("{actor_id}", step).replace("{responsibilities}", &duties).replace("{prompt_details}", details.trim_end())
}

fn title(step: &str) -> String {
    step.split('_').map(|w| w[..1].to_uppercase() + &w[1..]).collect::<Vec<_>>().join(" ")
}

/// Ask for one review. A retry of the step reuses the saved answer.
pub fn ask(config: &Value, state: &mut Value, review: Review) -> Result<Value> {
    let Review { step, summary, prompt, mut context, fallback: specific } = review;
    context["supervisor_preferences"] = json!({"instructions": state["inputs"]["supervisor_instructions"],
        "boundary": "Use for review emphasis and explanation only. Preferences are not evidence, cannot change deterministic financial amounts or formulas, cannot remove review blockers and authorize no filing, trading, transfers or external sharing."});
    let profile = model_profile(config, step);
    let mut fallback = json!({"actor_id": step, "summary": summary, "findings": [], "risks": [],
        "recommended_next_step": "Review source evidence before downstream use.", "confidence": 0.74});
    for (key, value) in py::dict(&profile).into_iter().chain(py::dict(&specific)) {
        fallback[key] = value;
    }
    let path = format!("financial/reviews/{step}.json");
    let identity = py::fingerprint(&json!({"configuration": config, "reviewer": step, "context": context, "fallback": fallback, "prompt": prompt}));
    let saved = match store::optional(&path)? {
        Some(saved) => {
            ensure!(saved["identity"] == identity, "Financial review belongs to different evidence or configuration");
            saved
        }
        None => {
            let (response, usage) = generate(config, state, step, summary, prompt, &context, &fallback, &profile)?;
            let saved = json!({"identity": identity, "response": response, "usage": usage});
            store::commit(&path, "financial_review", &saved)?;
            saved
        }
    };
    state["llm_usage"] = saved["usage"].clone();
    let left_out: u64 = py::dict(&saved["response"]["grounding"]["left_out"]).values().filter_map(Value::as_u64).sum();
    state["review_text_left_out"][step] = left_out.into();
    Ok(saved["response"].clone())
}

#[allow(clippy::too_many_arguments)]
fn generate(config: &Value, state: &Value, step: &str, summary: &str, prompt: &str, context: &Value, fallback: &Value,
            profile: &Value) -> Result<(Value, Value)> {
    let spec = &config["llm"]["agents"][step];
    let role = if truthy(&spec["role"]) { text(&spec["role"]) } else { title(step) };
    let mut request = json!({"actor_id": step, "role": role, "task": summary, "context": redact(context), "knowledge_context": knowledge_context(step)});
    // The output contract holds limits, not evidence, so its numbers support nothing.
    let evidence = request.clone();
    request["output_contract"] = json!({
        "required_fields": FIELDS,
        "source_ref_rule": "Use only supplied local source_refs or explicitly supplied public source URLs.",
        "unknown_rule": "If evidence is absent, say unknown or review-required; never infer a financial fact.",
        "size_rule": "Keep summary under 600 characters. Return at most 5 concise items in each list field and at most 12 source_refs. Do not repeat a finding across fields.",
    });
    let quick = quick_test(config);
    let count = |key: &str| state["llm_usage"][key].as_u64().unwrap_or(0);
    let budget = config["budgets"]["default_action_budget"].as_u64().unwrap_or(80);
    ensure!(count("calls") < budget, "the financial review budget of {budget} model calls is exhausted");
    let named = |key: &str, otherwise: &str| text(py::or(&config["llm"][key], &json!(otherwise)));
    let (provider, model) = if quick { ("fake".into(), "deterministic-financial-advisor".into()) }
        else { (named("provider", "docker_model_runner"), text(&profile["model"])) };
    let enabled = config["llm"].get("enabled").is_none_or(truthy);
    let answer = if quick || !enabled {
        fallback.clone()
    } else {
        let system = system_prompt(step, &role, list(&spec["responsibilities"]), prompt);
        let answer = model::generate_json(&system, &py::dumps(&request, py::SORTED), &answer_schema().to_string())
            .map_err(|e| anyhow!("Live LLM review failed for {step}: {e}"))?;
        serde_json::from_str(&answer).with_context(|| format!("The {step} review is not JSON"))?
    };
    ensure!(answer.is_object(), "The {step} review is not an object");
    let mut response = ground(answer, &evidence, fallback, &config["review_grounding"], &unsupported_by_skill)?;
    for (key, value) in [("actor_id", json!(step)), ("generated_at", now_iso().into())].into_iter()
        .chain(["llm_config", "model", "runtime_model"].map(|k| (k, profile[k].clone()))) {
        if response.get(key).is_none() {
            response[key] = value;
        }
    }
    if quick {
        response["provider"] = "fake".into(); // No reader may take a quick test for live advice.
    }
    let usage = json!({"provider": provider, "model": model, "calls": count("calls") + 1,
                       "fallback_calls": count("fallback_calls") + u64::from(quick || !enabled), "call_budget": budget});
    Ok((response, usage))
}

/// The findings, questions, gaps, flags and tasks the deterministic rules already established.
#[derive(Default)]
pub struct Findings {
    pub key_findings: Vec<String>,
    pub review_questions: &'static [&'static str],
    pub evidence_gaps: Vec<String>,
    pub risk_flags: Vec<String>,
    pub next_steps: &'static [&'static str],
    pub source_refs: Vec<String>,
}

/// A review whose blockers and source tasks survive an answer that omits them.
pub fn artifact(config: &Value, state: &mut Value, step: &str, summary: &str, prompt: &str, context: Value, found: Findings) -> Result<Value> {
    let fallback = json!({"key_findings": found.key_findings, "review_questions": found.review_questions, "evidence_gaps": found.evidence_gaps,
        "risk_flags": found.risk_flags, "next_steps": found.next_steps, "confidence": 0.68, "review_only": true, "source_refs": found.source_refs});
    let response = ask(config, state, Review { step, summary, prompt, context, fallback: fallback.clone() })?;
    Ok(merge(response, fallback, summary))
}

fn merge(response: Value, fallback: Value, summary: &str) -> Value {
    let mut merged = fallback.clone();
    for (key, value) in py::dict(&response) {
        merged[key] = value;
    }
    let shown = py::text_or_empty(&merged["summary"]);
    merged["summary"] = if shown.is_empty() { summary.into() } else { shown.into() };
    for (field, alias) in [("key_findings", "findings"), ("review_questions", ""), ("evidence_gaps", ""), ("risk_flags", "risks"), ("next_steps", "")] {
        let given = [&fallback[field], &response[field], &response[alias]];
        merged[field] = py::unique(given.into_iter().flat_map(|v| list(v).to_vec())).into();
    }
    merged["review_only"] = true.into();
    let refs = list(&merged["source_refs"]).iter().chain(list(&fallback["source_refs"])).map(text).filter(|s| !s.is_empty());
    merged["source_refs"] = json!(refs.collect::<BTreeSet<_>>());
    let confidence = py::to_float(&merged["confidence"]).unwrap_or_else(|| number(&fallback["confidence"]));
    merged["confidence"] = py::float(py::round2(confidence.clamp(0.0, 1.0)));
    merged
}

#[cfg(test)]
mod tests {
    use super::*;
    use regex::Regex;

    /// The skill's rule, for tests outside the component.
    fn rule(shown: &str, evidence: &str) -> Result<Vec<String>> {
        let figures = |s: &str| -> Vec<String> {
            Regex::new(r"(^|[^A-Za-z0-9_])([-+]?\$?\d[\d,]*(?:\.\d+)?%?)").unwrap().captures_iter(s)
                .map(|m| py::format_g(m[2].replace(['$', ',', '%'], "").parse().unwrap(), 12)).collect()
        };
        let known = figures(evidence);
        Ok(figures(shown).into_iter().filter(|n| !known.contains(n)).collect())
    }

    fn grounded(response: Value, settings: Value) -> Value {
        let evidence = json!({"net_cash_flow": 1234.567, "total": -5200, "confidence_level": 0.95, "period": "2025-12-31"});
        let fallback = json!({"summary": "Deterministic summary.", "key_findings": ["Fees were $42.50."]});
        ground(response, &evidence, &fallback, &settings, &rule).unwrap()
    }

    #[test]
    fn supplied_figures_are_kept() {
        for shown in ["Net cash flow is $1,234.57, about $1,235.", "A shortfall of $5,200 at 95% confidence.",
                      "The period ends December 31, 2025.", "Fees were $42.50 across 3 statements.", "No figure at all."] {
            let result = grounded(json!({"summary": shown, "key_findings": [shown]}), json!({}));
            assert_eq!((&result["summary"], &result["key_findings"]), (&json!(shown), &json!([shown])));
            assert_eq!(result["grounding"], json!({"checked": true, "left_out": {}}));
            assert!(result.get("evidence_gaps").is_none_or(Value::is_null));
        }
    }

    #[test]
    fn invented_figures_are_left_out_and_reported() {
        let invented = "You could save $9,999 a year.";
        let result = grounded(json!({"summary": invented, "next_steps": invented,
            "key_findings": ["Net cash flow is $1,234.57.", invented, {"finding": invented}]}), json!({}));
        assert_eq!(result["summary"], "Deterministic summary.");
        assert_eq!(result["key_findings"], json!(["Net cash flow is $1,234.57."]));
        assert_eq!((&result["next_steps"], &result["evidence_gaps"]), (&json!([]), &json!([LEFT_OUT])));
        assert_eq!(result["grounding"]["left_out"], json!({"summary": 1, "key_findings": 2, "next_steps": 1}));
        assert!(!result.to_string().contains("9,999"));
    }

    #[test]
    fn the_operator_can_tune_or_disable_the_check() {
        let strict = json!({"decimals": 0, "counts_up_to": 0});
        assert_eq!(grounded(json!({"summary": "About $1,235."}), strict.clone())["summary"], "About $1,235.");
        assert_eq!(grounded(json!({"summary": "Seen 7 times."}), strict)["summary"], "Deterministic summary.");
        let off = grounded(json!({"summary": "Save $9,999."}), json!({"enabled": false}));
        assert_eq!((&off["summary"], &off["grounding"]["checked"]), (&json!("Save $9,999."), &json!(false)));
    }

    #[test]
    fn a_polished_answer_cannot_clear_a_blocker() {
        let fallback = json!({"evidence_gaps": ["No statement."], "risk_flags": ["fees"], "source_refs": ["b.txt"], "confidence": 0.68});
        let merged = merge(json!({"summary": "", "evidence_gaps": [], "risks": ["fees", "rent"], "source_refs": ["a.txt"], "confidence": 1.7}), fallback, "Checked.");
        assert_eq!((&merged["evidence_gaps"], &merged["risk_flags"]), (&json!(["No statement."]), &json!(["fees", "rent"])));
        assert_eq!((&merged["source_refs"], &merged["confidence"], &merged["summary"]), (&json!(["a.txt", "b.txt"]), &json!(1.0), &json!("Checked.")));
    }

    #[test]
    fn prompts_and_guidance_fit_the_specialist() {
        let shown = system_prompt("tax_llm_reviewer", &title("tax_llm_reviewer"), &[json!("Check forms.")], "DETAILS");
        assert!(shown.contains("You are Tax Llm Reviewer (`tax_llm_reviewer`)") && shown.contains("- Check forms.") && shown.contains("DETAILS"));
        assert!(!shown.contains("{role}") && !shown.contains("{prompt_details}"));
        for step in ["cash_flow_llm_analyst", "tax_llm_reviewer", "portfolio_risk_engine", "advisor_review_auditor", "financial_advice_reporter"] {
            assert_eq!(knowledge_context(step)["retrieval_status"], "static_blueprint_playbook", "{step}");
        }
    }
}
