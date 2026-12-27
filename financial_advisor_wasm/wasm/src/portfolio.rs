//! Portfolio context, fixture prices, risk estimates and their review.
use crate::finance::{money, number, profile_status};
use crate::household::{documents, refs, select, strings};
use crate::py::{self, list, text, truthy};
use crate::review::{self, Findings, Review};
use anyhow::Result;
use serde_json::{Value, json};

const PROMPT: &str = include_str!("../../payloads/prompts/portfolio-llm-review.md");
const FIXTURE: &str = "deterministic_public_market_fixture";
const FUNDS: [&str; 4] = ["etf", "mutual_fund", "fund", "index_fund"];

/// The first value that is not empty.
fn first(values: &[&Value]) -> Value {
    values.iter().find(|v| truthy(v)).map_or(Value::Null, |v| (*v).clone())
}

pub fn context(inputs: &Value, documents: &[Value]) -> Value {
    let files: Vec<&Value> = documents.iter().filter(|d| d["data"]["portfolio"].is_object()).collect();
    let loaded = files.first().map_or(inputs, |d| &d["data"]);
    let object = |key: &str| Value::Object(py::dict(&loaded[key]));
    let (portfolio, policy) = (object("portfolio"), object("risk_policy"));
    let holdings = list(&portfolio["holdings"]);
    let mut sources: Vec<String> = files.iter().map(|d| text(&d["source_ref"])).collect();
    if sources.is_empty() && truthy(&inputs["portfolio"]) {
        sources.push("workflow_input:portfolio".into());
    }
    let metadata = first(&[&loaded["risk_policy_metadata"], &policy["metadata"], &inputs["risk_policy_metadata"]]);
    let specific = truthy(&metadata["customer_specific"]);
    let source = sources.first().cloned().unwrap_or("workflow_input:risk_policy".into());
    let profile = Value::Object(py::dict(&first(&[&inputs["customer_profile"], &inputs["investment_profile"]])));
    json!({
        "holding_count": holdings.len(),
        "symbols": refs(holdings.iter().map(|h| py::text_or_empty(&h["symbol"]).to_uppercase())),
        "warnings": if holdings.is_empty() { json!(["no_portfolio_holdings_detected"]) } else { json!([]) },
        "portfolio": portfolio, "benchmark_portfolio": object("benchmark_portfolio"), "risk_policy": policy,
        "decision_constraints": object("decision_constraints"), "portfolio_source_refs": sources,
        "risk_policy_provenance": {
            "source": py::or(&metadata["source"], &json!(source)), "source_ref": source,
            "version": py::or(&metadata["version"], &json!("unversioned")), "effective_date": metadata["effective_date"],
            "customer_specific": specific, "status": if specific { "customer_policy" } else { "screening_threshold" },
            "applied_because": if specific { "A customer-specific investment policy was supplied." }
                else { "No signed customer investment policy with provenance was supplied; limits are screening thresholds only." },
        },
        "customer_profile_status": profile_status(&profile), "customer_profile": profile,
    })
}

fn fixture_price(symbol: &str) -> f64 {
    match symbol {
        "SPY" => 500.0, "AGG" => 100.0, "GLD" => 200.0, "BND" => 74.0, "QQQ" => 430.0, "VTI" => 260.0,
        other => 25.0 + f64::from(other.chars().map(u32::from).sum::<u32>() % 200),
    }
}

pub fn market_data(context: &Value, as_of: &Value) -> Value {
    let symbols = strings(&context["symbols"]);
    let source = |s: &String| format!("deterministic_market_fixture:{s}");
    let series: py::Obj = symbols.iter().map(|s| (s.clone(), json!({"symbol": s, "last_price": fixture_price(s), "source_ref": source(s),
                                                                  "freshness": "fixture", "as_of": as_of}))).collect();
    json!({"provider": FIXTURE, "series": series, "source_refs": symbols.iter().map(source).collect::<Vec<_>>(),
           "warnings": ["market_data_is_fixture_for_local_review"]})
}

fn asset_risk(class: &str) -> f64 {
    match class {
        "cash" => 0.01, "rates" => 0.05, "bond" | "fixed_income" => 0.06, "commodity" => 0.14, "equity" => 0.18, "crypto" => 0.65,
        _ => 0.22,
    }
}

fn concentration(instrument: &str, class: &str) -> &'static str {
    match instrument {
        i if FUNDS.contains(&i) => "fund_concentration",
        "stock" | "equity" | "common_stock" => "single_company_concentration",
        _ if class == "equity" => "instrument_concentration",
        _ => "position_concentration",
    }
}

/// Holdings at fixture prices, and the proxy risk they imply.
struct Risk {
    holdings: Vec<Value>,
    total: f64,
    cash: f64,
    cash_weight: f64,
    largest: f64,
    volatility: f64,
    var: f64,
    cvar: f64,
}

impl Risk {
    fn new(context: &Value, market: &Value) -> Self {
        let portfolio = &context["portfolio"];
        let cash = number(&portfolio["cash"]);
        let (mut invested, mut weighted, mut holdings) = (0.0, 0.0, vec![]);
        for item in list(&portfolio["holdings"]).iter().filter(|h| h.is_object()) {
            let symbol = py::text_or_empty(&item["symbol"]).to_uppercase();
            let quantity = number(&item["quantity"]);
            let class = if truthy(&item["asset_class"]) { text(&item["asset_class"]).to_lowercase() } else { "other".into() };
            let stated = py::clean(&item["instrument_type"]).to_lowercase();
            let instrument = match symbol.as_str() {
                _ if !stated.is_empty() => stated,
                "AGG" | "BND" | "GLD" | "QQQ" | "SPY" | "VTI" => "etf".into(),
                _ => "unknown".into(),
            };
            let quote = &market["series"][&symbol];
            let price = if truthy(&quote["last_price"]) { number(&quote["last_price"]) } else { fixture_price(&symbol) };
            let value = quantity * price;
            invested += value;
            weighted += value * asset_risk(&class);
            holdings.push(json!({
                "concentration_category": concentration(&instrument, &class), "symbol": symbol, "quantity": quantity, "asset_class": class,
                "instrument_type": instrument, "price": price, "market_value": value, "price_as_of": quote["as_of"],
                "price_source_ref": py::or(&quote["source_ref"], &json!(format!("deterministic_market_fixture:{symbol}"))),
                "price_freshness": py::or(&quote["freshness"], &json!("unknown")),
            }));
        }
        let total = invested + cash;
        let weight = |value: f64| if total != 0.0 { value / total * 100.0 } else { 0.0 };
        for item in &mut holdings {
            item["weight_pct"] = py::float(py::round2(weight(number(&item["market_value"]))));
        }
        let largest = holdings.iter().map(|h| number(&h["weight_pct"])).reduce(f64::max).unwrap_or(0.0);
        let volatility = if invested != 0.0 { weighted / invested * 100.0 } else { 0.0 };
        let var = volatility / 252f64.powf(0.5) * 1.65;
        Risk { holdings, total, cash, cash_weight: weight(cash), largest, volatility, var, cvar: var * 1.25 }
    }

    /// The first holding with the largest weight.
    fn largest_position(&self) -> Option<&Value> {
        self.holdings.iter().find(|h| number(&h["weight_pct"]) == self.largest)
    }
}

pub fn risk(config: &Value, state: &mut Value) -> Result<Value> {
    let (context, market) = (state["workflow"]["portfolio_context_loader"].clone(), state["workflow"]["portfolio_market_data_loader"].clone());
    let risk = Risk::new(&context, &market);
    let (policy, provenance) = (&context["risk_policy"], &context["risk_policy_provenance"]);
    let specific = provenance["customer_specific"] == true;
    let limit = |key: &str, otherwise: f64| if truthy(&policy[key]) { number(&policy[key]) } else { otherwise };
    let checks = [
        ("maximum_position_weight", "Maximum weight in one security or fund", "max_single_name_weight_pct", risk.largest,
         "position_weight_above_threshold", risk.largest > limit("max_single_name_weight_pct", 100.0)),
        ("minimum_cash", "Minimum cash weight", "min_cash_pct", risk.cash_weight, "cash_below_threshold", risk.cash_weight < limit("min_cash_pct", 0.0)),
        ("maximum_var", "Maximum one-day VaR-style estimate", "max_var_pct", risk.var, "var_above_threshold", risk.var > limit("max_var_pct", 100.0)),
        ("maximum_cvar", "Maximum one-day CVaR-style estimate", "max_cvar_pct", risk.cvar, "cvar_above_threshold", risk.cvar > limit("max_cvar_pct", 100.0)),
    ];
    let breaches: Vec<&str> = checks.iter().filter(|c| c.5).map(|c| c.4).collect();
    let none: Vec<&str> = vec![];
    let (violations, flags) = if specific { (&breaches, &none) } else { (&none, &breaches) };
    let results: py::Obj = checks.iter().map(|(name, label, key, observed, _, breached)| {
        let mut row = select(provenance, &["source", "source_ref", "version", "effective_date"]);
        for (field, value) in [("policy", json!(label)), ("limit_pct", policy[*key].clone()), ("observed_pct", py::float(py::round2(*observed))),
                               ("customer_specific", specific.into()),
                               ("status", json!(match (breached, specific) { (false, _) => "within_threshold", (_, true) => "violation", _ => "screening_threshold_breach" }))] {
            row[field] = value;
        }
        (name.to_string(), row)
    }).collect();
    let engine = &config["risk_engine"];
    let confidence = if truthy(&engine["var_confidence"]) { number(&engine["var_confidence"]) } else { 0.95 };
    let methodology = json!({
        "method": "deterministic asset-class risk proxy", "confidence_level": confidence,
        "cvar_confidence_level": if truthy(&engine["cvar_confidence"]) { number(&engine["cvar_confidence"]) } else { confidence },
        "holding_period": "one trading day proxy", "lookback_period": "not applicable; no historical return series supplied",
        "return_frequency": "not applicable; proxy uses asset-class risk assumptions", "cash_included": true, "price_data": market["provider"],
        "interpretation": "VaR-style and CVaR-style values are model estimates for review, not forecasts or guarantees.",
        "estimated_adverse_day_loss": py::round2(risk.total * risk.var / 100.0), "estimated_cvar_loss": py::round2(risk.total * risk.cvar / 100.0),
    });
    let mut actions = vec!["no_action"];
    if breaches.contains(&"position_weight_above_threshold") { actions.push("reduce_concentration"); }
    if breaches.contains(&"cash_below_threshold") { actions.push("raise_cash"); }
    if risk.var > 0.0 { actions.push("review_risk_budget"); }
    let finding = review::ask(config, state, Review {
        step: "portfolio_risk_engine", summary: "Portfolio risk reviewed with deterministic fixture market data.", prompt: PROMPT,
        context: json!({
            "deterministic_risk_metrics": {
                "total_value": risk.total, "cash_weight_pct": risk.cash_weight, "largest_position_weight_pct": risk.largest,
                "annualized_volatility_pct": risk.volatility, "var_pct": risk.var, "cvar_pct": risk.cvar, "policy_violations": violations,
                "screening_threshold_flags": flags, "risk_methodology": methodology, "policy_results": results,
            },
            "holdings": risk.holdings, "risk_policy": policy, "risk_policy_provenance": provenance, "market_source_refs": market["source_refs"],
            "review_constraints": ["Do not change deterministic portfolio metrics.", "Do not recommend trades or money movement.",
                                   "Keep candidate actions review-only and human-approved."],
        }),
        fallback: json!({}),
    })?;
    let profile = &context["customer_profile_status"];
    let suitability = if profile["status"] == "complete" {
        "Customer objectives and constraints were supplied; suitability still requires current holdings, tax-lot basis, other-account coverage, and qualified human review."
    } else {
        "Allocation appropriateness cannot be assessed without the customer's purpose, time horizon, liquidity needs, risk tolerance, and tax context."
    };
    Ok(json!({
        "base_currency": context["portfolio"].get("base_currency").cloned().unwrap_or(json!("USD")),
        "total_value": risk.total, "cash": risk.cash, "cash_weight_pct": py::round2(risk.cash_weight), "holdings": risk.holdings,
        "largest_position_weight_pct": risk.largest, "largest_position": risk.largest_position(),
        "annualized_volatility_pct": py::round2(risk.volatility), "var_pct": py::round2(risk.var), "cvar_pct": py::round2(risk.cvar),
        "risk_methodology": methodology, "risk_policy": policy, "risk_policy_provenance": provenance, "policy_results": results,
        "policy_violations": violations, "screening_threshold_flags": flags,
        "suitability_assessment": {"status": profile["status"], "missing_fields": profile["missing_fields"], "reason": suitability},
        "candidate_actions": actions, "review_only": true, "actor_finding": finding,
        "warnings": ["risk_metrics_are_review_estimates_not_trade_instructions"],
    }))
}

pub fn risk_review(config: &Value, state: &mut Value) -> Result<Value> {
    let work = state["workflow"].clone();
    let (context, market, risk) = (&work["portfolio_context_loader"], &work["portfolio_market_data_loader"], &work["portfolio_risk_engine"]);
    let provenance = &context["risk_policy_provenance"];
    let gaps = [
        (!truthy(&context["holding_count"]), "No portfolio holdings were available for risk review."),
        (market["provider"] == FIXTURE, "Market prices are deterministic fixtures and need live/source verification for production use."),
        (!truthy(&context["risk_policy"]), "No explicit risk policy was provided for threshold review."),
        (truthy(&context["customer_profile_status"]["missing_fields"]), "Customer investment objectives and constraints are incomplete; suitability is not assessable."),
        (provenance["customer_specific"] != true && truthy(&risk["screening_threshold_flags"]),
         "Thresholds are unverified screening limits, not customer-specific policy violations."),
    ];
    let largest = &risk["largest_position"];
    let instrument = text(&largest["instrument_type"]);
    let concentration = if FUNDS.contains(&instrument.as_str()) {
        format!("{} is classified as a {instrument} and represents substantial fund/strategy concentration, not a single-company holding.", text(&largest["symbol"]))
    } else {
        "Instrument type for the largest position is not verified from supplied holdings.".into()
    };
    let context_for_review = json!({
        "portfolio_context_loader": select(context, &["holding_count", "portfolio_source_refs", "customer_profile_status", "risk_policy", "risk_policy_provenance"]),
        "portfolio_market_data_loader": select(market, &["provider", "source_refs", "warnings"]),
        // The deterministic result only: the earlier reviewer's prose would repeat model output.
        "portfolio_risk_engine": select(risk, &["total_value", "cash_weight_pct", "largest_position_weight_pct", "largest_position",
            "annualized_volatility_pct", "var_pct", "cvar_pct", "policy_violations", "screening_threshold_flags", "warnings"]),
        "review_constraints": ["Do not change portfolio values, weights, volatility, VaR, CVaR, or policy-violation math.",
                               "Do not recommend executing trades, reallocations, or money movement.",
                               "Only identify review questions, evidence gaps, and risk interpretation notes."],
    });
    let symbols = list(&risk["holdings"]).iter().map(|h| text(&h["symbol"]));
    let found = Findings {
        key_findings: vec![
            format!("Portfolio total value is {}.", money(&risk["total_value"])),
            format!("Largest position weight is {}% with cash weight {}%.", text(&risk["largest_position_weight_pct"]), text(&risk["cash_weight_pct"])),
            concentration,
        ],
        review_questions: &["Does the risk policy reflect the user's current investment objective and constraints?",
                            "Do fixture market prices need replacement with verified live market evidence before decision use?",
                            "Are any screening-threshold breaches intentional exceptions under a documented customer policy?"],
        evidence_gaps: gaps.into_iter().filter_map(|(open, gap)| open.then(|| gap.to_owned())).collect(),
        risk_flags: ["policy_violations", "screening_threshold_flags", "warnings"].iter().flat_map(|k| strings(&risk[*k])).collect(),
        next_steps: &["Verify portfolio holdings, cash, and market prices against source account evidence.",
                      "Have a human reviewer verify policy provenance and evaluate any threshold flags before an allocation decision."],
        source_refs: refs(strings(&market["source_refs"]).into_iter().chain(symbols).chain(strings(&context["portfolio_source_refs"]))
            .chain([py::text_or_empty(&provenance["source_ref"])])),
    };
    review::artifact(config, state, "portfolio_llm_reviewer",
        "Portfolio LLM reviewer interpreted deterministic risk metrics, policy thresholds, source gaps, and human review questions.",
        PROMPT, context_for_review, found)
}

pub fn load(state: &Value) -> Value {
    context(&state["inputs"], &documents(state))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Value {
        json!({"portfolio": {"cash": 50000, "holdings": [
            {"symbol": "spy", "quantity": 180, "asset_class": "equity"}, {"symbol": "AGG", "quantity": 300, "asset_class": "rates"},
            {"symbol": "ZZZ", "quantity": 1, "asset_class": "equity", "instrument_type": "stock"}]},
            "risk_policy": {"max_single_name_weight_pct": 45, "min_cash_pct": 5}})
    }

    #[test]
    fn weights_and_risk_follow_the_holdings() {
        let context = context(&sample(), &[]);
        assert_eq!(context["symbols"], json!(["AGG", "SPY", "ZZZ"]));
        assert_eq!(context["risk_policy_provenance"]["status"], "screening_threshold");
        let risk = Risk::new(&context, &market_data(&context, &json!("now")));
        assert_eq!(risk.total, 90000.0 + 30000.0 + 50000.0 + fixture_price("ZZZ"));
        assert_eq!(risk.largest_position().unwrap()["symbol"], "SPY");
        assert_eq!(risk.holdings[2]["concentration_category"], "single_company_concentration");
        assert_eq!(risk.cvar, risk.var * 1.25);
    }

    #[test]
    fn a_portfolio_file_wins_over_the_input() {
        let file = json!({"source_ref": "p.json", "data": {"portfolio": {"holdings": [{"symbol": "GLD", "quantity": 1}]}}});
        let context = context(&sample(), &[file]);
        assert_eq!((&context["symbols"], &context["portfolio_source_refs"]), (&json!(["GLD"]), &json!(["p.json"])));
    }

    #[test]
    fn an_empty_portfolio_has_no_risk() {
        let context = context(&json!({}), &[]);
        assert_eq!(context["warnings"], json!(["no_portfolio_holdings_detected"]));
        let risk = Risk::new(&context, &json!({}));
        assert_eq!((risk.total, risk.largest, risk.var), (0.0, 0.0, 0.0));
        assert!(risk.largest_position().is_none());
    }
}
