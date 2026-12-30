//! What kind of agent somebody is for now, as an icon with a colour. It picks one itself, from shelf.txt or any other of the
//! library. Until then the board guesses: by its title, what it says, what it is in charge of and the files it works on
//! (kinds.txt). The guess is never told to the agent, which would only nod. It also shows when the work has moved on, and only
//! then the agent is asked again.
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
struct Shelf {
    tone: &'static str,
    about: &'static str,
    icons: Vec<&'static str>,
}
struct Book {
    shelf: Vec<Shelf>,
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
        let shelf = include_str!("shelf.txt").lines().map(|l| {
            let c: Vec<_> = l.split('|').map(str::trim).collect();
            Shelf { tone: c[0], about: c[1], icons: c[2].split(' ').collect() }
        }).collect();
        Book { shelf, roles: read(roles), subjects: read(subjects), icons }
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

/// The icons whose own words are nearest, the best first.
fn nearest(words: &[&str], least: f32) -> Vec<&'static str> {
    let mut found: Vec<_> = book().icons.iter().map(|i| {
        let points: f32 = words.iter().map(|w| {
            let one = w.strip_suffix('s').unwrap_or(w);
            if i.parts.contains(w) || i.parts.contains(&one) { 4. / i.parts.len() as f32 } else if i.tags.contains(w) || i.tags.contains(&one) { 1. } else { 0. }
        }).sum();
        (points, i.name)
    }).filter(|f| f.0 > least).collect();
    found.sort_by(|a, b| b.0.total_cmp(&a.0));
    found.into_iter().map(|f| f.1).collect()
}
fn spoken(icon: &str) -> String {
    let n = icon.replace('-', " ");
    n[..1].to_uppercase() + &n[1..]
}

/// Icon, name and family, and whether it is one of kinds.txt. The project's own name says nothing about the agent.
fn find(title: &str, project: &str, says: &str, leads: &str, files: &[(Vec<String>, f32)]) -> (&'static str, String, &'static str, bool) {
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
                return (k.icon, k.name.into(), k.tone, true);
            }
        }
    }
    // Whoever is in charge of something is that, whatever it is busy with at the moment.
    if let Some(k) = book.subjects.iter().find(|k| k.words.iter().any(|(_, w)| times(&leads, w) > 0)) {
        return (k.icon, k.name.into(), k.tone, true);
    }
    // What it does now counts more than what the chat was once called.
    let (mut best, mut most) = (None, 1.9);
    for k in &book.subjects {
        let sum = |text: &str, each: i32, cap: i32| k.words.iter().map(|(_, w)| times(text, w).min(2) * (each + 2 * w.matches(' ').count() as i32)).sum::<i32>().min(cap) as f32;
        let early = if k.words.iter().any(|(_, w)| title.starts_with(w.as_str())) { 1. } else { 0. };
        let work: f32 = files.iter().filter(|(parts, _)| parts.iter().any(|p| k.files.contains(&p.as_str()))).map(|(_, share)| share).sum();
        let points = sum(&title, 3, 5) + early + sum(&says, 2, 6) + 8. * work;
        if points > most {
            (best, most) = (Some(k), points);
        }
    }
    if let Some(k) = best {
        return (k.icon, k.name.into(), k.tone, true);
    }
    let words: Vec<_> = title.split(' ').filter(|w| w.len() > 2 && !IDLE.contains(w)).collect();
    match nearest(&words, 0.9).first() {
        Some(icon) => (icon, spoken(icon), "talk", false),
        None => ("chat-circle-dots", String::new(), "talk", false),
    }
}

/// What the board knows of an agent, as the page's data has it.
fn guess(a: &Value, project: &str, did: &Value) -> (&'static str, String, &'static str, bool) {
    let files = part(&did["files"]);
    let all = files.iter().map(|f| f.1).sum::<f32>().max(1.);
    let files: Vec<_> = files.iter().map(|(name, n)| (split(name), n / all)).collect();
    find(&word(&a["title"]), project, &format!("{} {}", word(&a["short"]), word(&a["now"])), &word(&a["leads"]), &files)
}
fn part(v: &Value) -> Vec<(String, f32)> {
    v.as_object().into_iter().flatten().map(|(k, n)| (k.clone(), n.as_f64().unwrap_or(0.) as f32)).collect()
}

/// "film-strip Motion from film", as an agent says it of itself: the icon, and what it is. Without such an icon: those near it.
fn pick(said: &str) -> Result<(&'static str, String), Vec<&'static str>> {
    let icons = &book().icons;
    let words: Vec<_> = said.split(|c: char| c.is_whitespace() || ",:;|".contains(c)).filter(|w| !w.is_empty()).collect();
    for n in (1..=words.len().min(4)).rev() {
        if let Ok(at) = icons.binary_search_by(|i| i.name.cmp(words[..n].join("-").to_lowercase().as_str())) {
            let name: String = words[n..].join(" ").trim_start_matches(['-', ' ']).chars().take(40).collect();
            let first = name.chars().next().map(|c| c.to_uppercase().collect::<String>() + &name[c.len_utf8()..]);
            return Ok((icons[at].name, first.unwrap_or_else(|| spoken(icons[at].name))));
        }
    }
    let plain = plain(said);
    Err(nearest(&plain.split(' ').collect::<Vec<_>>(), 0.).into_iter().take(6).collect())
}

/// Somebody has said something. `kept` is what the board remembers of its icon, `said` the one it picks now. Gives back what to
/// remember, and what to tell it. It is asked twice at most for a first icon, and again only when what it does has changed and
/// stayed so for two reports.
pub fn heard(kept: &Value, said: Option<&str>, a: &Value, project: &str, did: &Value, now: i64, busy: bool) -> (Value, Option<String>) {
    let (_, kind, _, sure) = guess(a, project, did);
    let mut kept = if kept.is_object() { kept.clone() } else { json!({}) };
    if let Some(said) = said {
        return match pick(said) {
            Ok((icon, name)) => (json!({"icon": icon, "name": name, "for": if sure { json!(kind) } else { Value::Null }, "asked": now}), None),
            Err(near) => (kept, Some(format!("There is no icon {}. {}", said.split_whitespace().next().unwrap_or(""), if near.is_empty() { "`board` with id icons lists them".into() } else { format!("Near it: {}", near.join(", ")) }))),
        };
    }
    let waited = now - kept["asked"].as_i64().unwrap_or(0) > 1200;
    let Some(icon) = kept["icon"].as_str().map(str::to_string) else {
        let times = kept["times"].as_i64().unwrap_or(0);
        if !busy || times > 1 || !waited {
            return (kept, None);
        }
        return (json!({"times": times + 1, "asked": now}), Some("You have no icon on the page yet. Please pick it now: `board` with id icons lists them, then send this line again with icon: the name of the one that fits what you do, and what you are in 1 to 3 words".into()));
    };
    if !sure || kept["for"] == json!(kind) {
        kept["next"] = Value::Null;
    } else if kept["for"].is_null() {
        kept["for"] = json!(kind);
    } else if kept["next"] != json!(kind) {
        kept["next"] = json!(kind);
    } else if busy && waited {
        let name = word(&kept["name"]);
        (kept["for"], kept["next"], kept["asked"]) = (json!(kind), Value::Null, json!(now));
        return (kept, Some(format!("Your work seems to have moved on since you picked the icon {icon} ({name}). If another one says better what you do now, pick it: `board` with id icons")));
    }
    (kept, None)
}

/// The icons to pick from, and which of them others at work have picked.
pub fn shelf(state: &Value, project: Option<&str>, me: Option<&str>) -> String {
    let mut out = String::from("Pick the one that fits the kind of work you do, not the task of the moment. The others here work on the same project, so its subject says nothing about you: what is your part in it? Then `now` with icon: its name and what you are in 1 to 3 words, such as \"acorn Squirrel expert\". Any other icon of Phosphor's works too.");
    for s in &book().shelf {
        out += &format!("\n{}: {}", s.about, s.icons.join(" "));
    }
    let taken: Vec<_> = state["agents"].as_array().into_iter().flatten().filter(|a| a["kind"]["own"] == true && a["state"] == "working" && a["id"].as_str() != me && project.is_none_or(|p| a["project"] == p))
        .map(|a| format!("{} (A{})", word(&a["kind"]["icon"]), a["n"])).collect();
    if !taken.is_empty() {
        out += &format!("\nOthers have {}", taken.join(", "));
    }
    out
}

/// Puts it into what the page gets of each agent, in place of the files, which are nobody's business.
pub fn add(state: &mut Value) {
    let names: Vec<(String, String)> = state["projects"].as_array().into_iter().flatten().map(|p| (word(&p["key"]), word(&p["name"]))).collect();
    for a in state["agents"].as_array_mut().into_iter().flatten() {
        let mut take = |k: &str| a.as_object_mut().and_then(|a| a.remove(k)).unwrap_or(Value::Null);
        let (did, own) = (take("did"), take("icon"));
        let mut acts = part(&did["acts"]);
        acts.sort_by(|a, b| b.1.total_cmp(&a.1));
        let all = acts.iter().map(|a| a.1).sum::<f32>();
        let does: Vec<_> = acts.iter().take(2).filter(|a| a.1 >= all * 0.25).filter_map(|a| ACTS.iter().find(|k| k.0 == a.0)).map(|k| k.1).collect();
        let does = does.join(" and ");
        a["kind"] = if let Some(icon) = own["icon"].as_str() {
            let tone = book().shelf.iter().find(|s| s.icons.contains(&icon)).map_or("talk", |s| s.tone);
            json!({"icon": icon, "name": own["name"], "tone": tone, "does": does, "own": true})
        } else {
            let project = names.iter().find(|p| a["project"] == p.0).map_or("", |p| &p.1);
            let (icon, name, tone, _) = guess(a, project, &did);
            json!({"icon": icon, "name": name, "tone": tone, "does": does})
        };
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_icon_named_here_exists() {
        let book = book();
        for icon in book.roles.iter().chain(&book.subjects).map(|k| k.icon).chain(book.shelf.iter().flat_map(|s| s.icons.iter().copied())) {
            assert!(inside(icon).is_some(), "{icon}");
        }
        for k in book.roles.iter().chain(&book.subjects) {
            assert!(book.shelf.iter().any(|s| s.icons.contains(&k.icon)), "{} is not on the shelf", k.icon);
        }
    }

    #[test]
    fn picks_what_it_is_told() {
        assert_eq!(pick("film-strip Motion from film"), Ok(("film-strip", "Motion from film".into())));
        assert_eq!(pick("Film strip: cutter"), Ok(("film-strip", "Cutter".into())));
        assert_eq!(pick("video-camera"), Ok(("video-camera", "Video camera".into())));
        assert!(pick("restaurant").is_err_and(|near| !near.is_empty()));
        assert!(pick("qwertz").is_err_and(|near| near.is_empty()));
    }

    #[test]
    fn who_is_in_charge_is_that() {
        let a = json!({"title": "Improve the ladder", "now": "The fight of the geese as a scene, more punches", "short": "Goose fight"});
        assert_eq!(guess(&a, "", &Value::Null).0, "hand-fist");
        let mut a = a;
        a["leads"] = json!("releases");
        assert_eq!(guess(&a, "", &Value::Null).0, "rocket-launch");
    }

    #[test]
    fn asks_only_when_it_has_to() {
        let film = json!({"title": "Motion capture of the ladder", "now": "", "short": ""});
        let ship = json!({"title": "Motion capture of the ladder", "now": "Release v12 is live, the release checks passed", "short": "Release v12", "leads": "releases"});
        let hear = |kept: &Value, said: Option<&str>, a: &Value, now: i64| heard(kept, said, a, "", &Value::Null, now, true);
        let (kept, told) = hear(&Value::Null, None, &film, 10_000);
        assert!(told.unwrap().starts_with("You have no icon"));
        let (kept, told) = hear(&kept, None, &film, 10_100);
        assert!(told.is_none());
        let (kept, told) = hear(&kept, None, &film, 12_000);
        assert!(told.is_some());
        assert!(hear(&kept, None, &film, 99_000).1.is_none(), "asked a third time");
        let (kept, told) = hear(&kept, Some("film-strip Cutter"), &film, 12_100);
        assert!(told.is_none() && kept["icon"] == "film-strip" && kept["name"] == "Cutter");
        // Once is no change. The second time in a row it is, and then it is left alone.
        let (once, told) = hear(&kept, None, &ship, 20_000);
        assert!(told.is_none());
        assert!(hear(&hear(&once, None, &film, 20_100).0, None, &ship, 20_200).1.is_none());
        let (twice, told) = hear(&once, None, &ship, 20_100);
        assert!(told.unwrap().contains("film-strip (Cutter)") && twice["icon"] == "film-strip");
        assert!(hear(&twice, None, &ship, 30_000).1.is_none());
    }
}
