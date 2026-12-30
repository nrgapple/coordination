//! All reading and writing of the database.
use crate::{Fault, log::tell};
use deadpool_postgres::{Manager, ManagerConfig, Object, Pool, RecyclingMethod, Transaction};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    sync::atomic::{AtomicU64, Ordering::Relaxed},
    time::{SystemTime, UNIX_EPOCH},
};
use tokio_postgres::{NoTls, types::ToSql};

pub const PHASES: [&str; 7] = ["planned", "combining", "testing", "failed", "passed", "deploying", "live"];

pub struct Store {
    pool: Pool,
    /// Counts changes, so that a page asking again can be told that nothing is new without a query.
    rev: AtomicU64,
    boot: u64,
}

pub fn hash(text: &str) -> Vec<u8> {
    Sha256::digest(text.as_bytes()).to_vec()
}
pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}
/// One line, no control characters, at most `max` characters.
pub fn line(v: &Value, max: usize) -> Option<String> {
    let s = v.as_str()?.split_whitespace().collect::<Vec<_>>().join(" ");
    let cut: String = s.chars().take(max).collect();
    if cut.is_empty() { None } else if cut.len() < s.len() { Some(cut.trim_end().to_string() + "…") } else { Some(cut) }
}
/// What somebody says of itself without its own number or title in front. Both stand beside it on the page.
pub fn plain(s: &str, n: i32, title: &str) -> String {
    let mut s = s.trim();
    let apart = [')', ']', ':', ',', ';', '.', '-', '–', '—'];
    for (own, number) in [(format!("A{n}"), true), (title.trim().to_string(), false)] {
        let bare = s.trim_start_matches(['(', '[']);
        let Some(rest) = bare.get(..own.len()).filter(|head| !own.is_empty() && head.eq_ignore_ascii_case(&own)).map(|_| &bare[own.len()..]) else { continue };
        // A31 is not A3, and a title may begin a sentence that goes on. It goes only where it stands apart.
        let cut = rest.trim_start_matches(apart).trim_start().trim_start_matches(apart).trim_start();
        if !cut.is_empty() && (rest.trim_start().starts_with(apart) || number && rest.starts_with(' ')) {
            s = cut;
        }
    }
    let mut letters = s.chars();
    letters.next().map(|first| first.to_uppercase().chain(letters).collect()).unwrap_or_default()
}
/// A project goes by the name of its repository: hill-farm.
pub fn slug(v: &Value) -> Option<String> {
    let s = v.as_str()?.trim().to_lowercase().replace(' ', "-");
    (!s.is_empty() && s.len() <= 80 && s.chars().all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c))).then_some(s)
}
fn number(v: &Value) -> Option<i32> {
    v.as_i64().and_then(|n| i32::try_from(n).ok()).filter(|n| *n > 0)
}
fn numbers(v: &Value) -> Vec<i32> {
    v.as_array().into_iter().flatten().filter_map(number).take(20).collect()
}

/// An item of a release as others hand it in.
struct Item {
    issue: Option<i32>,
    title: String,
}
impl Item {
    /// Which row of a release is the same thing.
    fn same(&self) -> &'static str {
        if self.issue.is_some() { "(project, release, issue) where issue is not null" } else { "(project, release, title) where issue is null" }
    }
}
fn items(v: &Value) -> Vec<Item> {
    v.as_array().into_iter().flatten().take(200).filter_map(|i| {
        let issue = number(&i["issue"]);
        let title = line(&i["title"], 200).or_else(|| issue.map(|n| format!("Issue {n}")))?;
        Some(Item { issue, title })
    }).collect()
}

const PUT_ITEM: &str = "insert into items (project, release, issue, title, state, agent) values ($1, $2, $3, $4, $5, $6)";

impl Store {
    pub async fn open(config: &str) -> Result<Store, Fault> {
        let manager = Manager::from_config(config.parse()?, NoTls, ManagerConfig { recycling_method: RecyclingMethod::Fast });
        let pool = Pool::builder(manager).max_size(4).build()?;
        pool.get().await?.batch_execute(include_str!("schema.sql")).await?;
        let boot = SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs();
        Ok(Store { pool, rev: AtomicU64::new(0), boot })
    }
    pub async fn db(&self) -> Result<Object, Fault> {
        Ok(self.pool.get().await?)
    }
    pub fn tag(&self) -> String {
        format!("\"{:x}-{:x}\"", self.boot, self.rev.load(Relaxed))
    }
    pub fn changed(&self) {
        self.rev.fetch_add(1, Relaxed);
    }
    pub async fn ping(&self) -> Result<(), Fault> {
        self.db().await?.simple_query("select 1").await?;
        Ok(())
    }

    pub async fn issue(&self, kind: &str, token: &str, seconds: f64) -> Result<(), Fault> {
        let db = self.db().await?;
        db.execute("delete from passes where expires < now()", &[]).await?;
        db.execute("insert into passes (hash, kind, expires) values ($1, $2, now() + make_interval(secs => $3))", &[&hash(token), &kind, &seconds]).await?;
        if kind == "session" { self.write("owner", "door", "owner", &json!({"signed": "in"})).await } else { Ok(()) }
    }
    pub async fn pass(&self, kind: &str, token: &str) -> Result<bool, Fault> {
        let q = "select 1 from passes where hash = $1 and kind = $2 and expires > now()";
        Ok(self.db().await?.query_opt(q, &[&hash(token), &kind]).await?.is_some())
    }
    pub async fn spend(&self, code: &str) -> Result<bool, Fault> {
        let q = "delete from passes where hash = $1 and kind = 'code' and expires > now()";
        Ok(self.db().await?.execute(q, &[&hash(code)]).await? == 1)
    }
    pub async fn revoke(&self, token: &str) -> Result<(), Fault> {
        if self.db().await?.execute("delete from passes where hash = $1", &[&hash(token)]).await? == 1 {
            self.write("owner", "door", "owner", &json!({"signed": "out"})).await?;
        }
        Ok(())
    }
    /// A link to one project. False: there is no such project.
    pub async fn share(&self, project: &str, token: &str, seconds: f64) -> Result<bool, Fault> {
        let mut db = self.db().await?;
        let tx = db.transaction().await?;
        tx.execute("delete from passes where expires < now()", &[]).await?;
        let made = tx.execute("insert into passes (hash, kind, expires, project) select $1, 'share', now() + make_interval(secs => $2), key from projects where key = $3",
            &[&hash(token), &seconds, &project]).await? == 1;
        if made {
            tx.execute("insert into log (who, project, kind, thing, now) values ('owner', $1, 'door', 'owner', $2)", &[&project, &json!({"shared": true})]).await?;
        }
        tx.commit().await?;
        self.changed();
        Ok(made)
    }
    pub async fn unshare(&self, project: &str) -> Result<(), Fault> {
        let db = self.db().await?;
        if db.execute("delete from passes where kind = 'share' and project = $1", &[&project]).await? > 0 {
            db.execute("insert into log (who, project, kind, thing, now) values ('owner', $1, 'door', 'owner', $2)", &[&project, &json!({"ended": true})]).await?;
        }
        self.changed();
        Ok(())
    }
    /// The project a link shows, and until when.
    pub async fn shared(&self, token: &str) -> Result<Option<(Value, i64)>, Fault> {
        let q = "select jsonb_strip_nulls(jsonb_build_object('key', key, 'name', name, 'icon', icon)), extract(epoch from expires)::bigint
                 from passes join projects on key = project where hash = $1 and kind = 'share' and expires > now()";
        Ok(self.db().await?.query_opt(q, &[&hash(token)]).await?.map(|r| (r.get(0), r.get(1))))
    }
    pub async fn machine(&self, key: &str) -> Result<Option<String>, Fault> {
        let row = self.db().await?.query_opt("select id from machines where key = $1", &[&hash(key)]).await?;
        Ok(row.map(|r| r.get(0)))
    }
    /// Adds a computer, or gives one that is known a new key.
    pub async fn set_key(&self, id: &str, name: Option<&str>, kind: Option<&str>, key: &str) -> Result<(), Fault> {
        self.db().await?.execute(
            "insert into machines (id, name, kind, key, sort) values ($1, coalesce($2, $1), coalesce($3, 'laptop'), $4, (select count(*) from machines))
             on conflict (id) do update set key = excluded.key, name = coalesce($2, machines.name), kind = coalesce($3, machines.kind)",
            &[&id, &name, &kind, &hash(key)]).await?;
        self.write("server", "computer", id, &json!({"key": "new"})).await
    }
    pub async fn machines(&self) -> Result<Vec<String>, Fault> {
        Ok(self.db().await?.query("select id from machines order by sort, id", &[]).await?.iter().map(|r| r.get(0)).collect())
    }
    pub async fn project_of(&self, id: &str) -> Result<Option<String>, Fault> {
        Ok(self.db().await?.query_opt("select project from agents where id = $1", &[&id]).await?.and_then(|r| r.get(0)))
    }

    /// One look at a computer. It lists all threads it saw, so one that is missing has stopped.
    pub async fn watch(&self, machine: &str, seen: &Value) -> Result<(), Fault> {
        let mut db = self.db().await?;
        let tx = db.transaction().await?;
        by(&tx, machine).await?;
        tx.execute(
            "insert into log (who, kind, thing, name, was, now) select id, 'computer', id, name, jsonb_build_object('heard', seen), jsonb_build_object('heard', now())
             from machines where id = $1 and seen < now() - interval '150 seconds'", &[&machine]).await?;
        let paths = |v: &Value| v.as_array().into_iter().flatten().take(20).filter_map(|f| line(f, 200)).collect::<Vec<_>>();
        let clashes = json!(seen["clashes"].as_array().into_iter().flatten().take(20).filter_map(|c| {
            let who: Vec<_> = c["who"].as_array()?.iter().filter_map(Value::as_str).collect();
            (who.len() == 2).then(|| json!({"who": who, "files": paths(&c["files"]), "sure": paths(&c["sure"])}))
        }).collect::<Vec<_>>());
        let jobs = json!(seen["jobs"].as_array().into_iter().flatten().take(12).filter_map(|j| line(j, 120)).collect::<Vec<_>>());
        tx.execute(
            "update machines set seen = now(), load = $2, jobs = $3, env = coalesce($4, env), clashes = $5 where id = $1",
            &[&machine, &(seen["load"].as_f64().map(|l| l as f32)), &jobs, &seen["env"].as_str(), &clashes],
        ).await?;
        // A project that could not be looked at is missing here, and keeps what it had.
        let branches: serde_json::Map<String, Value> = seen["branches"].as_object().into_iter().flatten().take(60).filter_map(|(key, list)| {
            let list = list.as_array()?.iter().take(60).filter_map(|b| {
                let many = |k: &str| b[k].as_i64().unwrap_or(0).clamp(0, 1_000_000);
                Some(json!({"name": line(&b["name"], 120)?, "ahead": many("ahead"), "behind": many("behind"), "loose": many("loose"), "since": b["since"].as_i64(), "last": b["last"].as_i64(), "says": line(&b["says"], 120),
                    "issues": numbers(&b["issues"]).into_iter().take(5).collect::<Vec<_>>(), "who": b["who"].as_str().filter(|w| w.len() < 400)}))
            }).collect::<Vec<_>>();
            Some((slug(&json!(key))?, json!(list)))
        }).collect();
        if !branches.is_empty() {
            tx.execute("update machines set branches = branches || $2 where id = $1", &[&machine, &Value::Object(branches)]).await?;
        }
        for (key, p) in seen["projects"].as_object().into_iter().flatten().take(200) {
            let Some(key) = slug(&json!(key)) else { continue };
            listed(&tx, &key).await?;
            // Two computers may call the same project differently. The first one's name stays.
            if let Some(name) = line(&p["name"], 80) {
                tx.execute(
                    "update projects set name = $2, icon = $3, repo = $4, machine = $5
                     where key = $1 and (machine is null or machine = $5) and (name, icon, repo, machine) is distinct from ($2, $3, $4, $5)",
                    &[&key, &name, &line(&p["icon"], 16), &line(&p["repo"], 140), &machine]).await?;
            }
        }
        if let Some(threads) = seen["threads"].as_array() {
            let mut ids = vec![];
            for t in threads.iter().take(400) {
                let Some(id) = t["id"].as_str().filter(|i| i.len() < 400) else { continue };
                let (began, started, changed) = (t["began"].as_f64(), t["started"].as_f64(), t["changed"].as_f64());
                let project = slug(&t["project"]);
                if let Some(project) = &project {
                    listed(&tx, project).await?;
                }
                // T3 keeps no title of what is deleted. The board remembers it.
                let (title, how) = (line(&t["title"], 160), t["how"].as_str());
                let steps = t["steps"]["to"].as_i64().map(|to| json!({"to": to, "of":
                    t["steps"]["of"].as_array().into_iter().flatten().take(18).map(|n| n.as_u64().unwrap_or(0).min(9999)).collect::<Vec<_>>()}));
                let memory = t["memory"].as_f64().map(|m| m.clamp(0.0, 1.0) as f32);
                let row: [&(dyn ToSql + Sync); 16] = [&id, &machine, &t["parent"].as_str(), &title, &(t["native"] == true), &t["model"].as_str().unwrap_or(""),
                    &t["state"].as_str().unwrap_or("idle"), &began, &started, &changed, &project, &t["closed"].as_f64(), &how, &steps, &memory, &t["opener"].as_str()];
                // An upsert would use up a number every time it finds the thread already there.
                if title.is_some() || how.is_none() {
                    tx.execute(
                        "insert into agents (id, machine, parent, title, native, model, state, began, started, changed, project, closed, how, steps, memory, opener)
                         select $1, $2, $3, coalesce($4, ''), $5, $6, $7, to_timestamp($8), coalesce(to_timestamp($9), now()), coalesce(to_timestamp($10), now()), $11, to_timestamp($12), $13, $14, $15, $16
                         where not exists (select 1 from agents where id = $1)", &row).await?;
                }
                // A new turn after "blocked" or "done" means somebody has answered.
                tx.execute(
                    "update agents set machine = $2, parent = $3, title = coalesce($4, title), native = $5, model = $6, state = $7, began = to_timestamp($8),
                       started = coalesce(to_timestamp($9), started), changed = coalesce(to_timestamp($10), now()), project = coalesce($11, project),
                       closed = to_timestamp($12), how = $13, steps = $14, memory = $15, opener = $16, flag = case when to_timestamp($8) > said or $12::float8 is not null then null else flag end,
                       waits = case when to_timestamp($8) > said or $12::float8 is not null then null else waits end
                     where id = $1 and (machine, parent, title, native, model, state, began, changed, project, closed, steps, memory, opener)
                       is distinct from ($2, $3, coalesce($4, title), $5, $6, $7, to_timestamp($8), to_timestamp($10), coalesce($11, project), to_timestamp($12), $14, $15, $16)",
                    &row).await?;
                ids.push(id);
            }
            tx.execute("update agents set state = 'idle', changed = now() where machine = $1 and state = 'working' and id <> all($2)", &[&machine, &ids]).await?;
        }
        for (id, did) in seen["did"].as_object().into_iter().flatten().take(400) {
            let few = |v: &Value, most| v.as_object().into_iter().flatten().take(most).filter_map(|(k, n)| Some((line(&json!(k), 60)?, json!(n.as_u64()?.min(9999))))).collect::<serde_json::Map<_, _>>();
            let did = json!({"files": few(&did["files"], 12), "acts": few(&did["acts"], 8)});
            tx.execute("update agents set did = $3 where id = $1 and machine = $2 and did is distinct from $3", &[&id, &machine, &did]).await?;
        }
        if let Some(work) = seen["work"].as_array() {
            let mut ids = vec![];
            for w in work.iter().take(100) {
                let Some(id) = w["who"].as_str() else { continue };
                tx.execute("update agents set hands = $3, made = $4 where id = $1 and machine = $2 and (hands, made) is distinct from ($3, $4)",
                    &[&id, &machine, &numbers(&w["hands"]), &numbers(&w["made"])]).await?;
                ids.push(id);
            }
            tx.execute("update agents set hands = '{}', made = '{}' where machine = $1 and (hands <> '{}' or made <> '{}') and id <> all($2)", &[&machine, &ids]).await?;
        }
        // Written down for both, once in six hours, because it comes and goes while they work.
        for c in clashes.as_array().into_iter().flatten().filter(|c| c["sure"] != json!([])) {
            for (one, two) in [(0, 1), (1, 0)] {
                tx.execute(
                    "insert into log (who, project, kind, thing, name, was, now)
                     select $1, a.project, 'agent', 'A' || a.n, a.title, '{}', jsonb_build_object('clash', jsonb_build_object('with', 'A' || b.n, 'files', $4::jsonb))
                     from agents a, agents b where a.id = $2 and b.id = $3
                       and not exists (select 1 from log where thing = 'A' || a.n and at > now() - interval '6 hours' and log.now -> 'clash' ->> 'with' = 'A' || b.n)",
                    &[&machine, &c["who"][one].as_str(), &c["who"][two].as_str(), &c["sure"]]).await?;
            }
        }
        for (key, seen) in seen["releases"].as_object().into_iter().flatten() {
            let Some(project) = slug(&json!(key)) else { continue };
            listed(&tx, &project).await?;
            if seen["titles"].is_object() {
                remember(&tx, &format!("titles:{project}"), &seen["titles"].to_string()).await?;
            }
            if seen["open"].is_array() {
                remember(&tx, &format!("open:{project}"), &seen["open"].to_string()).await?;
            }
            self.watch_release(&tx, &project, seen).await?;
            entitle(&tx, &project).await?;
        }
        tx.commit().await?;
        self.changed();
        Ok(())
    }

    async fn watch_release(&self, tx: &Transaction<'_>, project: &str, seen: &Value) -> Result<(), Fault> {
        let mut fresh = false;
        for live in seen["live"].as_array().into_iter().flatten() {
            let Some(version) = number(&live["version"]) else { continue };
            let known = tx.query_opt("select phase from releases where project = $1 and version = $2", &[&project, &version]).await?;
            if known.is_some_and(|r| r.get::<_, String>(0) == "live") {
                continue;
            }
            let (at, checks, published) = (live["at"].as_f64(), number(&live["checks"]), live["publish"].as_f64().unwrap_or(0.) / 1000.);
            for (phase, before) in [("deploying", published), ("live", 0.)] {
                tx.execute(
                    "insert into releases (project, version, phase, since, sha, live_at, checks) values ($1, $2, $3, to_timestamp($4::float8 - $5::float8), $6, to_timestamp($4), $7)
                     on conflict (project, version) do update set phase = excluded.phase, since = excluded.since, sha = excluded.sha, live_at = excluded.live_at, checks = excluded.checks",
                    &[&project, &version, &phase, &at, &before, &live["sha"].as_str(), &checks]).await?;
            }
            self.settle(tx, project, version, &items(&live["items"]), "live").await?;
            fresh = true;
        }
        let next = if fresh { carry(tx, project).await? } else { next(tx, project).await? };
        // The phase follows git and the running checks, but only when these change. In between the coordinator's word counts.
        let candidate = &seen["candidate"];
        let phase = candidate["phase"].as_str().filter(|p| PHASES.contains(p)).unwrap_or("planned");
        let sha = candidate["sha"].as_str();
        let key = format!("candidate:{project}");
        let mark = format!("{next} {phase} {}", sha.unwrap_or("-"));
        let last = tx.query_opt("select value from meta where key = $1", &[&key]).await?.map(|r| r.get::<_, String>(0));
        if last.as_ref() != Some(&mark) {
            remember(tx, &key, &mark).await?;
            step(tx, project, next, phase, sha, candidate["at"].as_f64()).await?;
        }
        self.settle(tx, project, next, &items(&candidate["items"]), "merged").await?;
        let open = close(tx, project, next).await?;
        // Finished and handed over, but not in it yet.
        for ready in items(&seen["ready"]) {
            tx.execute(&format!("insert into items (project, release, issue, title, state, moved) values ($1, $2, $3, $4, 'ready', $5)
                on conflict {} do update set state = excluded.state, found = false, moved = items.moved or excluded.moved where items.state in ('planned', 'working')", ready.same()),
                &[&project, &open, &ready.issue, &ready.title, &(open > next)]).await?;
        }
        hands(tx, project, next, open).await
    }

    /// What git says is in a release is in it, and nothing else is.
    async fn settle(&self, tx: &Transaction<'_>, project: &str, version: i32, found: &[Item], state: &str) -> Result<(), Fault> {
        let issues: Vec<_> = found.iter().filter_map(|i| i.issue).collect();
        tx.execute("update items i set release = $2, moved = false where project = $1 and release = $2 + 1 and (moved or found) and issue = any($3)
                      and not exists (select 1 from items j where j.project = $1 and j.release = $2 and j.issue = i.issue)", &[&project, &version, &issues]).await?;
        let mut ids = vec![];
        for i in found {
            let q = format!("{PUT_ITEM} on conflict {} do update set state = excluded.state, title = excluded.title, found = false returning id", i.same());
            ids.push(tx.query_one(&q, &[&project, &version, &i.issue, &i.title, &state, &None::<i32>]).await?.get::<_, i64>(0));
        }
        tx.execute("update items set state = 'planned' where project = $1 and release = $2 and state = 'merged' and id <> all($3)", &[&project, &version, &ids]).await?;
        Ok(())
    }

    pub async fn numbered(&self, n: i32) -> Result<Option<String>, Fault> {
        Ok(self.db().await?.query_opt("select id from agents where n = $1", &[&n]).await?.map(|r| r.get(0)))
    }

    /// What an agent says it is doing, or what another one ("caller") says for it that sleeps.
    /// Returns the answer for whoever said it. Err is for it to read as well.
    pub async fn now(&self, machine: &str, id: &str, caller: Option<&str>, project: Option<&str>, a: &Value) -> Result<Result<String, String>, Fault> {
        let detail = a["detail"].as_str().map(|d| d.trim().chars().take(1200).collect::<String>());
        let flag = a["state"].as_str().filter(|s| ["blocked", "done"].contains(s));
        let issues = numbers(&a["issues"]);
        let project = project.and_then(|p| slug(&json!(p)));
        let mut db = self.db().await?;
        let tx = db.transaction().await?;
        by(&tx, machine).await?;
        if let Some(project) = &project {
            listed(&tx, project).await?;
        }
        tx.execute("insert into agents (id, machine, state, project, began) select $1, $2, 'working', $3, now() where not exists (select 1 from agents where id = $1)", &[&id, &machine, &project]).await?;
        let me = tx.query_one("select n, title, now from agents where id = $1", &[&id]).await?;
        let (n, title, before): (i32, String, Option<String>) = (me.get(0), me.get(1), me.get(2));
        let other = match caller.filter(|c| *c != id) {
            Some(c) => tx.query_opt("select n from agents where id = $1", &[&c]).await?.map(|r| r.get::<_, i32>(0)),
            None => None,
        };
        by(&tx, &format!("A{}", other.unwrap_or(n))).await?;
        let own = |v: &Value, max| line(&json!(plain(v.as_str().unwrap_or(""), n, &title)), max);
        let (text, short) = (own(&a["text"], 160).unwrap_or_default(), own(&a["short"], 40));
        let waits = match a["waits_for"].as_str().map(str::trim).filter(|w| !w.is_empty() && flag != Some("done")) {
            None => None,
            Some(w) => match tx.query_opt("select n, state = 'working' or flag is not distinct from 'blocked' from agents where 'A' || n = upper($1) and n <> $2", &[&w, &n]).await? {
                Some(r) => Some((r.get::<_, i32>(0), r.get::<_, bool>(1))),
                None => return Ok(Err(format!("There is no other agent {w}."))),
            },
        };
        tx.execute(
            "update agents set now = $2, short = case when now = $2 then coalesce($8, short) else $8 end, detail = $3, flag = $4, uses = (select id from machines where id = $5 and id <> agents.machine),
               issues = case when $6::int[] = '{}' then issues else $6 end, said = now(), project = coalesce(project, $7), waits = $9
             where id = $1",
            &[&id, &text, &detail, &flag, &a["on"].as_str(), &issues, &project, &short, &waits.map(|w| w.0)],
        ).await?;
        // Several agents may each be in charge of something. Whoever takes a thing over takes it from the one before.
        let leads = match &a["coordinator"] {
            Value::Bool(true) => Some("releases".to_string()),
            Value::Bool(false) => Some(String::new()),
            v => v.as_str().map(|_| line(v, 60).unwrap_or_default()),
        };
        if let Some(leads) = leads {
            tx.execute("update agents set leads = null where lower(leads) = lower($2) and project is not distinct from (select project from agents where n = $1)", &[&n, &leads]).await?;
            tx.execute("update agents set leads = nullif($2, '') where n = $1", &[&n, &leads]).await?;
        }
        if other.is_some() {
            tx.commit().await?;
            self.changed();
            return Ok(Ok(format!("ok, noted for A{n}")));
        }
        let mut answer = format!("ok, you are A{n}");
        if flag == Some("done") && text.chars().count() < 30 {
            answer += ". The owner sees only this line: say what changed, what you checked and what is open";
        }
        if let Some(before) = before.filter(|b| flag.is_none() && *b != text && repeats(b, &text)) {
            answer += &format!(". Much of this stood in your last line already: \"{before}\". Say only what is new, and nothing when nothing is");
        }
        if let Some((w, false)) = waits {
            answer += &format!(". A{w} is not at work any more");
        }
        answer += &crate::nudge::clashes(&tx, id).await?;
        answer += &crate::nudge::asleep(&tx, id).await?;
        if let Some(detail) = detail.as_deref().filter(|d| !d.is_empty()) {
            crate::nudge::answered(&tx, n, detail).await?;
        }
        // Its icon. The question comes last and seldom.
        let row = tx.query_one("select jsonb_build_object('title', title, 'now', now, 'short', short, 'leads', leads), coalesce(did, 'null'), coalesce(icon, 'null'), extract(epoch from now())::bigint,
                                  coalesce((select name from projects where key = agents.project), '') from agents where id = $1", &[&id]).await?;
        let (seen, did, kept): (Value, Value, Value) = (row.get(0), row.get(1), row.get(2));
        let said = a["icon"].as_str().map(str::trim).filter(|i| !i.is_empty());
        let (icon, question) = crate::kinds::heard(&kept, said, &seen, row.get(4), &did, row.get(3), flag.is_none() && !title.is_empty());
        if icon != kept {
            tx.execute("update agents set icon = $2 where id = $1", &[&id, &icon]).await?;
        }
        answer += &question.map(|q| format!(". {q}")).unwrap_or_default();
        tx.commit().await?;
        self.changed();
        Ok(Ok(answer))
    }

    /// Plans a release or moves it on. Returns which one, and the one after it if that got what was to be added. Err is for the agent to read.
    pub async fn release(&self, id: Option<&str>, project: &str, a: &Value) -> Result<Result<(i32, Option<i32>), String>, Fault> {
        let mut db = self.db().await?;
        let tx = db.transaction().await?;
        if tx.query_opt("select 1 from projects where key = $1", &[&project]).await?.is_none() {
            return Ok(Err(format!("There is no project {project}.")));
        }
        if let Some(who) = tx.query_opt("select 'A' || n from agents where id = $1", &[&id]).await? {
            by(&tx, &who.get::<_, String>(0)).await?;
        }
        let next = next(&tx, project).await?;
        let version = number(&a["version"]).unwrap_or(next);
        // A project that begins here may be at any version already.
        let begun = tx.query_opt("select 1 from releases where project = $1 and phase = 'live' limit 1", &[&project]).await?.is_some();
        if begun && version > next + 5 {
            return Ok(Err(format!("v{version} is far off. The next release is v{next}.")));
        }
        tx.execute("insert into releases (project, version) values ($1, $2) on conflict do nothing", &[&project, &version]).await?;
        let live = tx.query_one("select phase = 'live' from releases where project = $1 and version = $2", &[&project, &version]).await?.get::<_, bool>(0);
        if live && (a["add"].is_array() || a["drop"].is_array() || a["phase"].is_string()) {
            return Ok(Err(format!("v{version} is already live. The next release is v{next}.")));
        }
        // Whoever is in charge plans for others. Anybody else means itself.
        let caller = match id {
            Some(id) => tx.query_opt("select n from agents where id = $1 and leads is null", &[&id]).await?.map(|r| r.get::<_, i32>(0)),
            None => None,
        };
        // What is not in it when its checks begin comes too late.
        let shut: bool = tx.query_one(&format!("select {UNDER_WAY} and {WATCHED} from releases where project = $1 and version = $2"), &[&project, &version]).await?.get(0);
        let mut later = None;
        for raw in a["add"].as_array().into_iter().flatten() {
            let Some(i) = items(&json!([raw])).pop() else { return Ok(Err("Each item needs an issue number or a title.".into())) };
            let state = raw["state"].as_str().filter(|s| ["planned", "working", "ready"].contains(s)).unwrap_or("planned");
            let by = raw["by"].as_str().and_then(|b| b.trim_start_matches(['A', 'a']).parse::<i32>().ok());
            let by = match by {
                Some(n) if tx.query_opt("select 1 from agents where n = $1", &[&n]).await?.is_some() => Some(n),
                Some(n) => return Ok(Err(format!("There is no A{n}."))),
                None => caller,
            };
            let is_in = tx.query_opt("select 1 from items where project = $1 and release = $2 and issue = $3 and state = 'merged'", &[&project, &version, &i.issue]).await?.is_some();
            let to = if shut && !is_in { version + 1 } else { version };
            if to > version {
                later = Some(to);
                tx.execute("insert into releases (project, version) values ($1, $2) on conflict do nothing", &[&project, &to]).await?;
            }
            // Something planned for one release and then for another has moved.
            tx.execute("delete from items i using releases r where r.project = $1 and i.project = $1 and r.version = i.release and r.phase <> 'live' and i.release <> $2 and i.state <> 'merged'
                          and (i.issue = $3 or ($3::int is null and i.title = $4))",
                &[&project, &to, &i.issue, &i.title]).await?;
            let q = format!("{PUT_ITEM} on conflict {} do update set found = false, moved = false, agent = coalesce(excluded.agent, items.agent),
                state = case when items.state = 'merged' then items.state else excluded.state end,
                title = case when excluded.title like 'Issue %' then items.title else excluded.title end", i.same());
            tx.execute(&q, &[&project, &to, &i.issue, &i.title, &state, &by]).await?;
        }
        tx.execute("delete from items where project = $1 and (release = $2 or moved and release = $2 + 1) and issue = any($3)", &[&project, &version, &numbers(&a["drop"])]).await?;
        if a["note"].is_string() {
            tx.execute("update releases set note = $3 where project = $1 and version = $2", &[&project, &version, &line(&a["note"], 300)]).await?;
        }
        if let Some(phase) = a["phase"].as_str() {
            if !PHASES.contains(&phase) {
                return Ok(Err(format!("Phase is one of {}.", PHASES.join(", "))));
            }
            if phase == "live" && tx.query_opt("select 1 from meta where key = 'candidate:' || $1", &[&project]).await?.is_some() {
                return Ok(Err("Live is recorded by itself when it is published.".into()));
            }
            step(&tx, project, version, phase, None, None).await?;
            if phase == "live" {
                tx.execute("update releases set live_at = now() where project = $1 and version = $2", &[&project, &version]).await?;
                tx.execute("update items set state = 'live' where project = $1 and release = $2", &[&project, &version]).await?;
                carry(&tx, project).await?;
            } else {
                close(&tx, project, next).await?;
            }
        }
        entitle(&tx, project).await?;
        tx.commit().await?;
        self.changed();
        Ok(Ok((version, later)))
    }

    /// What happened, the latest first: of one agent (A12), one release (v154) of a project, a project, or everywhere.
    pub async fn log(&self, project: Option<&str>, thing: Option<&str>, before: Option<i64>, most: i64) -> Result<Vec<Value>, Fault> {
        let rows = self.db().await?.query(
            "select jsonb_build_object('id', id, 'at', extract(epoch from at)::bigint, 'utc', to_char(at at time zone 'UTC', 'YYYY-MM-DD HH24:MI:SS'), 'who', who, 'project', project, 'kind', kind, 'thing', thing, 'name', name, 'was', was, 'now', now)
             from log where ($1::text is null or project = $1 or (kind = 'agent' and thing = $2)) and ($3::bigint is null or id < $3)
               and ($2::text is null or thing = $2 or (kind = 'item' and 'v' || (was ->> 'release') = $2))
             order by id desc limit $4", &[&project, &thing, &before, &most]).await?;
        // In words, for the page and for agents. What it was and is now stays in the table.
        Ok(rows.iter().filter_map(|r| {
            let e: Value = r.get(0);
            Some(json!({"id": e["id"], "at": e["at"], "utc": e["utc"], "who": e["who"], "project": e["project"], "thing": e["thing"], "kind": e["kind"], "name": e["name"], "text": tell(&e)?}))
        }).collect())
    }
    /// The same for whoever was given a link: agents, releases and what is in them, of this project alone.
    pub async fn log_of(&self, project: &str, thing: Option<&str>, before: Option<i64>, most: i64) -> Result<Vec<Value>, Fault> {
        let rows = self.db().await?.query(
            "select jsonb_build_object('id', id, 'at', extract(epoch from at)::bigint, 'utc', to_char(at at time zone 'UTC', 'YYYY-MM-DD HH24:MI:SS'), 'who', who, 'kind', kind, 'thing', thing, 'name', name, 'was', was, 'now', now)
             from log where kind in ('agent', 'release', 'item') and ($3::bigint is null or id < $3)
               and (project = $1 or (project is null and kind = 'agent' and thing in (select 'A' || n from agents where project = $1)))
               and not coalesce(now ? 'nudge', false)     -- between the owner and the agent
               and (now -> 'clash' ->> 'with' is null or now -> 'clash' ->> 'with' in (select 'A' || n from agents where project = $1))     -- the files of another project
               and ($2::text is null or thing = $2 or (kind = 'item' and 'v' || (was ->> 'release') = $2))
             order by id desc limit $4", &[&project, &thing, &before, &most]).await?;
        Ok(rows.iter().filter_map(|r| {
            let mut e: Value = r.get(0);
            e["text"] = json!(tell(&e)?);
            Some(e)
        }).collect())
    }
    /// What no trigger sees.
    async fn write(&self, who: &str, kind: &str, thing: &str, now: &Value) -> Result<(), Fault> {
        self.db().await?.execute("insert into log (who, kind, thing, now) values ($1, $2, $3, $4)", &[&who, &kind, &thing, now]).await?;
        Ok(())
    }

    pub async fn state(&self) -> Result<Value, Fault> {
        let mut state = self.db().await?.query_one(include_str!("state.sql"), &[]).await?.get(0);
        crate::kinds::add(&mut state);
        Ok(state)
    }
}

/// A project that is new to the board, called after its key until a computer tells its name.
async fn listed(tx: &Transaction<'_>, key: &str) -> Result<(), Fault> {
    let name: Vec<_> = key.split(['-', '_']).filter(|w| !w.is_empty()).map(|w| w[..1].to_uppercase() + &w[1..]).collect();
    tx.execute("insert into projects (key, name) values ($1, $2) on conflict do nothing", &[&key, &name.join(" ")]).await?;
    Ok(())
}

/// Whether at least four in ten words of a line stood in the one before. Real ones that do say the same again, with a little new.
fn repeats(before: &str, text: &str) -> bool {
    let words = |t: &str| t.to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|w| w.len() > 3 || w.contains(|c: char| c.is_ascii_digit()))
        .filter(|w| !["that", "this", "with", "from", "then", "next", "they", "them", "have", "been", "being", "into", "while", "which"].contains(w))
        .map(|w| ["ing", "ed", "es", "s"].iter().find_map(|end| w.strip_suffix(end).filter(|r| r.len() > 2)).unwrap_or(w).to_string()).collect::<std::collections::HashSet<_>>();
    let (old, new) = (words(before), words(text));
    new.len() > 3 && new.intersection(&old).count() * 10 >= new.len() * 4
}

/// Who the log names for what this transaction changes.
async fn by(tx: &Transaction<'_>, who: &str) -> Result<(), Fault> {
    tx.execute("select set_config('board.who', $1, true)", &[&who]).await?;
    Ok(())
}

async fn remember(tx: &Transaction<'_>, key: &str, value: &str) -> Result<(), Fault> {
    tx.execute("insert into meta values ($1, $2) on conflict (key) do update set value = excluded.value", &[&key, &value]).await?;
    Ok(())
}

/// Who works on what, without anybody having to report it: from the commits, the issues linked in T3 and what the agents say.
/// What is being worked on stands in the release that still takes something, marked as found, unless git has it in the next one or somebody
/// planned it for a later one. Whatever is in a release gets the name of who made it.
async fn hands(tx: &Transaction<'_>, project: &str, next: i32, open: i32) -> Result<(), Fault> {
    // The commits of whoever puts releases together name everybody's issues, so that word counts last.
    const TOLD: &str = r"with told as (
        select a.n, w.issue, w.how, a.leads is not null as leads, a.said, a.flag is distinct from 'done' and w.how <> 3 and (w.how > 1 or a.leads is null) as busy
        from agents a, lateral (select unnest(a.hands) as issue, 4 as how union all select unnest(a.made), 3 union all select unnest(a.issues), 2
          union all select m[1]::int, 1 from regexp_matches(a.now, '(?<![\w/])#([1-9]\d{0,5})\M', 'g') m) w
        where a.project = $1 and a.closed is null and (a.state = 'working' or a.changed > now() - interval '3 hours')),
      open as (select value::jsonb as v from meta where key = 'open:' || $1),
      at_work as (select distinct on (issue) issue, n from told where busy and coalesce((select v @> to_jsonb(issue) from open), true) order by issue, leads, how desc, said desc nulls last)";
    let and = |q: &str| format!("{TOLD} {q}");
    tx.execute(&and("delete from items where project = $1 and release = $2 and found and state = 'working'
        and (issue not in (select issue from at_work) or issue in (select issue from items where project = $1 and (release > $2 or state = 'merged')))"), &[&project, &open]).await?;
    tx.execute(&and("update items i set state = 'working', agent = coalesce(i.agent, w.n) from at_work w where i.project = $1 and i.release >= $2 and i.issue = w.issue and i.state = 'planned'"), &[&project, &open]).await?;
    tx.execute(&and("insert into items (project, release, issue, title, state, agent, found)
        select $1, $2, issue, coalesce((select left(value::jsonb ->> issue::text, 200) from meta where key = 'titles:' || $1), 'Issue ' || issue), 'working', n, true from at_work w
        where not exists (select 1 from items i where i.project = $1 and (i.release >= $2 or i.state = 'merged') and i.issue = w.issue) order by issue"), &[&project, &open]).await?;
    tx.execute(&and("update items i set agent = b.n from (select distinct on (issue) issue, n from told order by issue, leads, how desc, said desc nulls last) b
        where i.project = $1 and i.release >= $2 and i.issue = b.issue and i.agent is null"), &[&project, &next]).await?;
    Ok(())
}

/// Issues are called what GitHub calls them. The watcher on the release host asks there.
async fn entitle(tx: &Transaction<'_>, project: &str) -> Result<(), Fault> {
    tx.execute(
        "update items i set title = left(t.value, 200) from meta m, jsonb_each_text(m.value::jsonb) t
         where m.key = 'titles:' || $1 and i.project = $1 and i.issue = t.key::int and i.title <> left(t.value, 200)", &[&project]).await?;
    Ok(())
}

/// Versions count up by one, so the next one is known before it exists.
async fn next(tx: &Transaction<'_>, project: &str) -> Result<i32, Fault> {
    let next: i32 = tx.query_one("select coalesce(max(version), 0) + 1 from releases where project = $1 and phase = 'live'", &[&project]).await?.get(0);
    tx.execute("insert into releases (project, version) values ($1, $2) on conflict do nothing", &[&project, &next]).await?;
    Ok(next)
}

/// Once its checks have begun a release is what it is, and whatever is not in it waits for the one after. Returns the one that still takes something.
/// Where no watcher says what git has, what somebody put into it is in it.
async fn close(tx: &Transaction<'_>, project: &str, next: i32) -> Result<i32, Fault> {
    let r = tx.query_one(&format!("select fixed, {UNDER_WAY}, {WATCHED} from releases where project = $1 and version = $2"), &[&project, &next]).await?;
    let (fixed, under_way, watched): (bool, bool, bool) = (r.get(0), r.get(1), r.get(2));
    if !fixed && !under_way {
        return Ok(next);
    }
    if !fixed {
        tx.execute("update releases set fixed = true where project = $1 and version = $2", &[&project, &next]).await?;
    }
    tx.execute("insert into releases (project, version) values ($1, $2) on conflict do nothing", &[&project, &(next + 1)]).await?;
    if under_way {
        tx.execute("update items i set release = $2 + 1, moved = true, state = case when found then state else 'planned' end
                    where project = $1 and release = $2 and state <> 'merged' and (found or $3)
                      and not exists (select 1 from items j where j.project = $1 and j.release > $2 and (j.issue = i.issue or j.title = i.title))", &[&project, &next, &watched]).await?;
        tx.execute("delete from items where project = $1 and release = $2 and state <> 'merged' and (found or $3)", &[&project, &next, &watched]).await?;
    }
    Ok(next + 1)
}
const UNDER_WAY: &str = "phase in ('testing', 'passed', 'deploying')";
const WATCHED: &str = "exists (select 1 from meta where key = 'candidate:' || $1)";

/// After a release went live: whatever was planned for it or an earlier one and is not in it waits for the next.
async fn carry(tx: &Transaction<'_>, project: &str) -> Result<i32, Fault> {
    let next = next(tx, project).await?;
    tx.execute(
        "update items i set release = $2, state = case when found then state else 'planned' end where project = $1 and release < $2 and state <> 'live' and not exists
           (select 1 from items j where j.project = $1 and j.release = $2 and (j.issue = i.issue or j.title = i.title))
           and not exists (select 1 from items j where j.project = $1 and j.release < $2 and j.state <> 'live' and j.id > i.id and (j.issue = i.issue or j.title = i.title))",
        &[&project, &next]).await?;
    tx.execute("delete from items where project = $1 and release < $2 and state <> 'live'", &[&project, &next]).await?;
    tx.execute("delete from releases where project = $1 and version < $2 and phase <> 'live'", &[&project, &next]).await?;
    Ok(next)
}

async fn step(tx: &Transaction<'_>, project: &str, version: i32, phase: &str, sha: Option<&str>, at: Option<f64>) -> Result<(), Fault> {
    tx.execute(
        "update releases set phase = $3, sha = coalesce($4, sha), since = coalesce(to_timestamp($5), now()) where project = $1 and version = $2 and (phase <> $3 or $4 is distinct from sha)",
        &[&project, &version, &phase, &sha, &at]).await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::repeats;

    #[test]
    fn knows_a_line_that_says_the_same_again() {
        assert!(repeats("v12: ladders, the gate in slow motion and a new roof are in. Filming those", "v12: ladders, gate in slow motion, new roof. Running the checks, then release"));
        assert!(!repeats("The fences stand, now their shadows", "Reading how old mills were built, two sources so far"));
        assert!(!repeats("Measuring the well", "Well done"));
    }
}
