//! The MCP server: three small tools, no session. Speaks both the handshake of the older
//! protocol versions and the one without (2026-07-28), over plain JSON answers.
use crate::{Fault, store::{PHASES, Store, slug}};
use serde_json::{Value, json};

const NEW: &str = "2026-07-28";
/// Seconds after which a computer counts as gone. The page has the same number.
const LOST: i64 = 150;
const OLD: [&str; 3] = ["2025-11-25", "2025-06-18", "2025-03-26"];

fn guide(site: &str) -> String {
    format!("The owner watches {site} to see who does what in every project. Call `now` with one plain line, and the same in a few words, when you start, when your work changes and when you finish or get stuck. That is all most agents need. Threads and who started them are recorded without you.")
}

/// Kept short on purpose: every agent carries these in its context.
fn tools(machines: &[String]) -> Value {
    let int = json!({"type": "integer"});
    let project = json!({"type": "string", "description": "Default: yours"});
    json!([
        {
            "name": "now",
            "description": "Tell the owner in one plain line what is new in what you do. Replaces your last line. Call at the start, on a change, and at the end or when stuck. The steps of a release are recorded without you. Not from subagents inside your own process.",
            "inputSchema": {"type": "object", "additionalProperties": false, "required": ["text", "short"], "properties": {
                "text": {"type": "string", "description": "Up to 160 characters, no jargon, not your own number or title. When done: what changed, what you checked, what is open"},
                "short": {"type": "string", "description": "The same in 2 to 4 words, for a small card: Cutting dive clips"},
                "state": {"enum": ["working", "blocked", "done"], "description": "blocked = you need the owner"},
                "detail": {"type": "string", "description": "Optional: what is found, open or decided"},
                "issues": {"type": "array", "items": int},
                "waits_for": {"type": "string", "description": "Agent you cannot go on without, such as A12"},
                "on": {"enum": machines, "description": "Computer doing the work, if not yours"},
                "coordinator": {"type": "string", "description": "Only if you are in charge of something others work on: what, e.g. releases. Say it once. Empty = no longer"},
                "icon": {"type": "string", "description": "Only if asked for: name of the icon, then what you are in 1 to 3 words"},
                "me": {"type": "string", "description": "A T3 thread id or a number like A4, only if asked for"}
            }},
            "annotations": {"readOnlyHint": false, "destructiveHint": false, "idempotentHint": true, "openWorldHint": false}
        },
        {
            "name": "release",
            "description": "Plan what goes into a release of your project, and say how far it is. Where a watcher follows git and the checks, that part is recorded by itself.",
            "inputSchema": {"type": "object", "additionalProperties": false, "properties": {
                "version": {"type": "integer", "description": "Default: the next one. Once its checks run, what is added goes into the one after"},
                "add": {"type": "array", "items": {"type": "object", "additionalProperties": false, "properties": {
                    "issue": int, "title": {"type": "string"}, "by": {"type": "string", "description": "Agent such as A12, default you"},
                    "state": {"enum": ["planned", "working", "ready"]}}}},
                "drop": {"type": "array", "items": int, "description": "Issue numbers"},
                "note": {"type": "string", "description": "One line for the owner, e.g. what holds it up"},
                "phase": {"enum": PHASES, "description": "live = everything in it is out"},
                "project": project,
                "me": {"type": "string"}
            }},
            "annotations": {"readOnlyHint": false, "destructiveHint": false, "idempotentHint": true, "openWorldHint": false}
        },
        {
            "name": "board",
            "description": "Read the board of your project: who is in charge, who works on what, next release. With id (A12 or v154), everything about that one and what happened to it. id log = all that happened.",
            "inputSchema": {"type": "object", "additionalProperties": false, "properties": {
                "id": {"type": "string"}, "project": {"type": "string", "description": "Default: yours. all = every project"}}},
            "annotations": {"readOnlyHint": true, "openWorldHint": false}
        }
    ])
}

fn ago(now: i64, then: &Value) -> String {
    match then.as_i64().map(|t| (now - t).max(0) / 60) {
        None => "never".into(),
        Some(m) if m < 60 => format!("{m} min ago"),
        Some(m) if m < 48 * 60 => format!("{} h ago", m / 60),
        Some(m) => format!("{} days ago", m / 1440),
    }
}
fn list(v: &Value) -> impl Iterator<Item = &Value> {
    v.as_array().into_iter().flatten()
}
fn word(v: &Value) -> &str {
    v.as_str().unwrap_or("")
}

fn release_line(now: i64, r: &Value) -> String {
    let items: Vec<_> = list(&r["items"]).map(|i| {
        let name = i["issue"].as_i64().map_or_else(|| word(&i["title"]).to_string(), |n| format!("#{n}"));
        if i["state"] == "merged" || i["state"] == "live" { name } else {
            let times = i["missed"].as_array().filter(|m| m.len() > 1).map(|m| format!(", missed {} releases", m.len())).unwrap_or_default();
            format!("{name} ({}{times})", word(&i["state"]))
        }
    }).collect();
    let note = r["note"].as_str().map(|n| format!(". {n}")).unwrap_or_default();
    format!("v{} {} {}: {}{note}", r["version"], word(&r["phase"]), ago(now, &r["since"]), if items.is_empty() { "empty".into() } else { items.join(", ") })
}

fn agent_line(now: i64, s: &Value, a: &Value) -> String {
    let state = a["flag"].as_str().unwrap_or(word(&a["state"]));
    let quiet = list(&s["machines"]).any(|m| m["id"] == a["machine"] && now - m["seen"].as_i64().unwrap_or(0) > LOST);
    let state = if quiet && state == "working" { "not heard from" } else { state };
    let says = a["now"].as_str().map(|n| format!(": {n} ({})", ago(now, &a["said"]))).unwrap_or_default();
    let waits = a["waits"].as_i64().map(|n| format!(", waits for A{n}")).unwrap_or_default();
    let leads = a["leads"].as_str().map(|l| format!(", in charge of {l}")).unwrap_or_default();
    format!("A{} {} {state}{waits}{leads}, {}{says}", a["n"], word(&a["machine"]), word(&a["title"]))
}

fn board(s: &Value, project: Option<&str>, id: Option<&str>) -> Result<String, String> {
    let now = s["now"].as_i64().unwrap_or(0);
    let mine = |v: &&Value| project.is_none_or(|p| v["project"] == p);
    if let Some(id) = id {
        let n = id.get(1..).and_then(|n| n.parse::<i64>().ok());
        if id.starts_with(['v', 'V']) {
            let r = list(&s["releases"]).filter(mine).find(|r| r["version"].as_i64() == n).ok_or(format!("No release {id}."))?;
            let mut out = release_line(now, r);
            for i in list(&r["items"]) {
                let issue = i["issue"].as_i64().map(|n| format!("#{n} ")).unwrap_or_default();
                let by = i["agent"].as_i64().map(|n| format!(", A{n}")).unwrap_or_default();
                let missed = crate::nudge::missed(i).map(|m| format!(", {m}")).unwrap_or_default();
                out += &format!("\n- {issue}{} [{}{by}{missed}]", word(&i["title"]), word(&i["state"]));
            }
            return Ok(out);
        }
        let a = list(&s["agents"]).find(|a| a["n"].as_i64() == n || a["id"] == id).ok_or(format!("{id} is no longer on the board."))?;
        let env = list(&s["machines"]).find(|m| m["id"] == a["machine"]).map_or("", |m| word(&m["env"]));
        let mut out = format!("{}\nproject {}\nthread {}\nT3 environment {env}\nmodel {}", agent_line(now, s, a), word(&a["project"]), word(&a["id"]), word(&a["model"]));
        if let Some(p) = list(&s["agents"]).find(|p| p["id"] == a["parent"] && p["id"].is_string()) {
            out += &format!("\nsent by A{} {}", p["n"], word(&p["title"]));
        }
        if let Some(d) = a["detail"].as_str() {
            out += &format!("\n{d}");
        }
        return Ok(out);
    }
    let mut out = vec![];
    for p in list(&s["projects"]).filter(|p| project.is_none_or(|k| p["key"] == k)) {
        let of = |v: &&Value| v["project"] == p["key"];
        let all: Vec<_> = list(&s["releases"]).filter(of).collect();
        let live = all.iter().position(|r| r["phase"] == "live").unwrap_or(all.len());
        let mut lines: Vec<_> = all[..live].iter().rev().map(|r| release_line(now, r)).collect();
        lines.extend(all.get(live).map(|r| format!("v{} is live, {}", r["version"], ago(now, &r["live_at"]))));
        lines.extend(list(&s["agents"]).filter(of).filter(|a| a["state"] == "working" || a["flag"] == "blocked" || a["leads"].is_string()).map(|a| agent_line(now, s, a)));
        if project.is_some() || !lines.is_empty() {
            out.push(format!("{} ({})", word(&p["name"]), word(&p["key"])));
            out.append(&mut lines);
        }
    }
    if out.is_empty() { Err(format!("Nothing on the board{}.", project.map(|p| format!(" for {p}")).unwrap_or_default())) } else { Ok(out.join("\n")) }
}

/// Who asks: the computer by its key, the thread and its project as the bridge there says.
pub struct Caller<'a> {
    pub machine: &'a str,
    pub agent: Option<&'a str>,
    pub project: Option<&'a str>,
}

async fn call(store: &Store, who: &Caller<'_>, name: &str, a: &Value) -> Result<Result<String, String>, Fault> {
    let me = a["me"].as_str().filter(|m| !m.is_empty()).or(who.agent);
    // For somebody else, by the number everybody knows it by.
    let id = match me.and_then(|m| m.strip_prefix('A')?.parse::<i32>().ok()) {
        Some(n) => match store.numbered(n).await? {
            Some(id) => Some(id),
            None => return Ok(Err(format!("There is no A{n}."))),
        },
        None => me.map(str::to_string),
    };
    let me = id.as_deref();
    if name == "now" {
        return Ok(match me {
            _ if word(&a["text"]).trim().is_empty() => Err("text is missing.".into()),
            None => Err("Pass me = your T3 thread id. In a shell: echo $T3CODE_THREAD_ID".into()),
            Some(id) if id.len() > 400 => Err("That is not a thread id.".into()),
            Some(id) => store.now(who.machine, id, who.agent, who.project, a).await?,
        });
    }
    let project = match (slug(&a["project"]), me) {
        (Some(p), _) => Some(p),
        (None, Some(id)) => store.project_of(id).await?.or(who.project.map(str::to_string)),
        _ => None,
    };
    Ok(match (name, project) {
        ("release", None) => Err("Pass project, the name of its repository.".into()),
        ("release", Some(project)) => match store.release(me, &project, a).await? {
            Ok((v, later)) => {
                let s = store.state().await?;
                let line = |v: i32| list(&s["releases"]).find(|r| r["project"] == *project && r["version"].as_i64() == Some(v.into())).map(|r| release_line(s["now"].as_i64().unwrap_or(0), r));
                let mut out = line(v).unwrap_or_else(|| "ok".into());
                if let Some(later) = later {
                    out += &format!("\nThe checks of v{v} have begun, so what is not in it waits for v{later}.\n{}", line(later).unwrap_or_default());
                }
                Ok(out)
            }
            Err(e) => Err(e),
        },
        ("board", project) => {
            let (project, id) = (project.as_deref().filter(|p| *p != "all"), a["id"].as_str().map(str::trim).filter(|i| !i.is_empty()));
            let state = store.state().await?;
            if id == Some("icons") {
                return Ok(Ok(crate::kinds::shelf(&state, project, me)));
            }
            // The log knows also who has long left the board.
            let thing = id.filter(|i| *i != "log").map(str::to_uppercase).map(|i| i.replace('V', "v"));
            let mut told = vec![];
            for e in if id.is_some() { store.log(project, thing.as_deref(), None, if thing.is_some() { 15 } else { 60 }).await? } else { vec![] } {
                let about = if thing.is_some() { String::new() } else { format!("{} ", word(&e["thing"])) };
                let who = e["who"].as_str().filter(|w| *w != e["thing"]).map(|w| format!(" [{w}]")).unwrap_or_default();
                told.push(format!("- {} UTC {about}{}{who}", word(&e["utc"]), word(&e["text"])));
            }
            match if id == Some("log") { Ok(String::new()) } else { board(&state, project, id) } {
                Err(e) if told.is_empty() => Err(e),
                Err(e) => Ok(format!("{e}\n{}", told.join("\n"))),
                Ok(text) if told.is_empty() => Ok(text),
                Ok(text) => Ok(format!("{text}\n{}", told.join("\n")).trim_start().to_string()),
            }
        }
        _ => Err(format!("There is no tool {name}.")),
    })
}

/// One JSON-RPC message in, the HTTP status and at most one message out.
pub async fn answer(store: &Store, site: &str, who: &Caller<'_>, version: Option<&str>, m: &Value) -> Result<(u16, Option<Value>), Fault> {
    let Some(method) = m["method"].as_str() else {
        // An answer to something we never asked, or not a message at all.
        return Ok((if m["result"].is_object() || m["error"].is_object() { 202 } else { 400 }, None));
    };
    if m["id"].is_null() {
        return Ok((202, None));
    }
    let fail = |status: u16, code: i32, text: &str, data: Value| {
        Ok((status, Some(json!({"jsonrpc": "2.0", "id": m["id"], "error": {"code": code, "message": text, "data": data}}))))
    };
    let p = &m["params"];
    let stated = p["_meta"]["io.modelcontextprotocol/protocolVersion"].as_str();
    let supported = json!([[NEW].as_slice(), &OLD].concat());
    if method != "initialize" {
        if let (Some(a), Some(b)) = (stated, version) && a != b {
            return fail(400, -32020, "MCP-Protocol-Version differs from the message", Value::Null);
        }
        if let Some(v) = stated.or(version) && v != NEW && !OLD.contains(&v) {
            return fail(400, -32022, "Unsupported protocol version", json!({"supported": supported}));
        }
    }
    let info = json!({"name": "coordination", "version": env!("CARGO_PKG_VERSION")});
    let capabilities = json!({"tools": {}});
    let mut result = match method {
        "initialize" => {
            let asked = word(&p["protocolVersion"]);
            let version = if OLD.contains(&asked) { asked } else { OLD[0] };
            json!({"protocolVersion": version, "capabilities": capabilities, "serverInfo": info, "instructions": guide(site)})
        }
        "server/discover" => json!({"supportedVersions": supported, "capabilities": capabilities, "instructions": guide(site)}),
        "ping" => json!({}),
        "tools/list" => json!({"tools": tools(&store.machines().await?)}),
        "tools/call" => {
            let (mut text, wrong) = match call(store, who, word(&p["name"]), &p["arguments"]).await? {
                Ok(t) => (t, false),
                Err(t) => (t, true),
            };
            if let Some(id) = who.agent.or(p["arguments"]["me"].as_str().filter(|m| !m.is_empty())) && let Some(question) = store.asks(id).await? {
                text += &format!("\n{question}");
            }
            json!({"content": [{"type": "text", "text": text}], "isError": wrong})
        }
        _ => return fail(if stated.is_some() { 404 } else { 200 }, -32601, "Method not found", Value::Null),
    };
    if stated == Some(NEW) || method == "server/discover" {
        result["resultType"] = json!("complete");
        result["_meta"] = json!({"io.modelcontextprotocol/serverInfo": info});
        // Required on what a client may keep. Codex refuses the whole server without it.
        if method != "tools/call" {
            result["ttlMs"] = json!(3_600_000);
            result["cacheScope"] = json!("private");
        }
    }
    Ok((200, Some(json!({"jsonrpc": "2.0", "id": m["id"], "result": result}))))
}
