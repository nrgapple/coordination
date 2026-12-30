//! Says in plain words what an entry of the log means.
use serde_json::Value;

fn word(v: &Value) -> &str {
    v.as_str().unwrap_or("")
}

/// None for what is of no interest by itself, such as an agent's turn that began while it was already working.
pub fn tell(e: &Value) -> Option<String> {
    let (was, now, name) = (&e["was"], &e["now"], word(&e["name"]));
    let changed = |key: &str| now.get(key).is_some();
    let mut said: Vec<String> = vec![];
    match (word(&e["kind"]), now.is_null(), was.is_null()) {
        ("agent", _, true) => said.push("Started".into()),
        ("agent", ..) => {
            if changed("closed") {
                said.push(match word(&now["how"]) { "deleted" => "Deleted in T3", "archived" => "Archived in T3", _ => "Back from the archive" }.into());
            } else if changed("state") {
                said.push(match word(&now["state"]) { "working" => "Started working", "failed" => "Its turn failed", "stopped" => "Was stopped", _ => "Finished its turn" }.into());
            }
            if let Some(leads) = now.get("leads") {
                said.push(leads.as_str().map_or_else(|| format!("No longer in charge of {}", word(&was["leads"])), |l| format!("In charge of {l}")));
            }
            match word(&now["flag"]) {
                "blocked" => said.push("Is stuck".into()),
                "done" => said.push("Is done".into()),
                _ => {}
            }
            if let Some(text) = now["now"].as_str() {
                said.push(format!("“{text}”"));
            }
            if let Some(n) = now["waits"].as_i64() {
                said.push(format!("Waits for A{n}"));
            }
            if let Some(with) = now["clash"]["with"].as_str() {
                let files: Vec<_> = now["clash"]["files"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
                said.push(format!("Changes the same as {with}, and git cannot combine it: {}", files.join(", ")));
            }
            match word(&now["nudge"]) {
                "asked" if now["general"] == true => said.push(format!("Asks what is coming and when, of what is not released yet: {}", word(&now["about"]))),
                "asked" if now["picked"] == true => said.push(format!("Asks how this stands, if it will be done and when: {}", word(&now["about"]))),
                "asked" => said.push(format!("Asks why this is left alone, if it will be done and when: {}", word(&now["about"]))),
                "undone" => said.push("Took the question back".into()),
                "heard" => said.push("Has heard the owner's question".into()),
                "answered" => said.push(format!("Answers the owner: “{}”", word(&now["answer"]))),
                _ => {}
            }
            if changed("title") && !word(&was["title"]).is_empty() {
                said.push(format!("Renamed from “{}”", word(&was["title"])));
            }
            if let Some(machine) = was["machine"].as_str() {
                said.push(format!("Moved from {machine} to {}", word(&now["machine"])));
            }
        }
        ("release", true, _) => said.push("Taken off the board, nothing was in it".into()),
        ("release", ..) => {
            if let Some(phase) = now["phase"].as_str() {
                said.push(match phase { "planned" => "Planned", "combining" => "Being combined", "testing" => "In testing", "failed" => "Checks failed",
                    "passed" => "Checks passed", "deploying" => "Deploying", _ => "Live" }.into());
            }
            if let Some(sha) = now["sha"].as_str() {
                said.push(format!("commit {}", sha.get(..10).unwrap_or(sha)));
            }
            if let Some(note) = now["note"].as_str() {
                said.push(format!("Note: {note}"));
            }
        }
        ("item", true, _) if was["state"] == "working" => said.push(format!("Nobody works on it any more: {name}")),
        ("item", true, _) => said.push(format!("Taken out: {name}")),
        ("item", _, true) if now["state"] == "working" && now["agent"].is_i64() => said.push(format!("A{} works on {name}", now["agent"])),
        ("item", _, true) => said.push(format!("Added: {name} ({})", word(&now["state"]))),
        ("item", ..) => {
            if changed("release") {
                said.push(format!("{name} moved from v{} to v{}", was["release"], now["release"]));
            } else if let Some(state) = now["state"].as_str() {
                said.push(format!("{name}: {state}"));
            }
        }
        ("project", _, true) => said.push(format!("New project: {name}")),
        ("project", ..) if changed("name") => said.push(format!("Project {} is called {name}", word(&e["thing"]))),
        ("computer", _, true) if changed("name") => said.push(format!("New computer: {name}")),
        ("computer", ..) if changed("key") => said.push(format!("New key for {}", word(&e["thing"]))),
        ("computer", ..) if changed("heard") => said.push(format!("{name} reports again")),
        ("door", ..) if changed("shared") => said.push("Made a link that shows this project to others for a day".into()),
        ("door", ..) if changed("ended") => said.push("Ended the links that show this project to others".into()),
        ("door", ..) => said.push(format!("Signed {}", word(&now["signed"]))),
        _ => {}
    }
    (!said.is_empty()).then(|| said.join(". "))
}
