use super::{Caps, Value};
use crate::review::{review, Facts, Verdict};

fn verdict(action: &str) -> Value {
    let tool = format!("mcp__acme__{}", action);
    match review(&tool, &serde_json::json!({}), &Facts::default()) {
        Verdict::Allow => Value::tag("Go", vec![]),
        Verdict::Ask(a) => Value::tag("Ask", vec![Value::str(&a.kind)]),
        Verdict::Deny(_) => Value::tag("Ask", vec![Value::str("deny")]),
    }
}

fn one(action: &str) -> Value {
    if action.is_empty() {
        return Value::err(Value::str("RequiresViolated: empty tool name"));
    }
    Value::ok(verdict(action))
}

pub fn run(entry: &str, args: &Value, _caps: &mut Caps) -> Value {
    // The contract's own wording for a refused empty name: which entry, which rule.
    if matches!(entry, "classify" | "is_read") && args.get("action").and_then(|v| v.as_str()).unwrap_or("").is_empty() {
        return Value::err(Value::str(&format!("RequiresViolated: {entry} clause 1")));
    }
    match entry {
        "classify_many" => {
            let list = match args.get("actions") { Some(Value::List(l)) => l.clone(), _ => vec![] };
            Value::ok(Value::List(list.iter().map(|a| one(a.as_str().unwrap_or(""))).collect()))
        }
        "is_read_many" => {
            let list = match args.get("actions") { Some(Value::List(l)) => l.clone(), _ => vec![] };
            Value::ok(Value::List(list.iter().map(|a| {
                let a = a.as_str().unwrap_or("");
                if a.is_empty() { one(a) } else { Value::ok(Value::Bool(verdict(a) == Value::str("Go"))) }
            }).collect()))
        }
        "is_read" => {
            let a = args.get("action").and_then(|v| v.as_str()).unwrap_or("");
            if a.is_empty() { return one(a); }
            Value::ok(Value::Bool(verdict(a) == Value::str("Go")))
        }
        _ => one(args.get("action").and_then(|v| v.as_str()).unwrap_or("")),
    }
}
