use serde_json::{Value, json};
use std::{fs, process::ExitCode};

wit_bindgen::generate!({world: "publication", generate_all});
use mirror_neuron::run::artifacts;

fn publish(message: &Value) -> Result<Value, String> {
    let outputs = message
        .get("step_input")
        .or_else(|| message.get("outputs"))
        .unwrap_or(message)
        .as_object()
        .ok_or("finalize step did not supply outputs")?;
    let result = outputs
        .get("result")
        .filter(|value| value.is_object())
        .ok_or("finalize step did not supply collaboration evidence")?;
    let files = outputs
        .get("artifact_refs")
        .and_then(Value::as_object)
        .ok_or("finalize step did not supply artifact receipts")?;
    if files.len() != 2
        || !["peer_exchange.json", "mcp_exchange.sqlite3"]
            .iter()
            .all(|name| files.get(*name).is_some_and(|value| value["path"] == *name))
    {
        return Err("invalid MCP collaboration artifact receipts".to_owned());
    }
    artifacts::publish(&serde_json::to_string(files).map_err(|err| err.to_string())?)?;
    Ok(json!({"outputs":{"result":result},"artifacts":[],"metrics":{},"status":"completed"}))
}

fn execute() -> Result<Value, String> {
    let bytes = fs::read("/job/mirror_neuron_input.json").map_err(|err| err.to_string())?;
    let message = serde_json::from_slice(&bytes).map_err(|err| err.to_string())?;
    publish(&message)
}

fn main() -> ExitCode {
    match execute() {
        Ok(result) => {
            println!("{result}");
            ExitCode::SUCCESS
        }
        Err(err) => {
            eprintln!("{err}");
            ExitCode::FAILURE
        }
    }
}
