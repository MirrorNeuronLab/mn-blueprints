//! The frozen case graph (`case/case_graph.json`): sources, the matter's
//! parties and transaction references, correspondents and amounts, each edge
//! cited to the exact passage it came from. The same facts go into Membrane
//! as relations, so retrieval can expand through them.
use crate::{memory, store};
use anyhow::{Context, Result, ensure};
use regex::Regex;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::LazyLock;

pub const GRAPH: &str = "case/case_graph.json";
static AMOUNT: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?:USD|\$)\s?([0-9]{1,3}(?:,[0-9]{3})+|[0-9]+)(?:\.([0-9]{2}))?").unwrap());
static ADDRESS: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"[A-Za-z0-9._%+-]+@[A-Za-z0-9.-]+\.[A-Za-z]{2,}").unwrap());

fn key(kind: &str, label: &str) -> String {
    format!("{kind}:{}", label.trim().to_lowercase())
}

#[derive(Default)]
struct Graph {
    nodes: BTreeMap<String, Value>,
    edges: BTreeMap<String, Value>,
    citations: BTreeSet<(String, String)>,
}

impl Graph {
    fn node(&mut self, id: &str, kind: &str, label: &str) {
        self.nodes.entry(id.to_owned()).or_insert_with(|| json!({"node_id": id, "kind": kind, "label": label}));
    }
    fn edge(&mut self, from: &str, relation: &str, to: &str, passage: &str) {
        let id = store::sha256(format!("{from}\u{0}{relation}\u{0}{to}").as_bytes())[..16].to_owned();
        self.edges.entry(id.clone()).or_insert_with(|| json!({"edge_id": id, "source": from, "relation": relation, "target": to}));
        self.citations.insert((id, passage.to_owned()));
    }
}

fn amount(caps: &regex::Captures) -> String {
    let whole = caps[1].replace(',', "");
    format!("USD {whole}.{}", caps.get(2).map_or("00", |m| m.as_str()))
}

/// Build the graph from the inventory's chunks; return its reference and the
/// question-drafting request for the next step.
pub fn build(config: &Value, inventory_ref: &Value) -> Result<Value> {
    let inventory = store::read(inventory_ref, "json")?;
    let matter = &inventory["matter"];
    let names = |field: &str| -> Vec<String> {
        matter[field].as_array().into_iter().flatten().filter_map(|v| v.as_str()).map(str::to_owned).collect()
    };
    let (parties, refs) = (names("parties"), names("transaction_refs"));
    let mut graph = Graph::default();
    let mut passages = Vec::new();
    let mut notes = Vec::new();
    let mut catalog = Vec::new();
    for source in inventory["sources"].as_array().into_iter().flatten().filter(|s| s["status"] == "ingested") {
        for document in source["documents"].as_array().into_iter().flatten() {
            let doc_id = document["source"].as_str().context("document source")?;
            let doc_node = key("source", doc_id);
            graph.node(&doc_node, "source", doc_id);
            catalog.push(json!({"source_id": doc_id, "title": document["title"], "fields": document["fields"]}));
            let ids: Vec<String> = document["items"].as_array().into_iter().flatten()
                .filter_map(|v| v.as_str().map(str::to_owned)).collect();
            let items = memory::read(&ids)?;
            let mut relations = BTreeSet::new();
            for item in &items {
                let passage = item["id"].as_str().context("item id")?;
                let text = item["text"].as_str().unwrap_or("");
                let span = &item["raw"]["span"];
                passages.push(json!({"passage_id": passage, "source_id": doc_id,
                    "start": span["start"], "end": span["end"], "first_line": span["first_line"],
                    "last_line": span["last_line"], "text_sha256": store::sha256(text.as_bytes())}));
                let lower = text.to_lowercase();
                let mut mention = |kind: &str, label: &str, relations: &mut BTreeSet<(String, String, String)>| {
                    let node = key(kind, label);
                    graph.node(&node, kind, label);
                    graph.edge(&doc_node, "mentions", &node, passage);
                    relations.insert((doc_node.clone(), "mentions".into(), node));
                };
                for label in parties.iter().chain(&refs) {
                    if lower.contains(&label.to_lowercase()) {
                        let kind = if refs.contains(label) { "transaction" } else { "party" };
                        mention(kind, label, &mut relations);
                    }
                }
                for caps in AMOUNT.captures_iter(text) {
                    mention("amount", &amount(&caps), &mut relations);
                }
            }
            let first = items.first().and_then(|i| i["id"].as_str()).unwrap_or_default().to_owned();
            for (field, relation) in [("from", "sent"), ("to", "received"), ("cc", "received")] {
                let Some(value) = document["fields"][field].as_str() else { continue };
                for address in ADDRESS.find_iter(value) {
                    let person = key("person", address.as_str());
                    graph.node(&person, "person", address.as_str());
                    let (a, b) = if relation == "sent" { (person.clone(), doc_node.clone()) } else { (doc_node.clone(), person.clone()) };
                    graph.edge(&a, relation, &b, &first);
                    relations.insert((a, relation.into(), b));
                }
            }
            if !relations.is_empty() {
                notes.push(json!({"kind": "observation", "author": "case_index_builder",
                    "title": format!("Entities in {doc_id}"),
                    "text": format!("{doc_id} relates to: {}", relations.iter().map(|(_, r, t)| format!("{r} {t}")).collect::<Vec<_>>().join("; ")),
                    "links": ids.iter().map(|id| json!({"type": "derived_from", "to": id})).collect::<Vec<_>>(),
                    "relations": relations.iter().map(|(s, r, t)| json!({"source": s, "relation": r, "target": t})).collect::<Vec<_>>(),
                    "tags": ["case_graph"], "job_wide": true}));
            }
        }
    }
    memory::note(&notes)?;
    let citations: Vec<Value> = graph.citations.iter().map(|(e, p)| json!({"edge_id": e, "passage_id": p})).collect();
    let nodes: Vec<Value> = graph.nodes.into_values().collect();
    let edges: Vec<Value> = graph.edges.into_values().collect();
    let tables = json!({"graph_nodes": nodes, "graph_edges": edges, "graph_passages": passages, "graph_citations": citations});
    let digest = store::sha256(tables.to_string().as_bytes());
    let mut document = json!({"schema_version": "mn.litigation.case_graph.v1",
        "graph_snapshot": [{"graph_sha256": digest, "source_inventory_sha256": inventory_ref["sha256"],
            "node_count": nodes.len(), "edge_count": edges.len(), "passage_count": passages.len()}]});
    for (k, v) in tables.as_object().unwrap() {
        document[k] = v.clone();
    }
    ensure!(!passages.is_empty(), "the case graph has no passages");
    let reference = store::commit(GRAPH, "json", &document)?;
    Ok(json!({"inventory": inventory_ref, "graph": reference, "graph_sha256": digest,
        "node_count": nodes.len(), "edge_count": edges.len(),
        "request": question_request(config, matter, &catalog, &nodes)}))
}

/// The structured-model request for the draft-questions step.
fn question_request(config: &Value, matter: &Value, catalog: &[Value], nodes: &[Value]) -> Value {
    let max = config["rounds"]["max_review_questions"].as_u64().unwrap_or(8);
    json!({
        "system": "You draft investigation questions for a litigation review team. Ask only questions that the listed case sources could answer. Do not infer intent, fraud or liability. Return JSON that matches the schema.",
        "prompt": {
            "task": "draft_case_questions",
            "goal": config["goal"], "supervisor_instructions": config["supervisor_instructions"],
            "matter": {"title": matter["title"], "intended_decision": matter["intended_decision"],
                "issues": matter["issues"], "parties": matter["parties"], "transaction_refs": matter["transaction_refs"]},
            "sources": catalog.iter().take(200).collect::<Vec<_>>(),
            "entities": nodes.iter().filter(|n| n["kind"] != "source").take(200).collect::<Vec<_>>(),
            "max_questions": max,
        }
    })
}
