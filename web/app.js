"use strict"
// Draws /api/state: who works on what in each project, and what goes into which release. Read only. Agents write through MCP.
// Whoever was given a link gets the same page at /s/…, with one project and without what belongs to the owner.

const STEPS = [["planned", "Planned"], ["combining", "Combining"], ["testing", "Testing"], ["passed", "Passed"], ["live", "Live"]]
const PHASE = { planned: "Planned", combining: "Combining", testing: "In testing", failed: "Checks failed", passed: "Checks passed", deploying: "Deploying", live: "Live" }
const ITEM = { planned: "Planned", working: "In work", ready: "Ready", merged: "Merged", live: "Live" }
const STATE = { working: "Working", waits: "Waits", waiting: "Waiting for its agents", lost: "Not heard from", idle: "Idle", failed: "Failed", stopped: "Stopped", blocked: "Stuck", done: "Done" }
const LOST = 150   // seconds after which a computer counts as gone. The server has the same number.
const $ = id => document.getElementById(id)

const HOURS = [[0, "Off"], [3, "3 h"], [24, "Day"]]

let state = null, etag = "", heard = 0, skew = 0, came = Date.now() / 1000
let pick = "", half = "agents"   // the project that is looked at, empty for all, and on a phone which half of it
const opened = new Set()         // what the reader has unfolded, by key, so a redraw keeps it

const guest = "guest" in document.body.dataset
const api = guest ? location.pathname.replace(/\/+$/, "") : ""

// What the reader chose stays on this device. Whoever opens a shared link begins with what the project looks like as a whole: the
// tree from left to right, and on every card what is being done.
const own = guest ? "guest " : "", first = guest ? { across: "1", details: "0", doing: "1" } : {}
const kept = {
  get: key => { try { return localStorage.getItem(own + key) ?? first[key] ?? null } catch { return first[key] ?? null } },
  set: (key, value) => { try { localStorage.setItem(own + key, value) } catch { /* a private window */ } },
}
// How many hours back finished agents are shown, whether agents sent by others are, and in the tree from left to right what
// stands on a card: everything, or on a small one the title of the chat or what the agent is doing.
const show = { finished: Number(kept.get("finished") ?? 3), subagents: kept.get("subagents") !== "0", across: kept.get("across") === "1", details: kept.get("details") !== "0", doing: kept.get("doing") === "1" }

function h(tag, props, ...kids) {
  const e = document.createElement(tag)
  for (const [k, v] of Object.entries(props || {})) {
    if (v == null || v === false) continue
    if (k === "onclick") e.onclick = v
    else e.setAttribute(k, v === true ? "" : v)
  }
  e.append(...kids.flat(9).filter(k => k != null && k !== false && k !== ""))
  return e
}

function svg(tag, props, ...kids) {
  const e = document.createElementNS("http://www.w3.org/2000/svg", tag)
  for (const [k, v] of Object.entries(props)) e.setAttribute(k, v)
  e.append(...kids)
  return e
}

function icon(name) {
  const paths = {
    copy: "M6 6V3.5h6.500v7H10M3.500 5.500H10v7H3.500z",
    mini: "M2.500 5.500h11v5.500h-11zM5 13h6",
    laptop: "M3.500 4h9v6.500h-9zM1.500 12.500h13",
    tower: "M4.500 2h7v12h-7zM7 5h2M7 7.500h2M8 11.500h.01",
    warn: "M8 2.500 14.500 13.500h-13zM8 6.500v3.500M8 11.800h.01",
    more: "M6 4l4 4-4 4",
    log: "M8 4.500V8l2.500 1.500M2.500 8a5.500 5.500 0 1 0 1.700-4L2.500 5.500M2.500 2.500v3h3",
    bell: "M4 11.500V7.500a4 4 0 0 1 8 0v4M2.500 11.500h11M6.800 13.800h2.400",
    clock: "M8 2.500a5.500 5.500 0 1 0 0 11 5.500 5.500 0 0 0 0-11M8 5v3l2 1.500",
    check: "M3 8.500l3.200 3.200L13 4.800",
    reply: "M2.500 3.500h11v7.500H7.500l-3 2.500V11h-2z",
    x: "M4.500 4.500l7 7M11.500 4.500l-7 7",
    pick: "M8 2.500 13.500 8 8 13.500 2.500 8z",
    on: "M3 3h10v10H3zM5.500 8l2 2 3-4",
    off: "M3 3h10v10H3z",
    panel: "M2.500 3h11v10h-11zM6.500 3v10",
    share: "M8 9.500V2M5.300 4.700 8 2l2.700 2.700M5 7H3.500v7h9V7H11",
    dots: "M3.500 8h.01M8 8h.01M12.500 8h.01",
    across: "M1.500 6h4v4h-4zM5.500 8h5M8 8V3.500h2.500M8 8v4.500h2.500M10.500 2h4v3h-4zM10.500 6.500h4v3h-4zM10.500 11h4v3h-4z",
    look: "M2 4.500h6.500M12.500 4.500H14M2 11.500h1.500M7.500 11.500H14M10.500 2.500v4M5.500 9.500v4",
    all: "M3 3h4v4H3zM9 3h4v4H9zM3 9h4v4H3zM9 9h4v4H9z",
  }
  return svg("svg", { viewBox: "0 0 16 16", "aria-hidden": "true", class: `icon i-${name}` }, svg("path", { d: paths[name] || paths.laptop }))
}

// Whose model an agent runs on. The two marks are from Simple Icons and belong to Anthropic and OpenAI.
const MAKERS = {
  claude: ["Claude", /^claude/, "m4.7144 15.9555 4.7174-2.6471.079-.2307-.079-.1275h-.2307l-.7893-.0486-2.6956-.0729-2.3375-.0971-2.2646-.1214-.5707-.1215-.5343-.7042.0546-.3522.4797-.3218.686.0608 1.5179.1032 2.2767.1578 1.6514.0972 2.4468.255h.3886l.0546-.1579-.1336-.0971-.1032-.0972L6.973 9.8356l-2.55-1.6879-1.3356-.9714-.7225-.4918-.3643-.4614-.1578-1.0078.6557-.7225.8803.0607.2246.0607.8925.686 1.9064 1.4754 2.4893 1.8336.3643.3035.1457-.1032.0182-.0728-.164-.2733-1.3539-2.4467-1.445-2.4893-.6435-1.032-.17-.6194c-.0607-.255-.1032-.4674-.1032-.7285L6.287.1335 6.6997 0l.9957.1336.419.3642.6192 1.4147 1.0018 2.2282 1.5543 3.0296.4553.8985.2429.8318.091.255h.1579v-.1457l.1275-1.706.2368-2.0947.2307-2.6957.0789-.7589.3764-.9107.7468-.4918.5828.2793.4797.686-.0668.4433-.2853 1.8517-.5586 2.9021-.3643 1.9429h.2125l.2429-.2429.9835-1.3053 1.6514-2.0643.7286-.8196.85-.9046.5464-.4311h1.0321l.759 1.1293-.34 1.1657-1.0625 1.3478-.8804 1.1414-1.2628 1.7-.7893 1.36.0729.1093.1882-.0183 2.8535-.607 1.5421-.2794 1.8396-.3157.8318.3886.091.3946-.3278.8075-1.967.4857-2.3072.4614-3.4364.8136-.0425.0304.0486.0607 1.5482.1457.6618.0364h1.621l3.0175.2247.7892.522.4736.6376-.079.4857-1.2142.6193-1.6393-.3886-3.825-.9107-1.3113-.3279h-.1822v.1093l1.0929 1.0686 2.0035 1.8092 2.5075 2.3314.1275.5768-.3218.4554-.34-.0486-2.2039-1.6575-.85-.7468-1.9246-1.621h-.1275v.17l.4432.6496 2.3436 3.5214.1214 1.0807-.17.3521-.6071.2125-.6679-.1214-1.3721-1.9246L14.38 17.959l-1.1414-1.9428-.1397.079-.674 7.2552-.3156.3703-.7286.2793-.6071-.4614-.3218-.7468.3218-1.4753.3886-1.9246.3157-1.53.2853-1.9004.17-.6314-.0121-.0425-.1397.0182-1.4328 1.9672-2.1796 2.9446-1.7243 1.8456-.4128.164-.7164-.3704.0667-.6618.4008-.5889 2.386-3.0357 1.4389-1.882.929-1.0868-.0062-.1579h-.0546l-6.3385 4.1164-1.1293.1457-.4857-.4554.0608-.7467.2307-.2429 1.9064-1.3114Z"],
  openai: ["OpenAI", /^(gpt|codex|o\d)/, "M22.2819 9.8211a5.9847 5.9847 0 0 0-.5157-4.9108 6.0462 6.0462 0 0 0-6.5098-2.9A6.0651 6.0651 0 0 0 4.9807 4.1818a5.9847 5.9847 0 0 0-3.9977 2.9 6.0462 6.0462 0 0 0 .7427 7.0966 5.98 5.98 0 0 0 .511 4.9107 6.051 6.051 0 0 0 6.5146 2.9001A5.9847 5.9847 0 0 0 13.2599 24a6.0557 6.0557 0 0 0 5.7718-4.2058 5.9894 5.9894 0 0 0 3.9977-2.9001 6.0557 6.0557 0 0 0-.7475-7.0729zm-9.022 12.6081a4.4755 4.4755 0 0 1-2.8764-1.0408l.1419-.0804 4.7783-2.7582a.7948.7948 0 0 0 .3927-.6813v-6.7369l2.02 1.1686a.071.071 0 0 1 .038.052v5.5826a4.504 4.504 0 0 1-4.4945 4.4944zm-9.6607-4.1254a4.4708 4.4708 0 0 1-.5346-3.0137l.142.0852 4.783 2.7582a.7712.7712 0 0 0 .7806 0l5.8428-3.3685v2.3324a.0804.0804 0 0 1-.0332.0615L9.74 19.9502a4.4992 4.4992 0 0 1-6.1408-1.6464zM2.3408 7.8956a4.485 4.485 0 0 1 2.3655-1.9728V11.6a.7664.7664 0 0 0 .3879.6765l5.8144 3.3543-2.0201 1.1685a.0757.0757 0 0 1-.071 0l-4.8303-2.7865A4.504 4.504 0 0 1 2.3408 7.872zm16.5963 3.8558L13.1038 8.364 15.1192 7.2a.0757.0757 0 0 1 .071 0l4.8303 2.7913a4.4944 4.4944 0 0 1-.6765 8.1042v-5.6772a.79.79 0 0 0-.407-.667zm2.0107-3.0231l-.142-.0852-4.7735-2.7818a.7759.7759 0 0 0-.7854 0L9.409 9.2297V6.8974a.0662.0662 0 0 1 .0284-.0615l4.8303-2.7866a4.4992 4.4992 0 0 1 6.6802 4.66zM8.3065 12.863l-2.02-1.1638a.0804.0804 0 0 1-.038-.0567V6.0742a4.4992 4.4992 0 0 1 7.3757-3.4537l-.142.0805L8.704 5.459a.7948.7948 0 0 0-.3927.6813zm1.0976-2.3654l2.602-1.4998 2.6069 1.4998v2.9994l-2.5974 1.4997-2.6067-1.4997Z"],
}
function maker(id) {
  const [key, [name, , d]] = Object.entries(MAKERS).find(([, [, test]]) => test.test(id)) || [null, []]
  return key && h("span", { class: `maker ${key}`, role: "img", "aria-label": `${name}, ${model(id)}`, title: `${name}, ${model(id)}` }, svg("svg", { viewBox: "0 0 24 24", "aria-hidden": "true" }, svg("path", { d })))
}

// ---- words

const now = () => Date.now() / 1000 + skew
function span(s) {
  s = Math.max(0, s)
  if (s < 60) return Math.floor(s) + " s"
  const m = Math.floor(s / 60)
  if (m < 60) return m + " min"
  if (m < 24 * 60) return Math.floor(m / 60) + " h" + (m % 60 && m < 600 ? ` ${m % 60} min` : "")
  return Math.floor(m / 1440) + " d"
}
// A time that counts on by itself between two redraws.
const since = (at, before = "", after = "") => h("time", { "data-at": at, "data-before": before, "data-after": after, title: new Date(at * 1000).toLocaleString() }, before + span(now() - at) + after)
const clock = at => new Date(at * 1000).toLocaleTimeString([], { hour: "numeric", minute: "2-digit" })
function day(at) {
  const d = new Date(at * 1000), days = Math.round((new Date().setHours(0, 0, 0, 0) - new Date(d).setHours(0, 0, 0, 0)) / 864e5)
  return days <= 0 ? "Today" : days === 1 ? "Yesterday" : d.toLocaleDateString([], { weekday: "long", month: "short", day: "numeric" })
}
const count = (n, one, many = one + "s") => `${n} ${n === 1 ? one : many}`
function model(id = "") {
  const c = id.match(/^claude-([a-z]+)-(\d+)(?:-(\d+))?/), g = id.match(/^gpt-([\d.]+)-?(\w*)/), big = s => s[0].toUpperCase() + s.slice(1)
  return c ? `${big(c[1])} ${c[2]}${c[3] ? "." + c[3] : ""}` : g ? `${g[2] ? big(g[2]) : "GPT"} ${g[1]}` : id
}

// ---- what stands there until the real thing has come: its outline, never a word or a wheel

const bone = share => h("i", { class: `bone b${share}` })
function outline() {
  const card = () => h("div", { class: "card" }, h("div", { class: "head" }, bone(60), bone(90), bone(40))), flat = across()
  tight()
  const team = h("ul", { class: flat ? "next" : "team" }, [1, 2, 3].map(() => h("li", null, card())))
  document.body.dataset.half = half
  document.body.toggleAttribute("data-across", flat)
  document.body.toggleAttribute("data-releases", kept.get("releases") === "1")
  put($("name"), bone(40))
  put($("projects"), [75, 60, 75, 40].map(n => h("a", null, h("i", { class: "tile bone" }), h("span", { class: "name" }, bone(n)))))
  put($("machines"), [1, 2, 3].map(() => h("li", null, h("b", null, bone(75)), h("span", null, bone(60)))))
  put($("filters"), wide.matches && bone(40))
  put($("boxes"), !wide.matches && bone(90))
  put($("wood"), h("ul", { class: flat ? "across" : "roots", "data-small": !show.details }, h("li", null, card(), team)))
  airy(); wires()
  put($("releases"), h("div", { class: "current" }, h("article", { class: "release" }, [40, 90, 75, 90, 60, 90].map(n => bone(n)))))
}

// ---- things that copy

const plain = s => s.replace(/[[\]]/g, "")
const machine = id => state.machines.find(m => m.id === id)
const link = a => guest ? `A${a.n} ${plain(a.title)}` : `A${a.n} [${plain(a.title)}](t3-thread://v2/${machine(a.machine)?.env}/${a.id})`
const copyRelease = r => [`${project(r.project).name} v${r.version} (${PHASE[r.phase].toLowerCase()})`, ...r.items.map(i => `- ${i.issue ? `#${i.issue} ` : ""}${i.title} (${[ITEM[i.state].toLowerCase(), i.agent && `A${i.agent}`, late(i)].filter(Boolean).join(", ")})`)].join("\n")

let hide
function say(text) {
  $("toast").textContent = text
  $("toast").className = "on"
  clearTimeout(hide)
  hide = setTimeout(() => { $("toast").className = "" }, 1800)
}
async function copy(text, what) {
  try {
    await navigator.clipboard.writeText(text)
    say(`Copied ${what}`)
  } catch {
    say("The browser did not allow copying")
  }
}
const pill = (label, text, key) => h("button", { class: "pill", "data-key": `copy ${key || label}`, "aria-label": `Copy ${label}`, title: "Copy", onclick: () => copy(text(), label) }, label, icon("copy"))

function fold(key, draw) {
  opened.has(key) ? opened.delete(key) : opened.add(key)
  draw()
  if (across() && opened.has(key) && /^A\d+$/.test(key)) centre($(key).firstElementChild)
}

// ---- what happened. Asked for only when somebody unfolds it, and again when something is new.

const logs = new Map()
function told(project, thing) {
  const key = `${project} ${thing}`, had = logs.get(key) || {}
  if (had.etag !== etag) {
    logs.set(key, { ...had, etag })
    fetch(`${api}/api/log?${new URLSearchParams({ project, thing })}`).then(r => r.ok ? r.json() : null).then(list => {
      if (list) logs.get(key).list = [...list, ...(had.list || []).filter(e => e.id < list.at(-1)?.id)]
      if (list && getSelection().isCollapsed) draw()
    }).catch(() => {})
  }
  return had.list
}
async function older(project, thing) {
  const had = logs.get(`${project} ${thing}`)
  const r = await fetch(`${api}/api/log?${new URLSearchParams({ project, thing, before: had.list.at(-1).id })}`)
  const list = r.ok ? await r.json() : []
  had.list = [...had.list, ...list]; had.end = !list.length
  draw()
}
const stamp = at => h("time", { title: new Date(at * 1000).toLocaleString() }, clock(at))

// First the latest few. everything: with whom it was about, for the history of a whole project.
// line: what the card says above already.
function timeline(project, thing, everything, line) {
  const all = told(project, thing), list = line && all?.[0]?.text === `“${line}”` ? all.slice(1) : all, key = `log ${project} ${thing}`, open = opened.has(key) || everything
  if (!list) return h("ol", { class: "log", "aria-busy": "true", "aria-label": "Loading" }, [90, 60, 75].map(n => h("li", null, bone(60), bone(n))))
  const had = logs.get(`${project} ${thing}`)
  return [h("ol", { class: "log", "aria-label": "What happened" }, (open ? list : list.slice(0, 4)).flatMap((e, i, those) => [day(e.at) !== (i ? day(those[i - 1].at) : "Today") && h("li", { class: "day" }, day(e.at)), h("li", null, stamp(e.at),
      h("span", null, everything && [h("b", null, e.thing), " ", e.kind === "agent" && e.name && h("small", null, `${e.name}: `)], e.text, e.who?.[0] === "A" && e.who !== e.thing && h("small", null, ` by ${e.who}`)))])),
    !open && list.length > 4 ? h("button", { class: "unfold", "data-key": key, onclick: () => fold(key, draw) }, `Show ${all.length === 100 ? "all" : list.length - 4 + " more"}`)
      : open && all.length >= 100 && !had.end && h("button", { class: "unfold", "data-key": `older ${key}`, onclick: () => older(project, thing) }, "Show older")]
}

// ---- projects

const OTHER = { key: "", name: "Other" }
const project = key => state.projects.find(p => p.key === key) || OTHER
const inside = a => !pick || a.project === pick

// Its emoji, else its first letters on a colour that is always the same for it.
function tile(p) {
  const letters = p.name.split(/[\s-]+/).filter(Boolean).slice(0, 2).map(w => w[0].toUpperCase()).join("")
  const tone = [...p.key].reduce((n, c) => (n * 31 + c.charCodeAt(0)) >>> 0, 7) % 6
  return p.icon ? h("span", { class: "tile emoji", "aria-hidden": "true" }, p.icon) : h("span", { class: "tile", "data-tone": tone, "aria-hidden": "true" }, letters)
}

function drawProjects() {
  const row = (key, name, picture, list) => {
    const n = list.filter(a => look(a) === "working").length, stuck = list.some(a => a.flag === "blocked")
    return h("a", { href: `#${key || "all"}`, "data-key": `project ${key}`, title: name, "aria-current": pick === key && "page" }, picture, h("span", { class: "name" }, name),
      stuck ? h("span", { class: "n stuck" }, "Stuck") : n > 0 && h("span", { class: "n" }, h("i", { class: "dot" }), n))
  }
  const of = p => state.agents.filter(a => a.project === p.key)
  const [busy, quiet] = [true, false].map(b => state.projects.filter(p => of(p).some(awake) === b))
  const list = ps => ps.map(p => row(p.key, p.name, tile(p), of(p)))
  put($("projects"), row("", "All projects", h("span", { class: "tile all" }, icon("all")), state.agents),
    busy.length > 0 && h("h2", null, "Active"), list(busy), quiet.length > 0 && h("h2", null, "Quiet"), list(quiet))
  put($("name"), pick ? project(pick).name : "All projects")
  document.title = `${pick ? project(pick).name : "All projects"} · Coordination`
}

// ---- agents

let byId, kids
const gone = m => m?.seen && now() - m.seen > LOST
// Who waits for whom. Asks nothing of look(), because two may wait for each other.
const waits = a => a.waits != null && a.flag !== "done" && !a.closed && now() - a.said < 86400 && state.agents.find(b => b.n === a.waits)
const through = b => b.state !== "working" && b.flag !== "blocked" && !waits(b)     // nobody has to wait for them any more
const waiting = a => through(waits(a)) ? `A${a.waits} has finished` : `Waits for A${a.waits}`
function circle(a) {
  const all = [a]
  for (let b = waits(a); b; b = waits(b)) { if (b === a) return all; if (all.includes(b)) return null; all.push(b) }
}
// Who changes the same files as this one.
const clashes = a => state.machines.flatMap(m => m.clashes || []).filter(c => c.who.includes(a.id)).map(c => ({ ...c, with: byId.get(c.who.find(id => id !== a.id)) })).filter(c => c.with)
// They hear of it in the answer to whatever they say next, and so does whoever puts their work together. As soon as both know, or
// that one does, there is nothing left to do for the reader, and only the signs on the cards stay.
const third = (c, a, b) => c.told?.find(n => n !== a.n && n !== b.n)
const known = (c, a, b) => third(c, a, b) != null || [a, b].every(x => c.told?.includes(x.n))
function hears(c, a, b) {
  if (known(c, a, b)) return third(c, a, b) != null ? `A${third(c, a, b)}, who puts their work together, knows.` : "Both know."
  const deaf = [a, b].filter(x => !c.told?.includes(x.n)), last = deaf.map(x => x.said ? `${span(now() - x.said)} ago` : "never")
  return deaf.length === 1 ? `A${deaf[0] === a ? b.n : a.n} knows. A${deaf[0].n} hears it with its next report, the last was ${last[0]}.` : `Both hear it with their next report, the last were ${last.join(" and ")}.`
}
const files = (list, most = 3) => list.slice(0, most).map(f => f.split("/").slice(-2).join("/")).join(", ") + (list.length > most ? ` and ${list.length - most} more` : "")

const look = a => a.flag === "blocked" ? "blocked" : a.state === "working" && gone(machine(a.machine)) ? a.flag === "done" ? "done" : "lost"
  : waits(a) && (a.state !== "working" || !through(waits(a))) ? "waits" : a.state !== "idle" ? a.state
  : (kids.get(a.id) || []).some(awake) ? "waiting" : a.flag === "done" ? "done" : "idle"
// Whoever is not awake has finished. The reader decides how far back to see it.
const awake = a => a.flag === "blocked" || waits(a) || a.state === "working" && look(a) !== "done" && !(look(a) === "lost" && now() - a.changed > 3600)
  || a.leads && now() - a.changed < 86400 || (kids.get(a.id) || []).some(awake)
const ended = a => a.closed || a.changed
const seen = a => awake(a) || now() - ended(a) < show.finished * 3600 || opened.has(`A${a.n}`) || (kids.get(a.id) || []).some(seen)
const place = id => machine(id)?.name || id
const calm = () => matchMedia("(prefers-reduced-motion: reduce)").matches ? "auto" : "smooth"

function jump(n) {
  const a = state.agents.find(a => a.n === n)
  if (!a) return say(`A${n} is no longer on the board`)
  half = "agents"
  if (!inside(a)) pick = a.project || ""
  if (byId.has(a.parent)) show.subagents = true
  opened.add(`A${n}`)
  settle()
  const card = $(`A${n}`)
  for (const open of document.querySelectorAll(":popover-open")) open.hidePopover()
  if (card && across()) centre(card.firstElementChild)
  else card?.scrollIntoView({ block: "center", behavior: calm() })
  card?.firstChild.classList.add("found")
}
const who = n => h("button", { class: "who", "data-key": `who ${n}`, title: state.agents.find(a => a.n === n)?.title, onclick: () => jump(n) }, `A${n}`)

function issues(a, most = 99) {
  const repo = project(a.project).repo
  return a.issues.slice(0, most).map((n, i) => [i ? " " : "", repo ? h("a", { href: `https://github.com/${repo}/issues/${n}`, target: "_blank", rel: "noopener" }, `#${n}`) : `#${n}`])
}

// What kind of agent it is for now: an icon in the colour of its family. The server finds it (kinds.rs), and has the pictures.
const pictures = new Map()
function picture(name) {
  if (!pictures.has(name)) {
    pictures.set(name, "")
    fetch(`/i/${name}`).then(r => r.ok ? r.text() : "").then(t => {
      pictures.set(name, [...new DOMParser().parseFromString(t, "image/svg+xml").querySelectorAll("path")].map(p => [p.getAttribute("d"), p.getAttribute("opacity")]))
      clearTimeout(picture.next)
      picture.next = setTimeout(draw, 30)
    }).catch(() => pictures.delete(name))
  }
  return svg("svg", { viewBox: "0 0 256 256", "aria-hidden": "true", class: "pic" }, ...(pictures.get(name) || []).map(([d, opacity]) => svg("path", opacity ? { d, opacity } : { d })))
}
const says = a => [a.kind.name, a.kind.does && `lately ${a.kind.does}`].filter(Boolean).join(", ")
// Its picture with the dot on the corner. Whoever has finished has the picture alone.
const face = (a, s, silent) => h("span", { class: "face", "data-tone": a.kind?.tone, title: a.kind && says(a) }, a.kind && picture(a.kind.icon), ring(a), dot(a, s, silent))
const sort = a => a.kind && h("span", { class: "sort", "data-tone": a.kind.tone, title: says(a) }, picture(a.kind.icon))

// The frame around the picture: how full its memory is. When it is full the agent sums it up and goes on with the summary.
const NEARLY = .85
const memory = a => a.memory != null && `memory ${Math.round(a.memory * 100)}% full`
const ring = a => a.memory != null && awake(a) && svg("svg", { viewBox: "0 0 34 34", "aria-hidden": "true", class: a.memory >= NEARLY ? "ring near" : "ring" },
  svg("rect", { x: 1, y: 1, width: 32, height: 32, rx: 9, pathLength: 100, "stroke-dasharray": `${Math.max(2, Math.round(a.memory * 100))} 200` }))
const dot = (a, s, silent) => h("i", { class: "dot", ...(silent ? { "aria-hidden": "true" } : { role: "img", "aria-label": [STATE[s], memory(a)].filter(Boolean).join(", ") }) })

// How busy it was in the last three hours: a bar for every ten minutes, as high as the steps it took in them. While somebody at
// work takes no steps, the ground under the bars turns orange.
const SLOTS = 18
function steps(a) {
  const now10 = Math.floor(now() / 600), { to = 0, of = [] } = a.steps || {}
  return Array.from({ length: SLOTS }, (_, i) => of[of.length - 1 - (to - (now10 - SLOTS + 1 + i))] || 0)
}
function strip(a, big) {
  const all = steps(a), sum = all.reduce((x, y) => x + y, 0), top = Math.max(40, ...all), last = all.findLastIndex(n => n > 0)
  const quiet = look(a) === "working" ? Math.min(SLOTS - 1 - last, Math.ceil((now() - (a.began || 0)) / 600)) : 0
  const s = svg("svg", { class: "strip", viewBox: `0 0 ${SLOTS * 5 - 2} 16`, preserveAspectRatio: big ? "none" : "xMinYMax meet", role: "img",
    "aria-label": `${count(sum, "action")} in the last three hours` },
    svg("path", { class: "ground", d: `M0 15.500H${SLOTS * 5 - 2}` }),
    svg("path", { class: "bars", d: all.map((n, i) => n ? `M${i * 5 + 1.5} 15V${(15 - Math.max(1.5, n / top * 15)).toFixed(1)}` : "").join("") }))
  if (quiet > 1) s.append(svg("path", { class: "quiet", d: `M${(SLOTS - quiet) * 5} 15.500H${SLOTS * 5 - 2}` }))
  return big ? h("div", { class: "busy" }, h("p", null, h("b", null, "How busy it was"), h("span", null, `${count(sum, "action")} in 3 hours`)), s,
    h("p", null, h("span", null, "3 hours ago"), h("span", null, "a bar is 10 minutes"), h("span", null, "now"))) : s
}

function more(a) {
  const parent = byId.get(a.parent)
  return h("div", { class: "more" },
    a.detail && h("p", { class: "detail" }, a.detail),
    a.flag === "blocked" && [freed(a) && h("p", { class: "facts" }, h("b", null, `${freed(a)}. `), "It may not know that."), stillStuck(a)],
    a.kind?.name && h("p", { class: "facts" }, h("b", { "data-tone": a.kind.tone }, a.kind.name), `${a.kind.does ? `, lately ${a.kind.does}` : ""}. ${a.kind.own ? "It picked this icon itself." : "The icon is a guess until it picks one."}`),
    a.steps && strip(a, true),
    a.memory >= NEARLY && h("p", { class: "facts" }, `Its memory is ${Math.round(a.memory * 100)}% full. When it is full, it goes on with a summary.`),   // before that the ring says it
    timeline(a.project || "", `A${a.n}`, false, a.now),
    h("p", { class: "facts" },
      parent ? ["Sent by ", who(parent.n), " ", parent.title] : a.opener ? [guest ? "Opened by " : "Opened for you by ", byId.has(a.opener) ? who(byId.get(a.opener).n) : "another chat"] : guest ? "Started by the owner" : "Started by you", `, ${day(a.started).toLowerCase()} at ${clock(a.started)}`,
      a.said ? [". Last word ", since(a.said, "", " ago")] : "", "."),
    waits(a) && h("p", { class: "facts" }, through(waits(a)) ? "Waited for " : "Waits for ", who(a.waits), ` ${waits(a).title}`, through(waits(a)) && ", which has finished", "."),
    clashes(a).map(c => h("p", { class: "facts" }, who(c.with.n), c.sure.length ? [" changes the same, and git cannot combine it: ", h("b", null, files(c.sure, 9)), `. ${hears(c, a, c.with)}${known(c, a, c.with) ? " The sign stays until one of them is merged and the other has taken that over." : ""} `] : " ",
      ...(rest => rest.length ? [`${c.sure.length ? "Both also change" : "also changes"} ${files(rest, 9)}, which git can combine.`] : [])(c.files.filter(f => !c.sure.includes(f))))),
    a.issues.length > 0 && h("p", { class: "facts" }, "Issues ", issues(a)),
    (state.branches || []).filter(b => b.agent === a.n && b.ahead).map(b => h("p", { class: "facts" }, h("b", null, count(b.ahead, "commit")), ` in no release yet: ${b.title || plainly(b)}.`)),
    !guest && h("div", { class: "ids" },
      h("button", { "data-key": `link ${a.n}`, onclick: () => copy(link(a), `A${a.n} with its link`) }, icon("copy"), "Link for a chat"),
      h("button", { "data-key": `id ${a.n}`, onclick: () => copy(a.id, "the thread ID") }, icon("copy"), "Thread ID")))
}

const at = id => h("span", { class: "at", title: place(id) }, icon(machine(id)?.kind), place(id))
// In the tree from left to right every agent shows its computer, there without the name.
const spot = (id, state) => h("span", { class: "spot", role: "img", "aria-label": `${state ? state + " " : ""}on ${place(id)}`, title: place(id) }, icon(machine(id)?.kind))

// Whoever has finished is one line, with a second one for what came of it.
const how = a => a.how ? { deleted: "Deleted", archived: "Archived" }[a.how] : { failed: "Failed", stopped: "Stopped", lost: "Not heard from" }[look(a)]
const result = a => a.flag === "done" && a.now && a.now.replace(/^(all )?(done|finished)\s*[:.,;–-]+\s*(\S)/i, (all, x, y, first) => first.toUpperCase())
const slim = (a, key) => h("div", { class: "card slim", "data-look": look(a) },
  h("button", { class: "head", "aria-expanded": "false", "data-key": key, title: a.title, onclick: () => fold(key, drawAgents) },
    across() ? [sort(a), h("span", { class: "on" }, spot(a.machine, STATE[look(a)]), maker(a.model))] : [dot(a, look(a)), sort(a)], h("span", { class: "title" }, !show.details && show.doing && result(a) && (a.short || result(a)) || a.title || "New thread"),
    how(a) && h("b", null, how(a)), since(ended(a), "", " ago"), result(a) && show.details && h("span", { class: "result" }, result(a))),
  pill(key, () => link(a)))

// Two change the same files and git cannot combine them: a sign on the corner of both cards.
const sign = a => (c => c && h("span", { class: "clash", role: "img", "aria-label": `Changes the same as A${c.with.n}`, title: `A${c.with.n} changes the same: ${files(c.sure)}` }, icon("warn")))(clashes(a).find(c => c.sure.length))
// Only what it is about, or what it is doing, and how it stands, for the cards without details. Whoever has not said what it is
// doing keeps its title, in grey. That it works is said by the green dot alone: the room is for the computers and the model.
const small = (a, key, s, doing = show.doing && (a.short || a.now)) => h("div", { class: "card", "data-look": s, "data-leads": Boolean(a.leads) && "" },
  h("button", { class: "head", "aria-expanded": "false", "data-key": key, title: doing ? a.title : a.now || a.title, onclick: () => fold(key, drawAgents) },
    face(a, s, true),
    a.leads && h("span", { class: "role" }, icon("pick"), h("span", null, a.leads)),
    h("span", { class: show.doing && !doing ? "title none" : "title" }, h("span", null, doing || a.title || "New thread")),
    h("span", { class: "meta" }, h("b", { class: s === "working" && "unseen" }, s === "lost" ? "Lost" : s === "waits" && through(waits(a)) ? `A${a.waits} done` : how(a) || STATE[s].split(" for ")[0]), spot(a.machine), a.uses && a.uses !== a.machine && h("span", { class: "uses" }, spot(a.uses)), maker(a.model))),
  pill(key, () => link(a)), sign(a))

function card(a, root) {
  const key = `A${a.n}`, open = opened.has(key), s = look(a), busy = a.state === "working"
  if (!open && !awake(a)) return slim(a, key)
  if (!open && !show.details) return small(a, key, s)
  const team = kids.get(a.id) || [], up = team.filter(k => look(k) === "working").length
  const flat = across() && !open   // there only what fits on one line
  const meta = [
    (root || across()) && at(a.machine),
    flat && maker(a.model),
    s !== "working" && h("b", null, s === "waits" ? waiting(a) : flat && s === "lost" ? "Lost" : how(a) || (flat && s === "waiting" ? "Waiting" : STATE[s])),
    busy ? since(a.began || a.changed) : !(flat && s === "waiting") && since(ended(a), "", " ago"),
    !flat && a.model && [maker(a.model), model(a.model)],
    a.uses && a.uses !== a.machine && h("span", { class: "uses" }, !flat && "runs on ", at(a.uses)),
    !flat && a.issues.length > 0 && a.issues.slice(0, 3).map(n => `#${n}`).join(" ") + (a.issues.length > 3 ? " …" : ""),
    !flat && busy && a.now && a.said && now() - a.said > 1500 && since(a.said, "said ", " ago"),
  ].filter(Boolean)
  const over = !team.some(awake)
  const size = team.length > 0 && count(team.length, "agent") + (over ? team.length > 1 ? ", all finished" : ", finished" : !up || flat ? "" : up === team.length ? " working" : `, ${up} working`)
  const role = a.leads ? [icon("pick"), h("span", null, `In charge of ${a.leads}`, size && h("small", null, ` · ${up && up < team.length ? flat ? `${up}/${team.length}` : `${up} of ${team.length} working` : size}`))] : size && [icon("pick"), h("span", null, `${over ? "Sent" : "Coordinates"} ${size}`)]
  return h("div", { class: "card", "data-look": s, "data-leads": Boolean(a.leads && awake(a)) && "" },
    h("button", { class: "head", "aria-expanded": String(open), "data-key": key, onclick: () => fold(key, drawAgents) },
      role && h("span", { class: "role" }, role),
      face(a, s),
      h("span", { class: "title" }, h("span", null, a.title || "New thread")),
      a.now ? h("span", { class: "now" }, a.now) : busy && !a.native && h("span", { class: "now none" }, "Has not said what it is doing"),
      h("span", { class: "meta" }, meta.map(m => h("span", null, m))),
      !open && a.steps && strip(a)),
    pill(key, () => link(a)), sign(a),
    open && more(a))
}

const order = list => [...list].sort((a, b) => awake(b) - awake(a) || (awake(a) ? a.n - b.n : ended(b) - ended(a)))

// The latest three that have finished stand there, the others behind a button.
function short(key, list) {
  const old = list.filter(a => !awake(a) && !opened.has(`A${a.n}`)), rest = old.length > 4 && !opened.has(key) ? old.slice(3) : []
  return [list.filter(a => !rest.includes(a)), old.length > 4 && h("li", { class: "rest" },
    h("button", { class: "unfold", "aria-expanded": String(!rest.length), "data-key": key, onclick: () => fold(key, drawAgents) }, icon("more"), rest.length ? `${rest.length} more finished` : "Show fewer"))]
}

// Everybody stands under whoever sent it. Those on another computer hang on that computer.
function branch(a, root) {
  const [under, rest] = show.subagents ? short(`rest A${a.n}`, order((kids.get(a.id) || []).filter(seen))) : [[]]
  const [near, far] = [under.filter(k => k.machine === a.machine), Map.groupBy(under.filter(k => k.machine !== a.machine), k => k.machine)]
  return h("li", { id: `A${a.n}` }, card(a, root),
    under.length > 0 && h("ul", { class: "team" }, near.map(k => branch(k)),
      [...far].map(([id, list]) => h("li", { class: "on" }, h("p", null, at(id)), h("ul", { class: "team" }, list.map(k => branch(k))))), rest))
}
const size = a => (awake(a) ? 1 : .4) + (show.subagents ? (kids.get(a.id) || []).filter(seen).slice(0, 12).reduce((n, k) => n + size(k), 0) : 0)

// First who is in charge of something, then who has sent others, then the rest.
const rank = a => a.leads ? 0 : (kids.get(a.id) || []).some(awake) ? 1 : awake(a) ? 2 : 3
const roots = list => list.filter(a => !byId.has(a.parent) && seen(a)).sort((a, b) => rank(a) - rank(b) || (rank(a) < 3 ? a.n - b.n : ended(b) - ended(a)))

// The same tree from left to right, over the whole page: whoever sent somebody stands to the left of them. A badge
// on the line says that somebody works on another computer than who sent them.
const across = () => show.across && half === "agents"
const tight = () => document.body.toggleAttribute("data-tight", !show.details && !across())   // the small cards in the list, a row each
function twig(a, from) {
  const [under, rest] = show.subagents ? short(`rest A${a.n}`, order((kids.get(a.id) || []).filter(seen))) : [[]]
  const hop = from && from.machine !== a.machine
  return h("li", { id: `A${a.n}` }, card(a, !from || hop), hop && h("span", { class: "hop", title: place(a.machine) }, icon(machine(a.machine)?.kind)),
    under.length > 0 && h("ul", { class: "next" }, [...Map.groupBy(under, k => k.machine === a.machine ? "" : k.machine)].sort(([m], [n]) => m < n ? -1 : 1).map(([, list]) => list.map(k => twig(k, a))), rest))
}
// The cards are as wide as the number of them beside each other allows.
function wood(kids) {
  const tree = h("ul", { class: "across", "data-small": !show.details }, kids)
  let deep = tree.querySelector(":scope > :is(.me, .group)") ? 0 : 1     // those stand before the cards, in a place of their own
  for (let at = ":scope > li"; tree.querySelector(at += " > .next > li");) deep++
  tree.style.setProperty("--deep", deep || 1)
  return tree
}
function stem(p, list) {
  const [some, rest] = short(`rest ${p.key}`, list)
  return [some.map(a => twig(a)), rest]
}
// Whoever was sent by nobody was started by the reader. So the tree of one project begins with them.
const you = kids => h("li", { class: "me" }, h("div", { class: "you" }, guest ? "Owner" : "You"), h("ul", { class: "next" }, kids))

// The lines from whoever sent somebody to whom they sent, in one picture under the cards. Green towards those at work, with
// something moving along it, red towards somebody who is stuck, orange towards somebody nobody hears from.
// A dashed line with a point at its end from whoever waits to whom they wait for, beside the others.
let gap = 0   // between one card and the next beside it
function dashed(a, box) {
  const [one, two] = [a.n, a.waits].map(n => $(`A${n}`)?.firstElementChild).map(c => c && rect(c))
  if (!one || !two) return []
  const right = one.right <= two.left, left = two.right <= one.left, n = v => v.toFixed(1)
  const x0 = (left ? one.left : one.right) - box.left, x1 = (right ? two.left : two.right) - box.left, way = right ? 1 : -1, bend = right || left ? Math.max(24, Math.abs(x1 - x0) / 2) : Math.max(30, gap * .58)
  const y0 = one.top + one.height * (right || left ? .82 : .3) - box.top, y1 = two.top + two.height * (right || left ? .82 : two.top > one.top ? .3 : .7) - box.top, tip = x1 - way * 6
  return [[`waits ${a.n}`, `M${n(x0)} ${n(y0)}C${n(x0 + (left ? -bend : bend))} ${n(y0)} ${n(tip - way * bend)} ${n(y1)} ${n(tip)} ${n(y1)}`],
    [`tip ${a.n}`, `M${n(x1)} ${n(y1)}l${-way * 7}-4v8z`]]
}
// A tree that is lower than the page spreads out down to its end.
function airy() {
  const tree = $("wood").querySelector(".across"), ends = tree?.querySelectorAll(".next > li:not(:has(> .slim, > .next))").length
  if (!ends || !tree.offsetParent) return
  tree.style.setProperty("--air", "0px")
  const r = tree.getBoundingClientRect(), free = innerHeight - 40 - r.top - r.height / scale() - scrollY
  tree.style.setProperty("--air", `${Math.max(0, Math.min(18, free / ends / 2)).toFixed(1)}px`)
}
// In that tree the whole page moves, in both directions. A card is brought into the middle of what is seen of it, also the last one
// on the right, where the page then goes on for a while (--beyond). One that is too big begins at the edge.
function centre(card) {
  halt()
  const root = document.documentElement, tree = $("tree"), seen = card.getBoundingClientRect()
  tree.style.setProperty("--beyond", "0px")
  if (zoom < 1) enlarge(1, seen.left + seen.width / 2, seen.top + Math.min(seen.height / 2, 40))   // it is there to be read
  fit()
  const c = card.getBoundingClientRect(), left = tree.getBoundingClientRect().left + scrollX - 8, above = wide.matches ? 8 : $("bar").offsetHeight + 8
  const go = (at, size, from, all) => at - from - Math.max(0, (all - from - size) / 2)
  const x = Math.max(0, scrollX + go(c.left, c.width, left, root.clientWidth)), y = scrollY + go(c.top, c.height, above, innerHeight)
  tree.style.setProperty("--beyond", `${Math.max(0, Math.ceil((x + root.clientWidth - root.scrollWidth) / zoom))}px`)
  fit()
  scrollTo({ left: x, top: y, behavior: calm() })
}
// The tree is a map: a finger drags it from anywhere, in every direction whichever it began with, and it glides on when it is let
// go, as fast and as long as an iPhone does it. Two fingers make it larger or smaller, and nothing else on the page. A mouse drags
// it where no card is.
let zoom = 1
const scale = () => across() ? zoom : 1
const rect = e => {   // as if nothing were zoomed
  const r = e.getBoundingClientRect(), z = scale()
  return { left: r.left / z, right: r.right / z, top: r.top / z, bottom: r.bottom / z, width: r.width / z, height: r.height / z }
}
// It is only drawn larger or smaller. The page has to have room for what is seen of it.
function fit() {
  const tree = $("tree"), z = scale()
  tree.style.transform = z === 1 ? "" : `scale(${z})`
  tree.style.marginRight = z === 1 ? "" : `${tree.offsetWidth * (z - 1)}px`
  tree.style.marginBottom = z === 1 ? "" : `${tree.offsetHeight * (z - 1)}px`
}
const outer = e => e.target.closest?.("#side, #veil, [popover], #page > header, #needs, #bar, #filters, #everything")     // what is not the tree or the free space around it
const pan = { id: null, glide: 0, still: true }, fingers = new Map()
let pinch
function pull(x, y) {
  const root = document.documentElement
  pan.x = Math.max(0, Math.min(root.scrollWidth - root.clientWidth, x)); pan.y = Math.max(0, Math.min(root.scrollHeight - innerHeight, y))
  scrollTo({ left: pan.x, top: pan.y, behavior: "instant" })
}
const under = (x, y) => (r => [(x - r.left) / zoom, (y - r.top) / zoom])($("tree").getBoundingClientRect())
function enlarge(to, x, y, [px, py] = under(x, y)) {   // what was under the fingers stays there
  const tree = $("tree"), was = tree.getBoundingClientRect(), root = document.documentElement
  const all = Math.min(1, root.clientWidth / (was.left + scrollX + tree.offsetWidth), (innerHeight - was.top - scrollY) / tree.offsetHeight)   // no smaller than it takes to see everything
  zoom = Math.max(.25, all, Math.min(2, to))
  if (Math.abs(zoom - 1) < .04) zoom = 1
  fit()
  const r = tree.getBoundingClientRect()
  pull(r.left + scrollX + px * zoom - x, r.top + scrollY + py * zoom - y)
}
function halt() {
  const was = pan.glide
  cancelAnimationFrame(pan.glide); pan.glide = 0
  return was
}
function glide(vx, vy) {   // in points a millisecond
  let last = performance.now()
  const step = now => {
    const t = Math.min(50, Math.max(0, now - last)), x = pan.x + vx * t, y = pan.y + vy * t
    last = now; pull(x, y)
    if (pan.x !== x) vx = 0
    if (pan.y !== y) vy = 0
    vx *= .998 ** t; vy *= .998 ** t
    pan.glide = Math.hypot(vx, vy) > .02 && across() ? requestAnimationFrame(step) : 0
  }
  pan.glide = requestAnimationFrame(step)
}
const grab = (id, t, x, y, on) => Object.assign(pan, { id, on, x: scrollX, y: scrollY, at: [[t, x, y]] })
const both = () => (([a, b]) => [Math.hypot(a[0] - b[0], a[1] - b[1]) || 1, (a[0] + b[0]) / 2, (a[1] + b[1]) / 2])([...fingers.values()])
addEventListener("pointerdown", e => {
  if (e.isPrimary) { pan.still = !halt(); fingers.clear() }   // whoever stops it with a tap means no card
  const mouse = e.pointerType === "mouse"
  if (!across() || outer(e) || mouse && (e.button || e.target.closest?.(".card, button, a"))) return
  if (!mouse) fingers.set(e.pointerId, [e.clientX, e.clientY])
  if (fingers.size < 2) return grab(e.pointerId, e.timeStamp, e.clientX, e.clientY, false)
  pan.id = null; pan.still = false
  const [far, x, y] = both()
  if (fingers.size === 2) pinch = { far, zoom, spot: under(x, y) }
})
addEventListener("pointermove", e => {
  if (fingers.has(e.pointerId)) fingers.set(e.pointerId, [e.clientX, e.clientY])
  if (pinch && fingers.size === 2) {
    const [far, x, y] = both()
    return enlarge(pinch.zoom * far / pinch.far, x, y, pinch.spot)
  }
  if (e.pointerId !== pan.id) return
  const [, x, y] = pan.at.at(-1)
  if (!pan.on) {
    if (Math.hypot(e.clientX - x, e.clientY - y) < 6) return
    grab(pan.id, e.timeStamp, e.clientX, e.clientY, true); pan.still = false
    document.body.toggleAttribute("data-pulled", e.pointerType === "mouse")
    return
  }
  pull(pan.x + x - e.clientX, pan.y + y - e.clientY)
  pan.at.push([e.timeStamp, e.clientX, e.clientY])
  while (pan.at.length > 2 && e.timeStamp - pan.at[0][0] > 90) pan.at.shift()
})
for (const end of ["pointerup", "pointercancel"]) addEventListener(end, e => {
  fingers.delete(e.pointerId)
  if (pinch && fingers.size < 2) {   // the finger that is left goes on dragging
    pinch = null
    for (const [id, [x, y]] of fingers) grab(id, e.timeStamp, x, y, true)
    return
  }
  if (e.pointerId !== pan.id) return
  const [t0, x0, y0] = pan.at[0], [t1, x1, y1] = pan.at.at(-1), t = Math.max(8, t1 - t0)
  if (pan.on && end === "pointerup" && e.timeStamp - t1 < 60 && Math.hypot(x0 - x1, y0 - y1) / t > .1) glide((x0 - x1) / t, (y0 - y1) / t)
  pan.id = null; pan.on = false
  document.body.removeAttribute("data-pulled")
})
addEventListener("click", e => {   // the end of a drag opens nothing
  if (!pan.still && e.detail) { e.preventDefault(); e.stopPropagation() }
  pan.still = true
}, true)
// Safari leaves the page magnified after a phone is folded or opened (382 points of page over 466 of screen), and loading it
// again keeps that. What helps is to say its size anew, and when that does not, an address it has not seen yet. Only then and
// after loading: whoever makes the page larger with two fingers means it.
const large = () => (window.visualViewport?.scale || 1) > 1.02, nap = ms => new Promise(r => setTimeout(r, ms))
const shape = { width: 0, at: 0 }
async function settled() {
  const mine = shape.last = {}, view = document.querySelector("meta[name=viewport]"), size = "width=device-width, initial-scale=1"
  await nap(500)
  if (shape.last !== mine || !large() || fingers.size || !matchMedia("(pointer: coarse)").matches) return
  view.content = `${size}, maximum-scale=1`
  await nap(300)
  view.content = `${size}, minimum-scale=1`
  await nap(300)
  const lately = JSON.parse(sessionStorage.getItem("fresh") || "[]").filter(t => t > Date.now() - 20000)
  if (!large() || fingers.size || lately.length > 2) return     // if it never helped, it would go on for ever
  sessionStorage.setItem("fresh", JSON.stringify([...lately, Date.now()]))
  location.replace(`${location.pathname}?${Date.now().toString(36)}${location.hash}`)
}
function folded() {   // the width of the page is another one. Zooming does not change it
  const width = document.documentElement.clientWidth
  if (width === shape.width) return
  Object.assign(shape, { width, at: Date.now() }); settled()
}
if (location.search) history.replaceState(null, "", location.pathname + location.hash)
addEventListener("resize", folded)
for (const kind of ["load", "pageshow"]) addEventListener(kind, () => { shape.width = 0; folded() })
window.visualViewport?.addEventListener("resize", () => { if (Date.now() - shape.at < 3000) settled() })
// Two fingers on the tree zoom only the tree, also on what is free around it. Everywhere else they zoom the page, as on any other.
// On a Mac they come from the trackpad.
addEventListener("touchmove", e => { if (across() && !outer(e) && e.cancelable) e.preventDefault() }, { passive: false })
for (const kind of ["gesturestart", "gesturechange"]) addEventListener(kind, e => {
  if (!across() || outer(e)) return
  e.preventDefault()
  if (fingers.size) return
  if (kind === "gesturestart") pan.pinch = [zoom, under(e.clientX, e.clientY)]
  else if (pan.pinch) enlarge(pan.pinch[0] * e.scale, e.clientX, e.clientY, pan.pinch[1])
}, { passive: false })
$("tree").addEventListener("wheel", e => {
  if (!e.ctrlKey || !across()) return
  e.preventDefault(); halt(); enlarge(zoom * Math.exp(-e.deltaY / 100), e.clientX, e.clientY)
}, { passive: false })
const LINE = { working: "go", blocked: "stop", lost: "lost" }
function wires() {
  fit()
  const box = rect($("wires")), flat = document.body.hasAttribute("data-across"), lines = { idle: [], lost: [], go: [], stop: [] }
  if (!$("wood").offsetParent) return
  const half = card => roomy.matches ? card.height / 2 : Math.min(card.height / 2, 44)   // on a phone the head of a card that is unfolded
  for (const li of $("wood").querySelectorAll(":is(.next, .team) > li")) {
    const one = li.firstElementChild, from = rect(li.parentElement.parentElement.firstElementChild), to = rect(one)
    const looks = (one.dataset.look ? [one] : [...li.querySelectorAll(":scope > .team > li > .card")]).map(c => LINE[c.dataset.look])
    const kind = ["stop", "go", "lost"].find(k => looks.includes(k)) || "idle"
    const x = to.left - box.left, y = to.top - box.top + (flat ? half(to) : to.height < 52 ? to.height / 2 : 15), n = v => v.toFixed(1)
    const hop = li.querySelector(":scope > .hop")
    if (hop) hop.style.top = `${(to.top + half(to) - rect(li).top).toFixed(1)}px`
    let d
    if (flat) {   // one swing from the middle of the card into the next, and straight where a badge sits on it
      const x0 = from.right - box.left, y0 = from.top + half(from) - box.top, end = x - Math.min(hop ? 36 : 6, (x - x0) * .45), m = (x0 + end) / 2
      gap = x - x0
      d = `M${n(x0)} ${n(y0)}` + (Math.abs(y - y0) < 1 ? `H${n(x)}` : `C${n(m)} ${n(y0)} ${n(m)} ${n(y)} ${n(end)} ${n(y)}H${n(x)}`)
    } else {
      const post = rect(li).left - box.left - 8
      d = `M${n(post)} ${n(from.bottom - box.top)}V${n(y - 8)}Q${n(post)} ${n(y)} ${n(post + 8)} ${n(y)}H${n(x)}`
    }
    lines[kind].push([li.id || `${li.parentElement.parentElement.id} ${li.className}`, d])
  }
  const { idle, lost, go, stop } = lines
  put($("wires"), Object.entries({ idle, lost, go, flow: go, stop, waits: flat && state ? state.agents.filter(waits).flatMap(a => dashed(a, box)) : [] }).map(([kind, list]) =>
    svg("g", { class: kind, "data-key": kind }, ...list.map(([key, d]) => svg("path", { d, "data-key": key })))))
}

// Side by side as far as there is room, each one onto the shortest column.
const room = () => Math.max(1, Math.min(show.details ? 3 : 4, Math.floor(($("tree").clientWidth + 20) / (show.details ? 380 : 330))))
let columns = 1
function spread(list) {
  columns = room()
  const all = Array.from({ length: Math.min(columns, list.length) }, () => ({ high: 0, kids: [] }))
  for (const [weight, el] of list) {
    const c = all.reduce((a, b) => b.high < a.high ? b : a)
    c.high += weight; c.kids.push(el)
  }
  return h("div", { class: "columns" }, all.map(c => h("ul", { class: "roots" }, c.kids)))
}

function group(p, list) {
  const next = state.releases.filter(r => r.project === p.key && r.phase !== "live").at(-1)
  return h("li", { class: "group" },
    h("div", { class: "of" }, h("a", { href: `#${p.key}`, "data-key": `of ${p.key}` }, tile(p), h("h2", null, p.name)),
      next && h("a", { class: "soon", href: `#${p.key}/releases`, "data-key": `soon ${p.key}` }, `v${next.version} ${PHASE[next.phase].toLowerCase()}`)),
    across() ? h("ul", { class: "next" }, stem(p, list)) : h("ul", { class: "roots" }, listing(p, list).map(([, el]) => el)))
}
// The heads of a project with their weights, for the columns.
function listing(p, list) {
  const [some, rest] = short(`rest ${p.key}`, list)
  return [...some.map(a => [size(a), branch(a, true)]), ...(rest ? [[.4, rest]] : [])]
}

// "sleeves for parks" and "cameras for parks" are one line: parks, sleeves, cameras.
const jobs = list => [...Map.groupBy(list, j => j.split(" for ")[1] || "")].map(([who, js]) => h("span", null, who && h("b", null, who, " "), js.map(j => j.split(" for ")[0]).join(", ")))

function computer(m, list, little = wide.matches) {
  const here = list.filter(a => a.machine === m.id && ["working", "lost"].includes(look(a))).length
  const guest = list.find(a => a.uses === m.id && a.machine !== m.id && look(a) === "working")
  const other = state.agents.some(a => a.machine === m.id && a.state === "working")
  const lost = gone(m)
  const does = !m.seen ? "Not connected" : lost ? here ? since(m.seen, "Lost ") : "Quiet" : here ? `${here} working` : guest ? ["Runs for ", who(guest.n)] : other ? "Busy elsewhere" : m.jobs.length ? count(m.jobs.length, "job") : "Quiet"
  const load = !lost && m.load != null && Math.min(100, Math.round(m.load * 100))
  if (little) return h(wide.matches ? "li" : "span", { title: `${m.name}: ${here ? `${here} working` : m.seen ? "quiet" : "not connected"}${load !== false ? `, ${load}% load` : ""}`,
    "data-live": Boolean(!lost && (here || guest || m.jobs.length)) && "", "data-lost": Boolean(lost && here) && "" }, icon(m.kind), h("b", null, m.name), lost && here ? does : here || (guest || m.jobs.length) && !lost ? h("span", { "data-n": Boolean(here) && "" }, here || "busy") : null)
  return h("li", { "data-live": Boolean(!lost && (here || guest || m.jobs.length)) && "", "data-lost": Boolean(lost && here) && "" }, icon(m.kind), h("b", null, m.name), h("span", null, does),
    load !== false && h("progress", { max: 100, value: load, "aria-label": `${load}% load`, title: `${load}% load` }))
}

const choose = (what, value) => {
  show[what] = value; kept.set(what, Number(value))
  // Without details every card is small, also one that was unfolded before. A tap unfolds it again.
  if (!show.details && (what === "across" || what === "details")) for (const key of [...opened]) if (/^A\d+$/.test(key)) opened.delete(key)
  drawAgents()
}
// The three kinds of cards.
const VIEWS = [["Title", false, false], ["Doing", true, false], ["Details", null, true]]
function view(doing, details) {
  if (doing != null) { show.doing = doing; kept.set("doing", Number(doing)) }
  choose("details", details)
}
function turn() {
  const on = !across()
  $("tree").style.setProperty("--beyond", "0px"); zoom = 1
  if (on) half = "agents"
  if (on && !wide.matches && kept.get("details") == null) show.details = false   // more of the tree fits like that
  choose("across", on)
  settle()
}

function drawAgents() {
  const list = state.agents.filter(inside)
  const does = state.machines.filter(m => m.jobs.length && !gone(m)).map(m => [at(m.id), jobs(m.jobs)])
  put($("machines"), state.machines.map(m => computer(m, list)), !wide.matches && does.map(d => h("li", { class: "jobs" }, d)))
  const busy = list.filter(a => look(a) === "working").length, flat = across()
  document.body.toggleAttribute("data-across", flat); tight()
  // On a phone the computers and what the page shows come up from below, so that the agents begin right under the name.
  const turner = h("button", { id: "turn", "aria-pressed": String(flat), "data-key": "across", "aria-label": "Tree from left to right", title: flat ? "Back to the list" : "Tree from left to right", onclick: turn }, icon("across"))
  const says = !state.releases.some(r => r.project === pick) && h("p", null, busy ? `${busy} working` : "Nobody is working")   // else the tab says it
  put($("boxes"), wide.matches ? "" : state.machines.map(m => computer(m, list, true)))
  put($("tools"), !wide.matches && [says, turner, h("button", { id: "look", popovertarget: "filters", "data-key": "look", "aria-label": "What the page shows", title: "What the page shows" }, icon("look"))])
  put($("filters"), wide.matches && (does.length ? h("p", { class: "jobs" }, does) : says || h("p")),
    h("button", { "aria-pressed": String(show.subagents), "data-key": "show subagents", onclick: () => choose("subagents", !show.subagents) }, icon(show.subagents ? "on" : "off"), "Subagents"),
    h("div", { class: "seg", role: "group", "aria-label": "Show finished agents" }, h("span", null, "Finished"),
      HOURS.map(([n, label]) => h("button", { "aria-pressed": String(show.finished === n), "data-key": `finished ${n}`, onclick: () => choose("finished", n) }, label))),
    h("div", { class: "seg", role: "group", "aria-label": "What stands on a card" }, !wide.matches && h("span", null, "Cards"),
      VIEWS.map(([label, doing, details]) => h("button", { "aria-pressed": String(show.details ? details : !details && doing === show.doing), "data-key": `view ${label}`, onclick: () => view(doing, details) }, label))),
    wide.matches && turner)
  const groups = [...state.projects, OTHER].map(p => [p, roots(list.filter(a => (a.project || "") === p.key))]).filter(([, r]) => r.length).sort((a, b) => b[1].some(awake) - a[1].some(awake))
  put($("wood"), !groups.length ? h("p", { class: "empty" }, list.length ? "Everybody has finished." : "Nothing happened here in the last day.")
    : flat ? (columns = room(), wood(pick ? you(stem(...groups[0])) : groups.map(([p, r]) => group(p, r))))
    : spread(pick ? listing(...groups[0]) : groups.map(([p, r]) => [1 + r.reduce((n, a) => n + size(a), 0), group(p, r)])))
  airy(); wires()
  const open = opened.has("everything")
  put($("everything"), h("button", { class: "unfold", "aria-expanded": String(open), "data-key": "everything", onclick: () => fold("everything", drawAgents) }, icon("log"), pick ? "Everything that happened here" : "Everything that happened"),
    open && timeline(pick, "", true))
  $("busy").textContent = !wide.matches ? busy || "" : busy ? `${busy} working` : "quiet"
}

// ---- releases

let list
const usual = () => {   // how long the checks take: the middle of the last nine
  const t = list.map(r => r.checks).filter(Boolean).slice(0, 9).sort((a, b) => a - b)
  return t.length ? t[t.length >> 1] / 1000 : 0
}

const address = i => i.issue && project(pick).repo && `https://github.com/${project(pick).repo}/issues/${i.issue}`

// ---- pieces of work. The same issue is one piece wherever it stands, in a release or on a branch. A tap picks it, to copy what
// is known of it for a chat, or to ask about it.
let pieces = new Map(), of = null, asked = false
const picked = new Set()
const call = i => i.issue ? `#${i.issue}` : i.title
const ready = i => i.state === "ready" || i.state === "merged"
const late = (i, first = "missed") => i.missed?.length > 0 && !ready(i) && (i.missed.length === 1 ? `${first} v${i.missed[0]}` : `${first} ${i.missed.length} releases since v${i.missed[0]}`)
function gather() {
  if (of !== pick) { of = pick; picked.clear(); asked = false }
  pieces = new Map()
  // The first one says how it stands: what is still to come, then what is on a branch, then what is live.
  const add = (key, piece) => pieces.has(key) ? Object.assign(pieces.get(key), { ...piece, ...pieces.get(key) }) : pieces.set(key, piece)
  const next = list.filter(r => r.phase !== "live").reverse(), live = list.filter(r => r.phase === "live")
  for (const r of next) for (const i of r.items) add(call(i), { ...i, release: r.version })
  for (const b of (state.branches || []).filter(b => b.project === pick)) add(b.issues[0] ? `#${b.issues[0]}` : b.name, { issue: b.issues[0], title: b.title || plainly(b), agent: b.agent, branch: b })
  for (const r of live) for (const i of r.items) { const has = pieces.get(call(i)); has ? (has.live ||= r.version) : add(call(i), { ...i, live: r.version }) }
  for (const key of picked) if (!pieces.has(key)) picked.delete(key)
}
// One line for a chat, with everything somebody needs to know what is meant.
function about(p) {
  const a = p.agent && state.agents.find(a => a.n === p.agent), b = p.branch, done = p.release ? ready(p) : !b
  return `- ${p.issue ? `#${p.issue} ` : ""}${p.title}: ` + [
    p.release ? `${ITEM[p.state].toLowerCase()} for v${p.release}` : b ? `in no release, ${count(b.ahead, "commit")} on ${b.name}${b.last ? `, the last ${span(now() - b.last)} ago` : ""}` : `live in v${p.live}`,
    late(p), p.live && !(done && !p.release) && `a part went live with v${p.live}`,
    a ? `${done || awake(a) ? "" : "nobody at work on it, last "}${link(a)}` : !done && "nobody on it"].filter(Boolean).join(", ")
}
function toggle(...keys) {
  const all = keys.every(k => picked.has(k))
  for (const k of keys) all ? picked.delete(k) : picked.add(k)
  asked = false
  kept.set("picks", 1)
  drawReleases()
}
function piece(key, i, line, more = {}) {
  const on = picked.has(key), link = address(i)
  return h("li", { "data-key": `piece ${key}`, "data-state": i.state, "data-picked": on && "", title: more.title, onclick: e => e.target.closest("a, button") || !getSelection().isCollapsed || toggle(key) },
    h("button", { class: "mark", role: "checkbox", "aria-checked": String(on), "aria-label": `Pick ${i.issue ? `#${i.issue}` : i.title}`, "data-key": `pick ${key}`, onclick: () => toggle(key) }, h("i", null, on && icon("check"))),
    h("div", { class: "what" }, h("p", null, i.issue && [link ? h("a", { href: link, target: "_blank", rel: "noopener" }, `#${i.issue}`) : h("b", null, `#${i.issue}`), " "], i.title), line && h("p", { class: "facts" }, line)),
    i.agent && who(i.agent), more.after)
}
// How something stands that is not ready: how many releases left without it, and if anybody is on it.
function standing(i) {
  const a = i.agent && state.agents.find(a => a.n === i.agent), on = a && awake(a), missed = late(i, "Missed")
  const how = on ? i.state === "working" ? "In work" : "Planned" : a ? ["Nobody on it ", since(ended(a), "for ")] : "Nobody on it"
  return [missed && [h("b", { class: "late" }, missed), " · "], how]
}
// Every piece of work stands once. The branches of what a coming release has are a fact of its row there, what else somebody is on
// stands with what is in work. The rest is over from something that is live or closed, or it is forgotten.
let beside = new Map(), busy = [], lost = [], over = []
function sift(next) {
  const planned = new Set(next.flatMap(r => r.items).map(call)), went = new Map()
  for (const r of list) if (r.phase === "live") for (const i of r.items) went.set(i.issue, Math.max(went.get(i.issue) || 0, r.tested || r.live_at || r.since))
  beside = new Map(); busy = []; lost = []; over = []
  const mine = (state.branches || []).filter(b => b.project === pick), at = b => { const a = b.agent && state.agents.find(a => a.n === b.agent); return a && awake(a) }
  for (const [key, of] of Map.groupBy(mine, b => b.issues[0] ? `#${b.issues[0]}` : b.name)) {
    const b = of.find(at) || of[0], sum = what => of.reduce((n, b) => n + (b[what] || 0), 0)
    const g = { key, names: of.map(b => b.name), issue: b.issues[0], title: b.title || plainly(b), agent: b.agent, state: at(b) ? "working" : "planned", ahead: sum("ahead"), loose: sum("loose"), last: Math.max(...of.map(b => b.last || 0)) }
    if (planned.has(key)) beside.set(key, g)
    else (at(b) ? busy : b.closed || g.issue && went.get(g.issue) >= g.last ? over : lost).push(g)
  }
  lost.sort((a, b) => b.last - a.last)
}
const amount = g => g.ahead ? [count(g.ahead, "commit"), g.last < now() - 3600 && [", ", since(g.last, g.ahead > 1 ? "the last " : "", " ago")]] : g.loose > 0 && `${count(g.loose, "file")} changed, no commit yet`
const line = (i, g = beside.get(call(i))) => i.state === "merged" ? g?.ahead > 0 && `${count(g.ahead, "more commit")} not in it yet` : [ready(i) ? "Ready" : standing(i), g && amount(g) && [" · ", amount(g)]]
const rows = (r, items) => items.map(i => piece(call(i), i, r.phase !== "live" && line(i)))
const things = (r, items = r.items) => h("ul", { class: "items" }, rows(r, items))
const apart = (some, line) => some.map(g => piece(g.key, g, line(g), { title: g.names.join(", ") }))
// What keeps missing releases, picked with one tap.
function stalled(next) {
  const keys = next.flatMap(r => r.items).filter(i => !ready(i) && i.missed?.length > 1).map(call), all = keys.every(k => picked.has(k))
  return keys.length > 0 && h("div", { class: "stalled", "data-key": "stalled" }, icon("warn"), h("p", null, `${count(keys.length, "piece keeps", "pieces keep")} missing releases`),
    h("button", { "data-key": "pick stalled", onclick: () => toggle(...keys) }, all ? "Unpick" : keys.length === 1 ? "Pick it" : `Pick all ${keys.length}`))
}
// What can be done with the picked ones. After asking, what became of the question.
function drawPicked() {
  const some = [...picked], n = asked && !some.length && nudges().find(n => !n.general && !n.about[0]?.stuck)
  document.body.toggleAttribute("data-picking", half === "releases" && Boolean(some.length || n))
  const x = close => h("button", { class: "bare", "data-key": "unpick", "aria-label": close, title: close, onclick: () => { picked.clear(); asked = false; drawReleases() } }, icon("x"))
  const [title, text, sign, here = text] = n ? nudged(n) : []
  put($("picked"), n ? [icon(sign), h("p", { role: "status" }, h("b", null, title), h("small", null, here)), !n.heard && act(n, " picked"), x("Close")]
    : some.length && [h("p", null, h("b", null, some.length), " picked"),
      h("button", { "data-key": "copy picked", onclick: () => copy(`${project(pick).name}:\n${some.map(k => about(pieces.get(k))).join("\n")}`, count(some.length, "piece")) }, icon("copy"), "Copy"),
      !guest && chief(pick) && h("button", { class: "ask", "data-key": "ask picked", onclick: () => ask(some) }, icon("bell"), "Ask", h("span", null, " the coordinator")), x("Pick nothing")])
}
async function ask(some) {
  if (nudges().some(n => !n.answer)) return say("The last question has no answer yet")
  const all = some.map(k => pieces.get(k)), was = state.nudges
  state.nudges = [{ id: 0, project: pick, older: 0, made: now(), about: all }]; tapped = performance.now(); picked.clear(); asked = true; draw()
  const body = { project: pick, picked: all.map(p => p.issue ? { issue: p.issue } : p.branch ? { branch: p.branch.name } : { title: p.title }) }
  if (!(await tell("POST", "/api/nudge", body)).ok) { state.nudges = was; asked = false; some.forEach(k => picked.add(k)); draw(); return say("The server did not answer. Nobody has been asked") }
  look_up()
}

// Each release folds to its first line, and stays as the reader left it. Later ones begin folded.
const folds = JSON.parse(kept.get("folds") || "{}")
function release(r, open, inner) {
  const key = `${r.project} v${r.version}`
  open = folds[key] ?? open
  const turn = () => {
    folds[key] = !open
    kept.set("folds", JSON.stringify(Object.fromEntries(Object.entries(folds).slice(-60))))
    drawReleases()
  }
  const log = `what ${key}`, wait = r.phase === "live" ? since(r.live_at || r.since, "for ") : since(r.since, "for ")
  return h("article", { class: "release", "data-phase": r.phase },
    h("div", { class: "top" },
      h("button", { class: "unfold", "aria-expanded": String(open), "data-key": `fold ${key}`, onclick: turn }, icon("more"), h("h2", null, `v${r.version}`), h("span", null, h("b", null, PHASE[r.phase]), " ", open ? wait : `· ${count(r.items.filter(i => !i.found).length, "change")}`)),
      open && h("button", { class: "bare", "aria-expanded": String(opened.has(log)), "aria-label": `What happened to v${r.version}`, title: "What happened", "data-key": log, onclick: () => fold(log, drawReleases) }, icon("log")),
      pill(`v${r.version}`, () => copyRelease(r))),
    open && opened.has(log) && timeline(r.project, `v${r.version}`),
    open && inner())
}

// Where its time went, from the moment the one before was live: until the checks began, until they passed, until it was live.
const PARTS = ["Changes coming in", "Checks", "Going live"]
function spent(r) {
  const before = list.find(o => o.phase === "live" && o.version < r.version)?.live_at, live = r.phase === "live", end = live ? r.live_at : now()
  if (!before || !end || end < before) return
  const passed = live || r.phase === "passed" || r.phase === "deploying" ? r.passed : null
  const tested = r.phase === "planned" || r.phase === "combining" ? null : r.tested || passed && r.checks && passed - r.checks / 1000
  const at = [before, tested || passed || end, passed || end, end]
  return PARTS.map((_, i) => Math.max(0, at[i + 1] - at[i]))
}
function bar(parts, title) {
  const all = parts.reduce((a, b) => a + b, 0) || 1, wide = parts.map(s => s && Math.max(s / all * 100, 1.2)), sum = wide.reduce((a, b) => a + b, 0) || 1
  let x = 0
  return h("div", { class: "spent" }, h("p", null, title),
    svg("svg", { "aria-hidden": "true" }, ...wide.map((w, i) => svg("rect", { class: `p${i}`, x: `${(x += w) && (x - w) / sum * 100}%`, width: `${w / sum * 100}%`, height: "100%" }))),
    h("ul", null, parts.map((s, i) => s >= 1 && h("li", null, h("i", { class: `p${i}` }), PARTS[i], " ", h("b", null, span(s))))))
}
const spentOn = r => {
  const parts = spent(r), before = parts && list.find(o => o.phase === "live" && o.version < r.version)
  if (!parts) return
  const title = `${span(parts.reduce((a, b) => a + b, 0))} ${r.phase === "live" ? "after" : "since"} v${before.version}`
  return parts.filter(s => s >= 1).length > 1 ? bar(parts, title) : h("p", { class: "facts" }, title)
}
const middle = list => list.sort((a, b) => a - b)[list.length >> 1]
function usually(lives) {
  const all = lives.slice(0, 10).map(spent).filter(Boolean)
  return all.length > 2 && bar(PARTS.map((_, i) => middle(all.map(p => p[i]))), `What the last ${all.length} usually took`)
}

// Once its checks have begun a release is final (close() in store.rs), and what else is in work stands in the one after it.
const final = r => r.fixed && ["testing", "passed", "deploying"].includes(r.phase)
function coming(r, i, next) {
  const open = next.find(r => !r.fixed) || next.at(-1), rest = r === open
  const at = r.phase === "failed" ? 2 : r.phase === "deploying" ? 4 : STEPS.findIndex(([p]) => p === r.phase)
  const sure = r.items.filter(i => !i.found), found = r.items.filter(i => i.found), work = found.length + (rest ? busy.length : 0)     // found: nobody promised it for this one
  const most = usual(), done = sure.filter(ready), first = [...sure.filter(i => !ready(i)), ...found].sort((a, b) => !!a.found - !!b.found || (b.missed?.length || 0) - (a.missed?.length || 0))
  const bar = r.phase === "testing" && most > 0 && h("progress", { max: Math.round(most), value: Math.min(Math.round(now() - r.since), Math.round(most)), "data-since": r.since, "aria-label": "Checks" })
  const tally = final(r) ? [h("b", null, "Final"), `: ${count(sure.length, "change")}. Everything else waits for v${open.version}.`] : `${done.length} of ${count(sure.length, "change")} ready`
  return release(r, i === 0 || rest, () => [
    h("ol", { class: "steps" }, STEPS.map(([, label], i) => h("li", { class: i < at ? "past" : i === at ? "here" : null, "aria-current": i === at && "step" }, i === 4 && r.phase === "deploying" ? "Deploying" : label))),
    bar, bar && h("p", { class: "usual" }, `The checks usually take about ${span(Math.round(most / 60) * 60)}.`),
    r.note && h("p", { class: "note" }, r.note),
    sure.length ? [h("p", { class: "tally" }, h("span", null, tally), rest && !kept.get("picks") && h("span", null, "Tap to pick")),
      things(r, [...first.filter(i => !i.found), ...done])] : h("p", { class: "empty" }, final(r) ? `Final. Its commits name no issue. Everything else waits for v${open.version}.` : "Nothing is in it yet."),
    work > 0 && [h("p", { class: "tally" }, `${count(work, "more is", "more are")} in work, for this release or a later one`), h("ul", { class: "items" }, rows(r, first.filter(i => i.found)), rest && atWork())],
    r.phase !== "planned" && spentOn(r)])
}

function past(r) {
  const key = `v${r.version}`, open = opened.has(key)
  return h("li", null,
    h("div", { class: "row" },
      h("button", { class: "unfold", "aria-expanded": String(open), "data-key": key, onclick: () => fold(key, drawReleases) }, icon("more"), h("b", null, `v${r.version}`),
        h("span", null, r.items.length ? r.items.length === 1 ? r.items[0].title : count(r.items.length, "change") : r.note || "No issue named"), h("time", null, clock(r.live_at || r.since))),
      pill(key, () => copyRelease(r))),
    open && h("div", { class: "inside" }, r.note && h("p", { class: "note" }, r.note), things(r), spentOn(r) || r.checks && h("p", { class: "facts" }, `Checks took ${span(r.checks / 1000)}`),
      h("p", { class: "facts" }, r.sha && `commit ${r.sha}`), timeline(r.project, key)))
}

// Work that is on a branch, with commits that neither main nor the next release has.
const plainly = b => {
  if (b.says) return b.says     // what its last commit says
  const name = b.name.split("/").at(-1).replace(/[-_]+\d+$/, "").replace(/[-_]+/g, " ")
  return name[0].toUpperCase() + name.slice(1)
}
// What the owner asks whoever is in charge of the releases: what comes when of all that is not released yet, or only of what is left
// alone, and why it is. One at a time. It goes out with the next answer to that agent, so until then it can be taken back. What comes of it stands
// on top until it is put away.
const chief = key => state.agents.find(a => a.project === key && /release/i.test(a.leads || ""))      // as in nudge.rs
const nudges = () => (state.nudges || []).filter(n => !pick || n.project === pick)
const question = n => n.general ? "What is coming, and when?" : n.about[0]?.stuck ? "Still stuck, or can it go on?" : "How does it stand, will it be done, and when?"
function nudged(n) {
  const a = chief(n.project)
  const all = [...new Set(n.about.map(b => b.stuck ? `A${b.stuck}` : b.issue ? `#${b.issue}` : `“${b.title || plainly(b)}”`))], about = n.general ? "everything not released yet" : all.length > 2 ? `${all.slice(0, 2).join(", ")} and ${all.length - 2} more` : all.join(" and ")
  if (n.answer) return ["The coordinator answers", n.answer, "reply"]
  if (n.heard) return ["The coordinator was nudged", [since(n.heard, "", " ago"), ` about ${about}. No answer yet`], "check", [since(n.heard, "", " ago"), ". No answer yet"]]
  if (!a) return ["Nudge for the coordinator", "Nobody is in charge of the releases. Whoever takes them over hears it", "clock"]
  const hears = `Goes out ${look(a) === "working" ? "with its next report" : "when it is at work again"}`
  return ["Nudge for the coordinator", `About ${about}: ${question(n)} ${hears}`, "clock", hears]
}
const act = (n, where = "") => n.heard ? h("button", { class: "act", "data-key": `away ${n.id}${where}`, "aria-label": "Put away", title: "Put away", onclick: () => away(n) }, icon("x"))
  : h("button", { class: "act", "data-key": `undo ${n.id}${where}`, disabled: !n.id, onclick: () => unnudge(n) }, "Undo")
// The button says what it asks. Once tapped it stays where it is and says what became of it.
function asking() {
  const n = nudges()[0]
  if (guest || !n?.general && !chief(pick)) return
  return n?.general ? became(n, "all") : offer("all", n, question({ general: true }), nudge)
}
const offer = (key, n, ask, onclick) => h("button", { class: "nudge", "data-key": `nudge ${key}`, disabled: n && !n.answer, onclick }, icon("bell"),
  h("span", null, h("b", null, "Ask the coordinator"), h("small", null, n && !n.answer ? "After the other question is answered" : ask)), h("i", { class: "act" }, "Nudge"))
function became(n, key) {
  const [title, text, sign, here = text] = nudged(n)
  return h("div", { class: "nudge", role: "status", "data-key": `asked ${key}`, "data-sign": sign }, icon(sign), h("span", null, h("b", null, title), h("small", null, here)), act(n, key === "all" ? " here" : ` ${key}`))
}
// Somebody who is stuck and sleeps hears nothing by itself, also not that what it waited for has happened. Whoever is in charge can wake it.
// What it works on that went live after its last word, as in nudge.rs:
function freed(a) {
  for (const r of state.releases) if (r.project === a.project && r.live_at > a.said) for (const i of r.items) if (i.issue && a.issues.includes(i.issue)) return `#${i.issue} went live with v${r.version} since`
}
function stillStuck(a) {
  const n = (state.nudges || []).find(n => n.project === a.project), about = [{ stuck: a.n, title: a.title }]
  if (guest || !chief(a.project) || chief(a.project) === a) return
  return n?.about[0]?.stuck === a.n ? became(n, `A${a.n}`) : offer(`A${a.n}`, n, question({ about }), async () => {
    const was = state.nudges
    state.nudges = [{ id: 0, project: a.project, older: 0, made: now(), about }]; tapped = performance.now(); draw()
    if (!(await tell("POST", "/api/nudge", { project: a.project, agent: a.n })).ok) { state.nudges = was; draw(); return say("The server did not answer. Nobody has been nudged") }
    look_up()
  })
}
const tell = (method, path, body) => fetch(path, { method, ...(body && { headers: { "content-type": "application/json" }, body: JSON.stringify(body) }) }).catch(() => ({}))
let tapped = 0
// What is not ready of the coming releases.
const unfinished = () => state.releases.filter(r => r.project === pick && r.phase !== "live").flatMap(r => r.items).filter(i => !ready(i))
async function nudge() {
  // Shown at once. The server's own word replaces it.
  const was = state.nudges, names = some => some.flatMap(g => g.names), items = unfinished()
  state.nudges = [{ id: 0, project: pick, general: true, older: 0, made: now(), about: [...items, ...busy, ...lost] }]; tapped = performance.now(); draw()
  if (!(await tell("POST", "/api/nudge", { project: pick, picked: items.map(i => i.issue ? { issue: i.issue } : { title: i.title }), working: names(busy), branches: names(lost) })).ok) { state.nudges = was; draw(); return say("The server did not answer. Nobody has been nudged") }
  look_up()
}
async function unnudge(n) {
  if (performance.now() - tapped < 600) return     // "Undo" comes up where "Nudge" was, and this is still the same tap
  const r = await tell("DELETE", `/api/nudge?id=${n.id}`)
  say(r.ok ? "Taken back. Nobody has heard it" : r.status === 409 ? "Too late, it has just been heard" : "The server did not answer")
  look_up()
}
async function away(n) {
  if (!(await tell("POST", "/api/nudge", { seen: n.id })).ok) return say("The server did not answer")
  look_up()
}
const atWork = () => apart(busy, g => ["In work", amount(g) && [" · ", amount(g)]])
function forgotten() {
  const open = opened.has("branches"), some = lost.slice(0, 5), rest = lost.slice(5)
  const left = g => [g.ahead ? count(g.ahead, "commit") : `${count(g.loose, "file")} not committed`, g.last > 0 && [", ", since(g.last, "", " ago")]]
  return lost.length + over.length > 0 && h("section", { class: "release apart", "data-key": "apart" },
    lost.length > 0 && [h("h2", null, "Forgotten"), !guest && chief(pick) && h("button", { "data-key": "ask why", onclick: () => ask(lost.map(g => g.key)) }, icon("bell"), "Ask why"),
      h("p", { class: "tally" }, "In no release, and nobody is on it"), h("ul", { class: "items" }, apart(some, left))],
    rest.length + over.length > 0 && h("div", { class: "older" },
      h("button", { class: "unfold", "aria-expanded": String(open), "data-key": "branches", onclick: () => fold("branches", drawReleases) }, icon("more"),
        [rest.length && `${rest.length} more`, over.length && `${over.length} left over from work that is live or closed`].filter(Boolean).join(", ")),
      open && h("ul", { class: "items" }, apart(rest, left), apart(over, left))))
}

function drawReleases() {
  list = state.releases.filter(r => r.project === pick)
  gather()
  const next = list.filter(r => r.phase !== "live").sort((a, b) => a.version - b.version)
  sift(next)
  const [live, ...old] = list.filter(r => r.phase === "live")
  const some = opened.has("history") ? old : old.slice(0, 12)
  put($("releases"),
    h("div", { class: "current" }, stalled(next), next.map(coming),
      !next.length && busy.length > 0 && h("section", { class: "release" }, h("h2", null, "In work"), h("ul", { class: "items" }, atWork())),
      h("div", { "data-key": "question" }, unfinished().length + busy.length + lost.length > 0 && asking()), forgotten(),
      live && release(live, true, () => [live.note && h("p", { class: "note" }, live.note), live.items.length > 0 && things(live), spentOn(live)])),
    old.length > 0 && h("div", { class: "history" }, h("h2", null, "Earlier releases"), usually([live, ...old]),
      [...Map.groupBy(some, r => day(r.live_at || r.since))].map(([name, list]) => [h("h3", null, name), h("ol", null, list.map(past))]),
      some.length < old.length && h("button", { "data-key": "history", onclick: () => fold("history", drawReleases) }, `Show ${old.length - some.length} more`)))
  drawPicked()
  document.body.toggleAttribute("data-releases", list.length > 0)
  kept.set("releases", Number(list.length > 0))
  const first = next[0]
  $("next").textContent = first ? `v${first.version} ${PHASE[first.phase].toLowerCase()}` : ""
}

// ---- links for others

const when = at => new Date(at * 1000).toLocaleString([], { weekday: "short", hour: "numeric", minute: "2-digit" })
const links = new Map()   // the last one made for each project. The server keeps only its hash, so it cannot be shown again
async function share() {
  const key = pick, made = fetch("/api/share", { method: "POST", headers: { "content-type": "application/json" }, body: JSON.stringify({ project: key }) })
    .then(r => r.ok ? r.json() : Promise.reject(r.status)).then(s => location.origin + s.path)
  // Safari lets a page copy only within the tap, so it gets the promise of a text.
  let copied = window.ClipboardItem && navigator.clipboard?.write?.([new ClipboardItem({ "text/plain": made.then(t => new Blob([t], { type: "text/plain" })) })]).then(() => true, () => false)
  try { links.set(key, await made) } catch { return say("There is no link. The server did not answer") }
  copied = await copied || await navigator.clipboard?.writeText(links.get(key)).then(() => true, () => false)
  say(copied ? "Copied the link" : "The browser did not allow copying. Here is the link")
  look_up()
}
async function unshare() {
  const key = pick, r = await fetch(`/api/share?${new URLSearchParams({ project: key })}`, { method: "DELETE" }).catch(() => ({}))
  if (!r.ok) return say("The server did not answer. The links still work")
  links.delete(key)
  say("The links no longer work")
  look_up()
}
function drawSharing() {
  if (guest) return
  const open = (state.shares || []).filter(s => s.project === pick && s.until > now())
  $("share").hidden = !pick
  put($("sharing"), h("b", null, `Share ${project(pick).name}`), h("p", null, "Whoever has the link sees this project for one day. They see no other project and cannot change anything."),
    h("button", { class: "make", "data-key": "share", onclick: share }, icon("copy"), "Copy a link"),
    links.has(pick) && h("input", { readonly: true, "data-key": "link", "aria-label": "The link", value: links.get(pick), onclick: e => e.target.select() }),
    open.length > 0 && h("p", { class: "open" }, h("span", null, `${count(open.length, "link")} open until ${when(open.at(-1).until)}`), h("button", { "data-key": "unshare", onclick: unshare }, open.length > 1 ? "End them" : "End it")))
}

// ---- the page

// Shows new contents by changing only what differs. Swapping everything made Safari jump to the top, because for a moment the
// page was empty, and it took the focus and the finger's hold away.
function put(box, ...kids) {
  const key = box.contains(document.activeElement) && document.activeElement.dataset.key
  match(box, kids.flat(9).filter(Boolean))
  if (key && document.activeElement?.dataset.key !== key) box.querySelector(`[data-key="${CSS.escape(key)}"]`)?.focus({ preventScroll: true })
}
const mark = e => e.id || e.dataset?.key || ""
const alike = (a, b) => a.nodeName === b.nodeName && mark(a) === mark(b)
function match(box, kids) {
  let at = box.firstChild
  for (const kid of kids.map(k => k.nodeType ? k : document.createTextNode(k))) {
    let old = at
    if (old && !alike(old, kid)) {   // one with a name of its own may have moved
      old = null
      if (mark(kid)) for (let e = at.nextSibling; e && !old; e = e.nextSibling) if (alike(e, kid)) old = e
    }
    if (!old) { box.insertBefore(kid, at); continue }
    if (old === at) at = at.nextSibling
    else box.insertBefore(old, at)
    if (old.nodeType !== 1) { if (old.data !== kid.data) old.data = kid.data; continue }
    for (const { name } of [...old.attributes]) if (!kid.hasAttribute(name)) old.removeAttribute(name)
    for (const { name, value } of kid.attributes) if (old.getAttribute(name) !== value) name === "style" ? old.style.cssText = value : old.setAttribute(name, value)
    old.onclick = kid.onclick
    match(old, [...kid.childNodes])
  }
  while (at) { const next = at.nextSibling; at.remove(); at = next }
}

function drawNeeds() {
  const from = p => !pick || p !== pick ? ` · ${project(p).name}` : ""
  const same = state.machines.flatMap(m => m.clashes || []).filter(c => c.sure.length).map(c => [c, ...c.who.map(id => byId.get(id))]).filter(([c, a, b]) => a && b && !known(c, a, b))
  const round = state.agents.map(circle).filter(c => c && c[0].n === Math.min(...c.map(a => a.n)))
  const stuck = state.agents.filter(a => a.flag === "blocked"), bad = state.releases.filter(r => r.phase === "failed")
  // A question about somebody who is stuck takes the place of its line.
  const asked = nudges(), about = a => asked.find(n => n.about[0]?.stuck === a.n)
  const note = n => (([title, text]) => h("div", { class: `ask${opened.has(`nudge ${n.id}`) ? " whole" : ""}`, "data-key": `nudge ${n.id}` },
    h("button", { "data-key": `read ${n.id}`, "aria-expanded": String(opened.has(`nudge ${n.id}`)), onclick: () => fold(`nudge ${n.id}`, drawNeeds) }, h("b", null, title, from(n.project)), h("span", null, text)),
    act(n)))(nudged(n))
  // What comes and goes up here must not move what somebody reads or taps further down. Browsers see to that only now and then.
  const main = document.querySelector("main"), top = main.getBoundingClientRect().top, own = document.documentElement.style
  own.overflowAnchor = "none"
  put($("needs"),
    stuck.map(a => about(a) ? note(about(a)) : h("button", { "data-key": `needs ${a.n}`, class: freed(a) && "warn", onclick: () => jump(a.n) }, h("b", null, freed(a) ? `A${a.n} still stuck?` : `A${a.n} is stuck`, from(a.project)), h("span", null, freed(a) || a.now || a.title))),
    round.map(c => h("button", { "data-key": `round ${c[0].n}`, onclick: () => jump(c[0].n) }, h("b", null, `${c.map(a => `A${a.n}`).join(" and ")} wait for each other`, from(c[0].project)), h("span", null, c.map(a => a.now).filter(Boolean).join(" · ")))),
    same.map(([c, a, b]) => h("button", { class: "warn", "data-key": `same ${a.n} ${b.n}`, onclick: () => jump(a.n) },
      h("b", null, `A${Math.min(a.n, b.n)} and A${Math.max(a.n, b.n)} change ${c.sure.length === 1 ? "the same file" : `the same ${c.sure.length} files`}`, from(a.project)), h("span", null, `Git cannot combine ${files(c.sure)}. ${hears(c, a, b)}`))),
    asked.filter(n => !stuck.some(a => about(a) === n)).map(note),
    bad.map(r => h("a", { href: `#${r.project}/releases` }, h("b", null, `v${r.version} failed its checks`, from(r.project)), h("span", null, r.note || "Open it for what went into it"))))
  const moved = main.getBoundingClientRect().top - top
  if (scrollY > 0 && moved) scrollBy({ top: moved, behavior: "instant" })
  own.overflowAnchor = ""
}

function draw() {
  byId = new Map(state.agents.map(a => [a.id, a]))
  kids = Map.groupBy(state.agents.filter(a => a.parent), a => a.parent)
  if (guest) pick = state.projects[0].key
  if (pick && !state.projects.some(p => p.key === pick)) pick = ""
  drawProjects()
  drawAgents()
  drawReleases()
  drawNeeds()
  drawSharing()
  document.body.dataset.half = half
  for (const a of document.querySelectorAll("[data-half]")) if (a.tagName === "A") {
    a.href = `#${pick || "all"}${a.dataset.half === "releases" ? "/releases" : ""}`
    a.toggleAttribute("aria-current", a.dataset.half === half)
  }
}

function tick() {
  for (const t of document.querySelectorAll("time[data-at]")) t.textContent = t.dataset.before + span(now() - t.dataset.at) + t.dataset.after
  for (const p of document.querySelectorAll("progress[data-since]")) p.value = Math.min(p.max, now() - p.dataset.since)
  const quiet = Date.now() / 1000 - (heard || came)
  $("fresh").textContent = !heard && quiet <= 20 ? "" : quiet > 20 ? `No connection for ${span(quiet)}` : "Live"
  if (guest && quiet <= 20 && state) $("fresh").textContent = `Shared until ${when(state.until)}`
  $("fresh").className = quiet > 20 ? "lost" : "ok"
}

async function look_up() {
  if (!document.hidden) {
    try {
      const r = await fetch(`${api}/api/state`, { headers: etag ? { "if-none-match": etag } : {}, cache: "no-store" })
      if (r.status === 401) return location.reload()
      if (r.ok) {
        etag = r.headers.get("etag") || ""
        state = await r.json()
        skew = state.now - Date.now() / 1000
      }
      if (r.ok || r.status === 304) heard = Date.now() / 1000
      // Somebody marking text is reading it. The next look draws it.
      if (r.ok && getSelection().isCollapsed) draw()
      else if (r.ok) etag = ""
    } catch { /* offline: the header says so */ }
    tick()
  }
  clearTimeout(look_up.next)
  look_up.next = setTimeout(look_up, 5000)
}

// The address says what is looked at: #all, #orchard, #orchard/releases. Without one it is what was looked at last.
function read() {
  const [key, part] = decodeURIComponent(location.hash.slice(1) || kept.get("project") || "all").split("/")
  pick = key === "all" ? "" : key
  half = part === "releases" ? "releases" : "agents"
}
function settle() {   // after pick or half changed
  history.replaceState(null, "", `#${pick || "all"}${half === "releases" ? "/releases" : ""}`)
  kept.set("project", pick || "all")
  if (state) draw()
}

// From here on one row takes the name, the views and the computers, and the panel stands beside the page: as a strip of pictures,
// and with the names from the second width on. Before that it opens over the page.
const wide = matchMedia("(min-width: 41rem)"), roomy = matchMedia("(min-width: 48rem)")
function side(open, chosen) {
  document.body.dataset.side = open ? "open" : "shut"
  $("menu").setAttribute("aria-expanded", String(open))
  if (chosen && roomy.matches) kept.set("side", open ? "open" : "shut")
  if (chosen && open && !roomy.matches) $("projects").querySelector("[aria-current]")?.focus()
}
// Where there is room, the two views and the computers stand in the line with the name.
function arrange() {
  for (const sheet of [$("machines"), $("filters")]) wide.matches ? sheet.removeAttribute("popover") : sheet.setAttribute("popover", "auto")
  if (wide.matches) $("name").after($("halves"), $("machines"))
  else { $("bar").prepend($("halves")); $("agents").prepend($("machines")) }
}
const measure = () => document.body.style.setProperty("--view", `${document.documentElement.clientWidth}px`)
const rest = () => side(roomy.matches && (kept.get("side") ?? (innerWidth < 1200 ? "shut" : "open")) === "open")

$("menu").append(icon("panel"))
$("dots")?.append(icon("dots"))
$("share")?.append(icon("share"))
$("menu").addEventListener("click", () => side(document.body.dataset.side !== "open", true))
$("veil").addEventListener("click", () => side(false))
$("projects").addEventListener("click", e => { if (e.target.closest("a") && !roomy.matches) side(false) })
addEventListener("keydown", e => {
  if (e.key === "Escape" && !roomy.matches && document.body.dataset.side === "open") { side(false); $("menu").focus() }
})
for (const width of [wide, roomy]) width.addEventListener("change", () => { arrange(); rest(); if (state) draw() })
addEventListener("hashchange", () => {
  const before = pick
  read(); settle()
  if (pick !== before) scrollTo(0, 0)
  else if (wide.matches || across()) scrollTo(0, 0)
  else {   // begin the other half at its top, under the tabs
    const top = $("bar").previousElementSibling.getBoundingClientRect().bottom + scrollY
    if (scrollY > top) scrollTo(0, top)
  }
})
document.addEventListener("visibilitychange", () => { if (!document.hidden) look_up() })
new ResizeObserver(() => { if (state && !across() && room() !== columns) drawAgents() }).observe($("tree"))
new ResizeObserver(wires).observe($("wood"))
new ResizeObserver(measure).observe(document.documentElement)
addEventListener("resize", airy)
setInterval(tick, 1000)
measure()
arrange()
rest()
read()
outline()
look_up()
