//! The picture that messengers show of a link: the name, and a small tree with the icons of those who work there.
use crate::kinds;
use resvg::{tiny_skia, usvg};
use serde_json::Value;
use std::sync::LazyLock;

/// An icon, its family and whether its agent is at work.
pub type Who = (String, String, bool);

const GO: &str = "#50fa7b";
fn colour(tone: &str) -> &'static str {
    match tone { "motion" => "#ff79c6", "look" => "#8be9fd", "build" => "#6fd9c0", "ship" => "#bd93f9", "study" => "#e3cfa4", _ => "#f8f8f2" }
}
fn safe(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;")
}

fn tile((icon, tone, busy): &Who, x: f32, y: f32, size: f32) -> String {
    let (c, k) = (colour(tone), size * 0.6 / 256.);
    let mut out = format!("<rect x='{}' y='{}' width='{size}' height='{size}' rx='{}' fill='#343746' stroke='{c}' stroke-opacity='.55' stroke-width='3'/>\
        <g transform='translate({} {}) scale({k})' fill='{c}'>{}</g>", x - size / 2., y - size / 2., size * 0.27, x - size * 0.3, y - size * 0.3, kinds::inside(icon).unwrap_or(""));
    if *busy {
        out += &format!("<circle cx='{}' cy='{}' r='13' fill='{GO}' stroke='#2d2e3d' stroke-width='6'/>", x + size / 2. - 6., y + size / 2. - 6.);
    }
    out
}
fn line(x0: f32, y0: f32, x1: f32, y1: f32, busy: bool) -> String {
    let m = (x0 + x1) / 2.;
    format!("<path d='M{x0} {y0}C{m} {y0} {m} {y1} {x1} {y1}' fill='none' stroke='{}' stroke-opacity='.75' stroke-width='5'/>", if busy { GO } else { "#6272a4" })
}

/// One line, or two when the name is long and has a gap to break at.
fn lines(name: &str) -> Vec<String> {
    let all = name.chars().count();
    let gap = name.char_indices().filter(|(_, c)| *c == ' ').map(|(i, _)| i).min_by_key(|i| (name[..*i].chars().count() as i32 * 2 - all as i32).abs());
    match gap {
        Some(at) if all > 13 => vec![name[..at].into(), name[at + 1..].into()],
        _ => vec![name.into()],
    }
}

fn draw(name: &str, who: &[Who]) -> String {
    let mut svg = String::from("<svg xmlns='http://www.w3.org/2000/svg' width='1200' height='630'><radialGradient id='g' cx='.74' cy='.5' r='.55'><stop stop-color='#3e3a59'/><stop offset='1' stop-color='#282a36'/></radialGradient>\
        <rect width='1200' height='630' fill='#282a36'/><rect width='1200' height='630' fill='url(#g)'/>");
    if let Some((first, others)) = who.split_first() {
        let (mids, ends) = others.split_at(others.len().min(3));
        let rows: &[f32] = match mids.len() { 0 => &[], 1 => &[315.], 2 => &[185., 445.], _ => &[130., 315., 500.] };
        // The ends hang on the first and the last, two each.
        let ends: Vec<_> = ends.iter().take(4).enumerate().map(|(i, w)| {
            let from = if i < 2 { rows[0] } else { rows[rows.len() - 1] };
            (w, from, if i % 2 == 0 { from - 64. } else { from + 68. })
        }).collect();
        for (w, y) in mids.iter().zip(rows) {
            svg += &line(690., 315., 860., *y, w.2);
        }
        for (w, from, y) in &ends {
            svg += &line(930., *from, 1060., *y, w.2);
        }
        svg += &tile(first, 660., 315., 136.);
        for (w, y) in mids.iter().zip(rows) {
            svg += &tile(w, 900., *y, 112.);
        }
        for (w, _, y) in &ends {
            svg += &tile(w, 1092., *y, 86.);
        }
    }
    let logo = include_str!("../../web/icon.svg");
    let logo = logo.split_once('>').map_or("", |l| l.1).trim_end().trim_end_matches("</svg>");
    let name = lines(name);
    let long = name.iter().map(|l| l.chars().count()).max().unwrap_or(1);
    let size = (480. / (long as f32 * 0.57)).clamp(40., 92.);
    let mut y = 345. - (name.len() as f32 - 1.) * size * 0.35;
    svg += &format!("<g transform='translate(72 {}) scale(3.1)'>{logo}</g>", y - size * 0.75 - 134.);
    for l in &name {
        let l: String = if l.chars().count() > 20 { l.chars().take(19).chain(['…']).collect() } else { l.clone() };
        svg += &format!("<text x='70' y='{y}' font-family='Inter' font-weight='700' font-size='{size}' letter-spacing='{}' fill='#f8f8f2'>{}</text>", size * -0.035, safe(&l));
        y += size * 1.05;
    }
    y += 46. - size * 0.35;
    for l in ["Who is working on what,", "and what ships next."] {
        svg += &format!("<text x='72' y='{y}' font-family='Inter' font-weight='500' font-size='36' letter-spacing='-.6' fill='#abb2cf'>{l}</text>");
        y += 46.;
    }
    svg + "</svg>"
}

static FONTS: LazyLock<usvg::FontdbResolver> = LazyLock::new(|| {
    usvg::FontdbResolver::new(|| {
        let mut fonts = usvg::fontdb::Database::new();
        fonts.load_font_data(include_bytes!("../fonts/inter-500.ttf").to_vec());
        fonts.load_font_data(include_bytes!("../fonts/inter-700.ttf").to_vec());
        fonts
    })
});

pub fn png(name: &str, who: &[Who]) -> Option<Vec<u8>> {
    let fonts = usvg::Resolvers { font: &*FONTS, ..Default::default() };
    let tree = usvg::Tree::from_str(&draw(name, who), &usvg::Options::default(), &fonts).ok()?;
    let mut picture = tiny_skia::Pixmap::new(1200, 630)?;
    resvg::render(&tree, tiny_skia::Transform::identity(), &mut picture.as_mut());
    picture.encode_png().ok()
}

/// Who stands in the picture of a project: whoever leads, those at work, those who have finished last. No icon twice.
pub fn who(state: &Value, project: &Value) -> Vec<Who> {
    let mut all: Vec<_> = state["agents"].as_array().into_iter().flatten().filter(|a| &a["project"] == project && a["kind"]["name"] != "").collect();
    all.sort_by_key(|a| (a["leads"].is_null(), a["state"] != "working", a["parent"].is_string(), -a["changed"].as_i64().unwrap_or(0)));
    let mut out: Vec<Who> = vec![];
    for a in all {
        let icon = a["kind"]["icon"].as_str().unwrap_or("");
        if out.len() < 8 && out.iter().all(|w| w.0 != icon) {
            out.push((icon.into(), a["kind"]["tone"].as_str().unwrap_or("").into(), a["state"] == "working"));
        }
    }
    out
}

/// The picture of the whole page.
pub static ALL: LazyLock<Vec<u8>> = LazyLock::new(|| {
    let who = [("rocket-launch", "ship", true), ("person-simple-run", "motion", true), ("paint-brush", "look", true), ("video-camera", "look", true), ("eye", "study", true),
        ("book-open-text", "study", false), ("cube", "build", true), ("microphone-stage", "talk", false)];
    png("Coordination", &who.map(|(icon, tone, busy)| (icon.to_string(), tone.to_string(), busy))).unwrap_or_default()
});

#[cfg(test)]
mod tests {
    /// Every name gets a picture. With PICTURES=FOLDER they are kept there to be looked at.
    #[test]
    fn draws_every_name() {
        let who: Vec<super::Who> = [("person-simple-run", "motion", true), ("rocket-launch", "ship", true), ("cube", "build", false), ("paint-brush", "look", true), ("eye", "study", false)]
            .map(|(i, t, b)| (i.into(), t.into(), b)).into();
        for (i, (name, n)) in [("Orchard", 5), ("Big Garden", 3), ("The Long Garden Wall Project", 2), ("Extraordinarilylongword", 1), ("A <b> & C", 0)].into_iter().enumerate() {
            let png = super::png(name, &who[..n]).unwrap();
            assert!(png.starts_with(b"\x89PNG") && png.len() > 10_000, "{name}: {}", png.len());
            if let Ok(at) = std::env::var("PICTURES") {
                std::fs::write(format!("{at}/preview-{i}.png"), png).unwrap();
            }
        }
        assert!(super::ALL.len() > 10_000);
        if let Ok(at) = std::env::var("PICTURES") {
            std::fs::write(format!("{at}/preview-all.png"), super::ALL.as_slice()).unwrap();
        }
    }
}
