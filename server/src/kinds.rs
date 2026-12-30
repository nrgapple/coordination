//! What kind of agent somebody is for now, as an icon with a colour: by its title, what it says, what it is in charge of and the
//! files it works on. kinds.txt says how to recognise it. Nobody has to report it.
use serde_json::{Value, json};
use std::sync::OnceLock;

struct Kind {
    icon: &'static str,
    name: &'static str,
    tone: &'static str,
    words: Vec<(bool, String)>, // whether it may stand further back in a title
    files: Vec<&'static str>,
}
struct Icon {
    name: &'static str,
    parts: Vec<&'static str>,
    tags: Vec<&'static str>,
    picture: &'static str,
}
struct Book {
    roles: Vec<Kind>,
    subjects: Vec<Kind>,
    icons: Vec<Icon>, // by name
}

fn plain(text: &str) -> String {
    let text: String = text.to_lowercase().chars().map(|c| if c.is_alphanumeric() || c == '.' { c } else { ' ' }).collect();
    text.split_whitespace().filter(|w| *w != "root").collect::<Vec<_>>().join(" ")
}

fn book() -> &'static Book {
    static BOOK: OnceLock<Book> = OnceLock::new();
    BOOK.get_or_init(|| {
        let list = |s: &'static str| s.split(',').map(str::trim).filter(|w| !w.is_empty());
        let read = |text: &'static str| text.lines().filter(|l| !l.starts_with('#') && !l.is_empty()).map(|l| {
            let c: Vec<_> = l.split('|').map(str::trim).collect();
            Kind { icon: c[0], name: c[1], tone: c[2], words: list(c[3]).map(|w| (w.starts_with('~'), plain(w))).collect(), files: list(c[4]).collect() }
        }).collect();
        let (roles, subjects) = include_str!("kinds.txt").split_once("\n\n").expect("kinds.txt has two parts");
        let icons = include_str!("icons.txt").lines().skip(1).filter_map(|l| {
            let mut c = l.splitn(3, '|');
            let name = c.next()?;
            Some(Icon { name, parts: name.split('-').collect(), tags: list(c.next()?).collect(), picture: c.next()? })
        }).collect();
        Book { roles: read(roles), subjects: read(subjects), icons }
    })
}

/// How often a word stands in a text, also as "cameras", "drawing" or "filmed".
fn times(text: &str, word: &str) -> i32 {
    let letter = |c: Option<char>| c.is_some_and(|c| c.is_ascii_alphabetic());
    text.match_indices(word).filter(|(at, _)| {
        let rest = &text[at + word.len()..];
        !letter(text[..*at].chars().last()) && ["", "s", "es", "ing", "ed"].iter().any(|end| rest.strip_prefix(end).is_some_and(|r| !letter(r.chars().next())))
    }).count() as i32
}

/// The words of a file's name: bodyParts-2 is body, parts, 2.
fn split(name: &str) -> Vec<String> {
    let mut out = vec![String::new()];
    for c in name.chars() {
        if !c.is_alphanumeric() || c.is_uppercase() {
            out.push(String::new());
        }
        if c.is_alphanumeric() {
            out.last_mut().unwrap().extend(c.to_lowercase());
        }
    }
    out
}

const IDLE: [&str; 30] = ["the", "and", "for", "with", "from", "new", "big", "all", "one", "two", "three", "into", "that", "this", "more", "real", "out", "its", "how", "what",
    "off", "way", "day", "time", "first", "last", "make", "add", "show", "are"];

/// Icon, name and family. The project's own name says nothing about the agent.
fn find(title: &str, project: &str, says: &str, leads: &str, files: &[(Vec<String>, f32)]) -> (&'static str, String, &'static str) {
    let book = book();
    let strip = |text: &str| {
        let (text, name) = (plain(text), plain(project));
        if name.is_empty() { text } else { text.replace(&name, " ").trim().to_string() }
    };
    let (title, says, leads) = (strip(title), strip(says), strip(leads));
    let first = title.split(' ').take(5).collect::<Vec<_>>().join(" ");
    if leads.is_empty() {
        for k in &book.roles {
            if k.words.iter().any(|(far, w)| if *far { times(&first, w) > 0 } else { title.starts_with(w.as_str()) && times(&first, w) > 0 }) {
                return (k.icon, k.name.into(), k.tone);
            }
        }
    }
    // What it does now counts more than what the chat was once called.
    let (mut best, mut most) = (None, 1.9);
    for k in &book.subjects {
        let sum = |text: &str, each: i32, cap: i32| k.words.iter().map(|(_, w)| times(text, w).min(2) * (each + 2 * w.matches(' ').count() as i32)).sum::<i32>().min(cap) as f32;
        let early = if k.words.iter().any(|(_, w)| title.starts_with(w.as_str())) { 1. } else { 0. };
        let work: f32 = files.iter().filter(|(parts, _)| parts.iter().any(|p| k.files.contains(&p.as_str()))).map(|(_, share)| share).sum();
        let points = sum(&title, 3, 5) + early + sum(&says, 2, 6) + sum(&leads, 6, 6) + 8. * work;
        if points > most {
            (best, most) = (Some(k), points);
        }
    }
    if let Some(k) = best {
        return (k.icon, k.name.into(), k.tone);
    }
    let (mut best, mut most) = ("chat-circle-dots", 0.9);
    let words: Vec<_> = title.split(' ').filter(|w| w.len() > 2 && !IDLE.contains(w)).collect();
    for i in &book.icons {
        let points: f32 = words.iter().map(|w| {
            let one = w.strip_suffix('s').unwrap_or(w);
            if i.parts.contains(w) || i.parts.contains(&one) { 4. / i.parts.len() as f32 } else if i.tags.contains(w) || i.tags.contains(&one) { 1. } else { 0. }
        }).sum();
        if points > most {
            (best, most) = (i.name, points);
        }
    }
    let name = if best == "chat-circle-dots" { String::new() } else { let n = best.replace('-', " "); n[..1].to_uppercase() + &n[1..] };
    (best, name, "talk")
}

/// Puts it into what the page gets of each agent, in place of the files, which are nobody's business.
pub fn add(state: &mut Value) {
    let names: Vec<(String, String)> = state["projects"].as_array().into_iter().flatten().map(|p| (word(&p["key"]), word(&p["name"]))).collect();
    for a in state["agents"].as_array_mut().into_iter().flatten() {
        let did = a.as_object_mut().and_then(|a| a.remove("did")).unwrap_or(Value::Null);
        let part = |v: &Value| v.as_object().into_iter().flatten().map(|(k, n)| (k.clone(), n.as_f64().unwrap_or(0.) as f32)).collect::<Vec<_>>();
        let files = part(&did["files"]);
        let all = files.iter().map(|f| f.1).sum::<f32>().max(1.);
        let files: Vec<_> = files.iter().map(|(name, n)| (split(name), n / all)).collect();
        let project = names.iter().find(|p| a["project"] == p.0).map_or("", |p| &p.1);
        let (icon, name, tone) = find(&word(&a["title"]), project, &format!("{} {}", word(&a["short"]), word(&a["now"])), &word(&a["leads"]), &files);
        let mut acts = part(&did["acts"]);
        acts.sort_by(|a, b| b.1.total_cmp(&a.1));
        let all = acts.iter().map(|a| a.1).sum::<f32>();
        let does: Vec<_> = acts.iter().take(2).filter(|a| a.1 >= all * 0.25).filter_map(|a| ACTS.iter().find(|k| k.0 == a.0)).map(|k| k.1).collect();
        a["kind"] = json!({"icon": icon, "name": name, "tone": tone, "does": does.join(" and ")});
    }
}
const ACTS: [(&str, &str); 6] = [("build", "building"), ("check", "checking"), ("read", "reading"), ("look", "looking at pictures"), ("web", "searching the web"), ("send", "directing others")];

fn word(v: &Value) -> String {
    v.as_str().unwrap_or("").into()
}

/// What stands inside an icon's picture, 256 wide and high.
pub fn inside(name: &str) -> Option<&'static str> {
    let icons = &book().icons;
    icons.binary_search_by(|i| i.name.cmp(name)).ok().map(|i| icons[i].picture)
}
pub fn picture(name: &str) -> Option<String> {
    inside(name).map(|p| format!("<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 256 256\" fill=\"currentColor\">{p}</svg>"))
}
