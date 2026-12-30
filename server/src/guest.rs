//! What somebody sees who was given a link: one project, and nothing that says more about the computers or T3 than its page shows.
//! Everything is named here that goes out. What is new on the board stays inside until it is added.
use serde_json::{Map, Value, json};
use std::collections::HashMap;

fn only(v: &Value, keys: &[&str]) -> Map<String, Value> {
    keys.iter().filter_map(|k| Some((k.to_string(), v.get(*k)?.clone()))).collect()
}
fn list(v: &Value) -> impl Iterator<Item = &Value> {
    v.as_array().into_iter().flatten()
}

pub fn state(all: &Value, project: &Value, until: i64) -> Value {
    let key = &project["key"];
    let ours = || list(&all["agents"]).filter(|a| &a["project"] == key);
    // A thread's ID leads into T3. Out here an agent is only its number.
    let names: HashMap<&str, String> = ours().filter_map(|a| Some((a["id"].as_str()?, format!("A{}", a["n"])))).collect();
    let name = |id: &Value| id.as_str().and_then(|id| names.get(id));
    let agents: Vec<_> = ours().map(|a| {
        let mut out = only(a, &["n", "project", "machine", "title", "native", "model", "state", "flag", "leads", "now", "short", "detail", "uses", "waits", "issues",
            "began", "started", "changed", "said", "closed", "how", "steps", "memory", "kind"]);
        out.insert("id".into(), json!(name(&a["id"])));
        if let Some(parent) = name(&a["parent"]) {
            out.insert("parent".into(), json!(parent));
        }
        if a.get("opener").is_some() {
            out.insert("opener".into(), json!(name(&a["opener"]).map_or("another", |n| n)));
        }
        out
    }).collect();
    let machines: Vec<_> = list(&all["machines"]).map(|m| {
        let mut out = only(m, &["id", "name", "kind", "seen", "load"]);
        out.insert("jobs".into(), if &m["jobs_for"] == key { m["jobs"].clone() } else { json!([]) });
        out.insert("clashes".into(), list(&m["clashes"]).filter_map(|c| {
            let who: Vec<_> = list(&c["who"]).filter_map(name).collect();
            (who.len() == 2).then(|| json!({"who": who, "files": c["files"], "sure": c["sure"], "told": list(&c["told"]).filter(|n| ours().any(|a| a["n"] == **n)).collect::<Vec<_>>()}))
        }).collect());
        out
    }).collect();
    let releases: Vec<_> = list(&all["releases"]).filter(|r| &r["project"] == key).map(|r| {
        let mut out = only(r, &["project", "version", "phase", "fixed", "since", "note", "sha", "live_at", "checks", "tested", "passed"]);
        out.insert("items".into(), list(&r["items"]).map(|i| only(i, &["issue", "title", "state", "agent", "found", "missed"])).collect::<Vec<_>>().into());
        out
    }).collect();
    let branches: Vec<_> = list(&all["branches"]).filter(|b| &b["project"] == key).map(|b| {
        let mut out = only(b, &["project", "name", "ahead", "behind", "since", "last", "issues", "title", "loose", "agent", "closed", "says"]);
        if !ours().any(|a| a["n"] == b["agent"]) {
            out.remove("agent");
        }
        out
    }).collect();
    json!({"now": all["now"], "until": until, "projects": [project], "agents": agents, "machines": machines, "releases": releases, "branches": branches})
}

/// The log's entries come from the database for this project alone. Who did it is said only of agents.
pub fn log(entries: &[Value]) -> Value {
    entries.iter().map(|e| {
        let mut out = only(e, &["id", "at", "utc", "thing", "kind", "name", "text"]);
        if e["who"].as_str().is_some_and(|w| w.starts_with('A')) {
            out.insert("who".into(), e["who"].clone());
        }
        out
    }).collect::<Vec<_>>().into()
}
