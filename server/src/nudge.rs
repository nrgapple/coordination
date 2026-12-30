//! The owner asks whoever is in charge of the releases why some work is left alone. Nothing can break into an agent's work, so
//! the question goes out with the next answer to that agent, whatever it calls, once. Until then the owner can take it back.
//! And who has been told that two agents change the same file, which goes the same way.
use crate::{Fault, store::Store};
use deadpool_postgres::Transaction;
use serde_json::{Value, json};

/// Who that is, in SQL. The page has the same rule.
const LEADS: &str = "leads ilike '%release%'";

/// "#31 The old well can be used (feat/well-31, 2 commits)"
fn plain(b: &Value) -> String {
    let (name, title) = (b["name"].as_str().unwrap_or(""), b["title"].as_str());
    let commits = match b["ahead"].as_i64() { Some(1) => "1 commit".into(), Some(n) if n > 1 => format!("{n} commits"), _ => "nothing committed".to_string() };
    match (b["issue"].as_i64(), title) {
        (Some(n), Some(t)) => format!("#{n} {t} ({name}, {commits})"),
        (Some(n), None) => format!("#{n} ({name}, {commits})"),
        _ => format!("{name} ({commits})"),
    }
}

impl Store {
    /// Asks about these branches of a project. None: there are none of these names.
    pub async fn nudge(&self, project: &str, names: &Value, older: i32) -> Result<Option<i64>, Fault> {
        let state = self.state().await?;
        let asked = |b: &&Value| b["project"] == project && names.as_array().is_some_and(|n| n.contains(&b["name"]));
        let about: Vec<Value> = state["branches"].as_array().into_iter().flatten().filter(asked).take(20)
            .map(|b| json!({"name": b["name"], "issue": b["issues"][0], "title": b["title"], "ahead": b["ahead"]})).collect();
        if about.is_empty() {
            return Ok(None);
        }
        let words = about.iter().map(plain).collect::<Vec<_>>().join(", ");
        let mut db = self.db().await?;
        let tx = db.transaction().await?;
        // One at a time. What has been asked before is put away.
        tx.execute("delete from nudges where project = $1 and heard is null", &[&project]).await?;
        tx.execute("update nudges set gone = now() where project = $1 and gone is null", &[&project]).await?;
        let id = tx.query_one("insert into nudges (project, about, older) values ($1, $2, $3) returning id", &[&project, &json!(about), &older.clamp(0, 999)]).await?.get(0);
        write(&tx, project, None, "owner", &json!({"nudge": "asked", "about": words})).await?;
        tx.commit().await?;
        self.changed();
        Ok(Some(id))
    }

    /// Takes a question back that nobody has heard. False: too late.
    pub async fn unnudge(&self, id: i64) -> Result<bool, Fault> {
        let mut db = self.db().await?;
        let tx = db.transaction().await?;
        let Some(r) = tx.query_opt("delete from nudges where id = $1 and heard is null returning project", &[&id]).await? else { return Ok(false) };
        write(&tx, r.get(0), None, "owner", &json!({"nudge": "undone"})).await?;
        tx.commit().await?;
        self.changed();
        Ok(true)
    }
    /// The owner has read it.
    pub async fn seen(&self, id: i64) -> Result<(), Fault> {
        self.db().await?.execute("update nudges set gone = now() where id = $1 and heard is not null", &[&id]).await?;
        self.changed();
        Ok(())
    }

    /// What goes out with an answer to this agent.
    pub async fn asks(&self, id: &str) -> Result<Option<String>, Fault> {
        let mut db = self.db().await?;
        let q = format!("update nudges set agent = a.n, heard = now() from agents a where a.id = $1 and a.{LEADS} and nudges.project = a.project and heard is null returning about, older, nudges.project, a.n");
        // Almost always there is nothing, and then nothing is written.
        if db.query_opt("select 1 from nudges join agents a using (project) where a.id = $1 and heard is null", &[&id]).await?.is_none() {
            return Ok(None);
        }
        let tx = db.transaction().await?;
        let Some(r) = tx.query_opt(&q, &[&id]).await? else { return Ok(None) };
        let (about, older, project, n): (Value, i32, String, i32) = (r.get(0), r.get(1), r.get(2), r.get(3));
        write(&tx, &project, Some(n), &format!("A{n}"), &json!({"nudge": "heard"})).await?;
        tx.commit().await?;
        self.changed();
        let list = about.as_array().into_iter().flatten().map(|b| format!("\n- {}", plain(b))).collect::<String>();
        let more = if older > 0 { format!("\nBesides there are {older} older branches.") } else { String::new() };
        Ok(Some(format!("The owner asks why this is left alone, with nobody on it and in no release:{list}{more}\nFind out, and answer in one or two sentences as `detail` of your next `now`. The page shows it to the owner.")))
    }
}

/// The first `detail` after the question is the answer to it.
pub async fn answered(tx: &Transaction<'_>, n: i32, detail: &str) -> Result<(), Fault> {
    let q = "update nudges set answer = $2, answered = now() where agent = $1 and heard < now() and answer is null and gone is null returning project";
    if let Some(r) = tx.query_opt(q, &[&n, &detail]).await? {
        write(tx, r.get(0), Some(n), &format!("A{n}"), &json!({"nudge": "answered", "answer": detail})).await?;
    }
    Ok(())
}

/// Into the log of the one it is for.
async fn write(tx: &Transaction<'_>, project: &str, n: Option<i32>, who: &str, now: &Value) -> Result<(), Fault> {
    let q = format!("insert into log (who, project, kind, thing, name, was, now) select $1, $2, 'agent', 'A' || n, title, '{{}}', $4 from agents where project = $2 and (n = $3 or $3::int is null and {LEADS})");
    tx.execute(&q, &[&who, &project, &n, now]).await?;
    Ok(())
}

/// Two change the same files and git cannot combine them: said to both, every time, and once to whoever puts their work together,
/// which is who sent both or is in charge of the releases. The page asks nothing of the owner as soon as they know.
pub async fn clashes(tx: &Transaction<'_>, id: &str) -> Result<String, Fault> {
    let mut said = String::new();
    let q = format!("select me.n, a.n, b.n, c -> 'sure', exists (select 1 from heard h where (h.agent, h.one, h.two) = (me.n, a.n, b.n))
        from agents me, machines, jsonb_array_elements(clashes) c, agents a, agents b
        where me.id = $1 and c -> 'sure' <> '[]' and c -> 'who' ? a.id and c -> 'who' ? b.id and a.n < b.n
          and (me.id in (a.id, b.id) or me.id = a.parent and me.id = b.parent or me.{LEADS} and me.project = a.project) order by 2, 3");
    for r in tx.query(&q, &[&id]).await? {
        let (me, a, b, heard): (i32, i32, i32, bool) = (r.get(0), r.get(1), r.get(2), r.get(4));
        let files = r.get::<_, Value>(3).as_array().into_iter().flatten().take(5).filter_map(Value::as_str).collect::<Vec<_>>().join(", ");
        if me == a || me == b {
            said += &format!(". A{} changes the same, git cannot combine it: {files}", if me == a { b } else { a });
        } else if !heard {
            said += &format!(". A{a} and A{b} change the same, git cannot combine it: {files}");
        }
        tx.execute("insert into heard (agent, one, two) values ($1, $2, $3) on conflict do nothing", &[&me, &a, &b]).await?;
    }
    // Two days later it is news again.
    tx.execute("delete from heard where at < now() - interval '2 days'", &[]).await?;
    Ok(said)
}

#[test]
fn says_what_is_left_alone() {
    assert_eq!(plain(&json!({"name": "feat/well-31", "issue": 31, "title": "The old well", "ahead": 2})), "#31 The old well (feat/well-31, 2 commits)");
    assert_eq!(plain(&json!({"name": "try/kites", "issue": null, "title": null, "ahead": 0})), "try/kites (nothing committed)");
}
