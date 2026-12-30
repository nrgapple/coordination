// Taps through the page of tests/page.py --taps and leaves what happened as its text.
setTimeout(() => (async () => {
  const q = x => document.querySelector(x), all = x => [...document.querySelectorAll(x)], wait = ms => new Promise(r => setTimeout(r, ms)), out = {}, copied = []
  const go = async x => { q(x).click(); await wait(40) }
  // On top nothing slides under the views
  const room = () => innerWidth < 656 ? "" : Math.round(q("#machines li").getBoundingClientRect().left - q("#halves").getBoundingClientRect().right)
  out.room = [room()]; if (!guest) { q("#menu").click(); await wait(400); out.room.push(room()); q("#menu").click(); await wait(400) }
  // Whoever was given a link: one project, nothing of the owner's, and everything else works.
  if (guest) {
    out.gone = ["#share", "#sharing", "#dots", "#extras", "form"].filter(x => q(x)); out.hidden = ["#side", "#menu"].every(x => q(x).offsetParent === null && getComputedStyle(q(x)).display === "none")
    out.until = q("#fresh").textContent.replace(/\w+ \d+:\d+.*/, "…"); out.name = q("#name").textContent; out.first = [document.body.hasAttribute("data-across"), ...all("#filters [aria-pressed=true]").map(b => b.textContent.trim())].join(" ")
    out.start = q(".you").textContent; q("#turn").click(); await wait(40); view(null, true); await wait(40)
    location.hash = "all"; await wait(40); out.stays = q("#name").textContent + " " + all(".group").length; location.hash = "gazette"; await wait(40); out.stays += " " + q("#name").textContent
    Object.defineProperty(navigator, "clipboard", { value: { writeText: async t => { copied.push(t) } }, configurable: true })
    await go("#A4 > .card > .pill"); await go('[data-key="A5"]'); await wait(50); out.log = all("#A5 .more .log li").length; out.ids = all(".ids").length; out.by = q("#A5 .more .facts:last-of-type").textContent.split(",")[0]
    out.links = all("#page a[href^=http]").length; location.hash = "orchard/releases"; await wait(40); out.releases = !!q("#releases").offsetParent + " " + all(".release").length + " " + !!q('[data-key="nudge all"], [data-key="ask why"]')
    await go('[data-key="pick stalled"]'); await go('[data-key="copy picked"]'); out.picks = [q("#picked").innerText.replace(/\s+/g, " "), !!q('[data-key="ask picked"]'), copied.at(-1)]; await go('[data-key="unpick"]')
    out.sideways = document.documentElement.scrollWidth - innerWidth; out.kept = Object.keys(CHOSEN).every(k => k.startsWith("guest ")); out.words = /Gazette|Recipes/.test(document.body.innerText)
    document.body.textContent = "RESULT " + JSON.stringify(out, null, 1) + JSON.stringify(copied) + " END"
    return
  }
  // Every line ends at the card it leads to, also after something has moved.
  const lines = () => [all("#wires g:not(.flow, .waits) path").length === all("#wood :is(.next, .team) > li").length, all("#wires g:not(.flow, .waits) path").every(p => {
    const end = p.getPointAtLength(p.getTotalLength()), at = q("#wires").getBoundingClientRect(), card = (document.getElementById(p.dataset.key) || {}).firstElementChild?.getBoundingClientRect()
    const z = scale(); return !card || Math.abs(at.left + end.x * z - card.left) < 1.5 && at.top + end.y * z > card.top && at.top + end.y * z < card.bottom
  }), ["go", "flow", "stop", "lost"].map(k => all(`#wires .${k} path`).length)].join(" ")
  out.lines = [lines()]
  // Who waits for whom, what came of the work, and who changes the same files
  out.waits = [q("#A20 .meta b").textContent, q("#A20 > .card").dataset.look, q("#A8 .result").textContent.slice(0, 25), all(".clash").map(c => c.closest("li").id).join()].join(" | ")
  out.warns = all("#needs button").map(b => b.textContent.replace(/\s+/g, " ")).join(" | ")
  const keepWaits = state.agents.map(a => a.waits); state.agents.find(a => a.n === 3).waits = 20; draw(); out.circle = all("#needs b").map(b => b.textContent).filter(t => t.includes("each other")).join() + " " + q("#A3 > .card").dataset.look
  state.agents.forEach((a, i) => { a.waits = keepWaits[i] }); const checks = state.agents.find(a => a.n === 20)
  checks.waits = 13; draw(); out.over = [q("#A20 > .card").dataset.look]; checks.state = "idle"; draw(); out.over.push(q("#A20 .meta b").textContent); checks.state = "working"; checks.waits = 3; draw()
  Object.defineProperty(navigator, "clipboard", { value: { writeText: async t => { copied.push(t) }, write: async ([item]) => { copied.push(await (await item.getType("text/plain")).text()) } }, configurable: true })
  q('[data-key="A3"]').focus(); q('[data-key="A3"]').click()
  out.unfolds = !!q("#A3 .more"); out.focusKept = document.activeElement.dataset.key === "A3"
  await wait(40); out.lines.push(lines()); draw(); out.keptAfterRedraw = !!q("#A3 .more")
  await go('[data-key="A3"]'); out.foldsAgain = !q("#A3 .more")
  await go("#A4 > .card > .pill"); out.toast = q("#toast").textContent
  await go('[data-key="A3"]'); await go('[data-key="id 3"]')
  // The filters
  const off = () => all("#tree .slim").length
  out.finished = [off()]; await go('[data-key="rest A5"]'); out.finished.push(off()); await go('[data-key="rest A5"]')
  await go('[data-key="finished 24"]'); out.finished.push(off(), CHOSEN.finished); await go('[data-key="finished 0"]'); out.finished.push(off(), CHOSEN.finished); await go('[data-key="finished 3"]')
  await go('[data-key="show subagents"]'); out.onlyRoots = !q("#A3") && !!q("#A5"); await go('[data-key="show subagents"]')
  // What happened, for one agent and for all
  await go('[data-key="A5"]'); await wait(50); out.log = all("#A5 .more .log li").length; await go("#A5 .log + .unfold"); out.log += " to " + all("#A5 .more .log li").length; await go('[data-key="A5"]')
  await go('[data-key="everything"]'); await wait(50); out.everything = all("#everything .log li").length; await go('[data-key="everything"]')
  // Who is in charge comes first, each with its own agents
  out.leaders = all(".roots > li > [data-leads]").map(c => c.parentElement.id + " " + c.parentElement.querySelectorAll("li[id]").length)
  if (q("#releases").offsetParent === null) {
    await go('#halves [data-half="releases"]'); out.half = document.body.dataset.half + " " + !!q("#releases").offsetParent + " " + !q("#agents").offsetParent
  }
  await go("#releases .top .pill")
  await go('#releases [data-key="who 4"]'); out.whoJumps = document.body.dataset.half + " " + !!q("#A4 .more")
  await go('[data-key="A4"]'); await go("#needs button"); out.needsJumps = !!q("#A4 .more")
  location.hash = "orchard/releases"; await wait(40); await go('[data-key="v52"]'); await wait(50); out.history = !!q(".inside .log")
  out.spent = all(".spent").map(e => [e.querySelector("p").textContent, [...e.querySelectorAll("li")].map(l => l.textContent).join(", "), Math.round([...e.querySelectorAll("rect")].reduce((n, r) => n + r.getBoundingClientRect().width, 0) - e.querySelector("svg").getBoundingClientRect().width)].join(" | "))
  // Every piece of work once: the branches of what a release has are a fact of its row, what somebody else is on stands with what is in work, and the rest is forgotten.
  const said = x => all(x).map(e => [e.querySelector(".what p").textContent, e.querySelector(".what .facts")?.textContent, e.querySelector(".who")?.textContent].filter(Boolean).join(" | "))
  out.final = said('[data-phase=testing] .items li'); out.work = said('[data-phase=planned] .items li'); out.apart = [...said(".apart > .items > li"), q(".older button").textContent, all(".older li").length]
  const twice = all(".current .items li").map(e => e.dataset.key); out.twice = twice.filter((k, i) => twice.indexOf(k) !== i)
  await go('[data-key="branches"]'); out.older = said(".older li")
  await go('[data-key="branches"]')
  out.found = all(".release .tally").map(e => `${e.textContent}: ${e.nextSibling.children.length}`)
  const parts = () => all(".current > .release").map(r => !!r.querySelector(".items"))
  out.releases = [parts()]; await go('[data-key="fold orchard v55"]'); await go('[data-key="fold orchard v56"]'); await go('[data-key="fold orchard v54"]'); out.releases.push(parts(), CHOSEN.folds)
  const n = all(".history ol > li .row").length; await go('[data-key="history"]'); out.more = n + " to " + all(".history ol > li .row").length
  // Sharing: a link for the project that is looked at, copied at once, and it can be ended
  const offer = () => [q("#share").hidden, q("#sharing b").textContent, q("#sharing .open")?.textContent.replace(/\w+ \d+:\d+ .M/, "…"), q("#sharing input")?.value.slice(-12)].join(" | ")
  out.share = [offer()]; await go("#share"); out.share.push(q("#sharing").matches(":popover-open")); await go('[data-key="share"]'); for (let i = 0; i < 20 && !q("#sharing input"); i++) await wait(50); await wait(60); out.share.push(offer(), copied.at(-1), q("#toast").textContent)
  await go('[data-key="unshare"]'); await wait(60); out.share.push(offer(), q("#toast").textContent, q("#sharing").matches(":popover-open")); q("#sharing").hidePopover()
  // The projects
  const narrow = innerWidth < 768
  await go("#menu"); out.panel = document.body.dataset.side
  if (narrow) { dispatchEvent(new KeyboardEvent("keydown", { key: "Escape" })); out.escape = document.body.dataset.side; await go("#menu") }
  await go('[data-key="project gazette"]'); await wait(200); out.project = [q("#name").textContent, document.body.dataset.side, all(".roots > li").map(l => l.id).join(), document.body.hasAttribute("data-releases"), CHOSEN.project].join(" ")
  await go("#needs button"); out.stuckElsewhere = q("#name").textContent + " " + !!q("#A4 .more")
  await go('[data-key="project "]'); await wait(200); out.groups = all(".group h2").map(h => h.textContent).join()
  await go('[data-key="soon orchard"]'); out.soon = location.hash
  // The small cards in the list: lower, with everything in one row, and nothing under the number
  location.hash = "orchard"; await wait(40); const high = q("#A5 > .card").offsetHeight; await go('[data-key="view Doing"]')
  out.tight = [q("#A5 > .card").offsetHeight < high * .6, all("#tree .card:not(.slim) .meta").every(m => m.lastElementChild.getBoundingClientRect().right <= m.closest(".card").querySelector(".pill").getBoundingClientRect().left), Math.min(...all("#tree .card:not(.slim) .title").map(t => t.offsetWidth)), CHOSEN.details].join(" "); out.lines.push(lines())
  await go('[data-key="A3"]'); out.tight += ` ${!!q("#A3 .more")}`; await go('[data-key="view Details"]')
  // The tree from left to right, and back. Only the tree may scroll by itself, and only sideways.
  {
    location.hash = "orchard"; await wait(40)
    const inner = () => all("#page *").filter(e => /auto|scroll/.test(getComputedStyle(e).overflowY) && e.scrollHeight > e.clientHeight + 1).map(e => e.id || e.className)
    out.ownScroll = inner(); await go('[data-key="across"]')
    const box = x => q(x + " > .card").getBoundingClientRect()
    out.across = [document.body.hasAttribute("data-across"), box("#A3").left > box("#A5").right, box("#A12").left > box("#A3").right, !q("#releases").offsetParent, all(".hop").length, CHOSEN.across, inner().length].join(" "); out.lines.push(lines())
    const was = !!q("#A3 .more"); await go('[data-key="A3"]'); if (was) await go('[data-key="A3"]'); await wait(200); const strip = innerWidth < 656 ? 0 : q("#side").offsetWidth, off = b => Math.round((b.left + b.right - strip - innerWidth) / 2)
    out.acrossUnfolds = [!!q("#A3 .more"), scrollX === 0 || Math.abs(off(box("#A3"))) < 20, box("#A3").top >= 0].join(" ")     // in the middle of what is seen
    // The page moves in both directions, and only the tree goes along sideways
    await go('[data-key="view Details"]'); const at = () => ["header", "#needs", innerWidth < 656 ? "#bar" : "#filters"].map(x => Math.round(q(x).getBoundingClientRect().left)).join(), here = at(), first = box("#A5").left
    scrollTo(0, 0); await wait(60); const from = [at(), box("#A5").left]; scrollTo(90, 160); await wait(60); out.moves = [scrollX, scrollY, at() === from[0] && at() === here, Math.round(from[1] - box("#A5").left), document.documentElement.scrollWidth > innerWidth].join(" "); scrollTo(0, 0)
    // It is a map: a finger that began up and down goes sideways without being lifted, and two make the tree smaller around them
    const touch = (kind, x, y, pointerId = 1) => q("#tree").dispatchEvent(new PointerEvent(`pointer${kind}`, { pointerId, isPrimary: pointerId === 1, pointerType: "touch", clientX: x, clientY: y, bubbles: true, cancelable: true }))
    touch("down", 300, 400); touch("move", 300, 390); for (let i = 1; i <= 6; i++) touch("move", 300, 390 - i * 10); const up = [scrollX, scrollY]; for (let i = 1; i <= 6; i++) touch("move", 300 - i * 10, 330); out.map = [up.join(), [scrollX, scrollY].join()]; await wait(80); touch("up", 240, 330)
    touch("down", 200, 300); touch("down", 300, 400, 2); touch("move", 225, 325); touch("move", 275, 375, 2); out.map.push(zoom, Math.round(q("#A5 > .card").getBoundingClientRect().width / q("#A5 > .card").offsetWidth * 100)); wires(); out.lines.push(lines()); touch("up", 275, 375, 2); touch("up", 225, 325)
    enlarge(1, 0, 0); scrollTo(0, 0); await go('[data-key="A3"]'); await go('[data-key="A3"]')
    const tall = box("#A5").height; if (!q("#A3 .more")) await go('[data-key="A3"]')
    await go('[data-key="view Title"]'); out.allFold = !q("#tree .more"); await go('[data-key="A3"]'); out.oneUnfolds = !!q("#A3 .more"); await go('[data-key="A3"]')
    out.small = [box("#A5").height < tall * .8, !q("#A5 .now"), q("#A5 .meta").textContent, all("#tree .card").every(c => c.querySelector(".spot, .at")), CHOSEN.details].join(" "); out.lines.push(lines()); out.calm = !q("#tree .strip") && !!q("#A5 .ring")
    out.fills = Math.round(100 * Math.max(...all(".across .card").map(c => c.getBoundingClientRect().right)) / q("#tree").getBoundingClientRect().right)     // how much of the width the tree takes
    // The dashed lines go from one card to the other, and nothing on a small card covers its number.
    const ends = () => all("#wires .waits path[data-key^=waits]").every(p => { const [a, b] = [p.dataset.key.slice(6), state.agents.find(a => a.n === +p.dataset.key.slice(6)).waits].map(n => box("#A" + n)), at = q("#wires").getBoundingClientRect(), n = p.getTotalLength(), [s, e] = [p.getPointAtLength(0), p.getPointAtLength(n)]
      return [[s, a], [e, b]].every(([v, r]) => Math.min(Math.abs(at.left + v.x - r.left), Math.abs(at.left + v.x - r.right)) < 8 && at.top + v.y > r.top && at.top + v.y < r.bottom) })
    out.dashed = [all("#wires .waits path").length, ends()].join(" ")
    out.covered = all("#tree .card:not(.slim) .meta").filter(m => m.lastElementChild.getBoundingClientRect().right > m.closest(".card").querySelector(".pill").getBoundingClientRect().left).map(m => m.closest("li").id)
    out.makers = all("#tree .maker").map(m => m.className.slice(6)).reduce((n, k) => ({ ...n, [k]: (n[k] || 0) + 1 }), {})
    const on = x => q(x + " .title").textContent, titles = on("#A5"); await go('[data-key="view Doing"]'); out.doing = [titles, on("#A5"), on("#A21"), on("#A2"), !!q("#A2 .none"), CHOSEN.doing].join(" | "); await go('[data-key="view Details"]')
    location.hash = "all"; await wait(40); out.acrossAll = all(".across > .group").length; out.lines.push(lines())
    location.hash = "orchard"; await wait(40); await go('[data-key="across"]'); out.back = !document.body.hasAttribute("data-across") && !!q("#agents").offsetParent
  }
  // Asking why work is left alone, and how all of it stands: it can be taken back until it is heard, and what comes of it stands on top until it is put away.
  location.hash = "orchard/releases"; await wait(40)
  const banner = () => { const b = q("#needs .ask"), r = b?.getBoundingClientRect(); return b ? `${b.textContent.replace(/\s+/g, " ")} ${r.right <= innerWidth && r.left >= 0 && b.lastElementChild.getBoundingClientRect().right <= r.right}` : "none" }
  out.nudge = [banner()]; const tap = async x => { await go(x); await wait(30); out.nudge.push(banner()) }
  const here = () => all(".nudge").map(b => `${b.tagName === "DIV" ? b.dataset.sign : b.disabled ? "off" : "on"}: ${[...b.querySelectorAll("b, small, .act")].map(e => e.textContent || "×").join(", ")}`)
  out.here = [here()]; await tap('[data-key="nudge all"]'); out.here.push(here()); await go('[data-key="undo 7 here"]'); out.hasty = !q('[data-key="undo 7 here"]')
  await wait(650); await tap('[data-key="undo 7 here"]')
  await tap('[data-key="ask why"]'); out.here.push(q("#picked").innerText.replace(/\s+/g, " ")); await wait(650); await tap('[data-key="undo 7"]'); await tap('[data-key="nudge all"]'); await wait(650)
  Object.assign(FIXTURE.nudges[0], { agent: 5, heard: FIXTURE.now - 60 }); await tap('[data-key="undo 7"]'); out.late = q("#toast").textContent; out.here.push(here())
  FIXTURE.nudges[0].answer = "Both come with the next one. ".repeat(6); await look_up(); out.here.push(here()); const low = q("#needs .ask").offsetHeight; await tap('[data-key="read 7"]'); out.unfolds = q("#needs .ask").offsetHeight > low || innerWidth > 1200
  await tap('[data-key="away 7"]')
  // Asking about somebody who is stuck, from its card: the button turns into what has become of it, also there.
  location.hash = "orchard"; await wait(40); const freed = '[data-key="needs 22"]'; out.stuck = [q(freed).textContent + " " + q(freed).className, all("#needs > *").length]
  const card = () => { const b = q("#A22 .more .nudge"), r = b.getBoundingClientRect(); out.stuck.push(`${b.innerText.replace(/\s+/g, " ")} ${b.disabled ? "off" : ""} ${[...b.querySelectorAll("*")].every(e => e.getBoundingClientRect().right <= r.right + 1) && r.right <= b.closest(".card").getBoundingClientRect().right}`) }
  await go(freed); await wait(200); card(); const top = () => Math.round(q("#A22 .nudge").getBoundingClientRect().top), had = top(); await go('[data-key="nudge A22"]'); await wait(40); card(); out.stuck.push(top() - had, !q(freed), all("#needs > *").length); await wait(650); await go('[data-key="undo 7 A22"]'); await wait(40); card()
  await go('[data-key="nudge A22"]'); await wait(40); Object.assign(FIXTURE.nudges[0], { agent: 5, heard: FIXTURE.now - 60, answer: "It was right. I told it so." }); await look_up(); card(); out.stuck.push(banner(), !!q("#A4 .nudge")); await wait(650); await go('[data-key="away 7"]'); await go('[data-key="A22"]'); location.hash = "orchard/releases"; await wait(40)
  // Picking: a tap anywhere on the row but on its links, the same piece in both lists, what goes into a chat, and the question about it.
  const bar = () => { const b = q("#picked"), r = b.getBoundingClientRect(); return b.offsetParent || r.height ? `${b.innerText.replace(/\s+/g, " ").trim()} ${r.left >= 0 && r.right <= innerWidth && r.bottom <= innerHeight && [...b.children].every(e => e.scrollWidth <= e.clientWidth + 1 && e.getBoundingClientRect().right <= r.right)}` : "none" }
  const marked = () => all("[data-picked]").map(e => e.dataset.key.slice(6)).join()
  for (const v of [56, 55, 54]) if (q(`[data-key="fold orchard v${v}"]`).getAttribute("aria-expanded") === "false") await go(`[data-key="fold orchard v${v}"]`)
  out.picks = [bar()]; const step = async x => { await go(x); out.picks.push(`${marked()} | ${bar()}`) }
  await step('[data-key="pick stalled"]'); await step('[data-key="piece #60"] .what'); await step('.apart [data-key="piece #31"] .mark'); q('[data-key="piece #60"] a').addEventListener("click", e => e.preventDefault()); await step('[data-key="piece #60"] a')
  await go('[data-key="copy picked"]'); out.picks.push(q("#toast").textContent); await step('[data-key="ask picked"]'); await wait(40); out.picks.push(bar(), banner(), here().join(" / "))
  await wait(650); await step('[data-key="undo 7 picked"]'); await wait(40); await step('[data-key="pick #31"]'); await step('[data-key="unpick"]')
  out.cut = all(".items .what p").filter(e => e.offsetParent && e.scrollHeight > e.clientHeight + 1 || e.scrollWidth > e.clientWidth + 1).map(e => e.textContent); out.nudged = NUDGED; location.hash = "orchard"; await wait(40)
  // Whoever has heard of a shared file needs no reader, only the sign stays.
  const clash = FIXTURE.machines[0].clashes[0], warn = () => (q("#needs .warn")?.textContent || "none") + " " + all(".clash").length
  out.knows = [warn()]; for (const told of [[3], [3, 5], [8]]) { clash.told = told; await look_up(); out.knows.push(warn()) }
  const small = all("button, nav a").filter(b => b.offsetParent && !b.classList.contains("who") && !b.classList.contains("pill") && b.getBoundingClientRect().height < 32).map(b => b.className + b.textContent.slice(0, 12))
  out.low = small.slice(0, 5); out.sideways = document.documentElement.scrollWidth - innerWidth
  document.body.innerHTML = ""; document.body.textContent = "RESULT " + JSON.stringify(out, null, 1) + JSON.stringify(copied, null, 1) + " END"
})().catch(e => { document.body.textContent = "RESULT " + e.stack + " END" }), 300)
