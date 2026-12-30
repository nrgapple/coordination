// Taps through the page of tests/page.py --taps and leaves what happened as its text.
setTimeout(async () => {
  const q = x => document.querySelector(x), all = x => [...document.querySelectorAll(x)], wait = ms => new Promise(r => setTimeout(r, ms)), out = {}, copied = []
  const go = async x => { q(x).click(); await wait(40) }
  Object.defineProperty(navigator, "clipboard", { value: { writeText: async t => { copied.push(t) } }, configurable: true })
  q('[data-key="A3"]').focus(); q('[data-key="A3"]').click()
  out.unfolds = !!q("#A3 .more"); out.focusKept = document.activeElement.dataset.key === "A3"
  draw(); out.keptAfterRedraw = !!q("#A3 .more")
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
  const parts = () => all("#releases > .release").map(r => !!r.querySelector(".items"))
  out.releases = [parts()]; await go('[data-key="fold orchard v55"]'); await go('[data-key="fold orchard v56"]'); await go('[data-key="fold orchard v54"]'); out.releases.push(parts(), CHOSEN.folds)
  const n = all(".history ol > li .row").length; await go('[data-key="history"]'); out.more = n + " to " + all(".history ol > li .row").length
  // The projects
  const narrow = innerWidth < 768
  await go("#menu"); out.panel = document.body.dataset.side
  if (narrow) { dispatchEvent(new KeyboardEvent("keydown", { key: "Escape" })); out.escape = document.body.dataset.side; await go("#menu") }
  await go('[data-key="project gazette"]'); await wait(200); out.project = [q("#name").textContent, document.body.dataset.side, all(".roots > li").map(l => l.id).join(), document.body.hasAttribute("data-releases"), CHOSEN.project].join(" ")
  await go("#needs button"); out.stuckElsewhere = q("#name").textContent + " " + !!q("#A4 .more")
  await go('[data-key="project "]'); await wait(200); out.groups = all(".group h2").map(h => h.textContent).join()
  await go('[data-key="soon orchard"]'); out.soon = location.hash
  const small = all("button, nav a").filter(b => b.offsetParent && !b.classList.contains("who") && !b.classList.contains("pill") && b.getBoundingClientRect().height < 32).map(b => b.className + b.textContent.slice(0, 12))
  out.small = small.slice(0, 5); out.sideways = document.documentElement.scrollWidth - innerWidth
  document.body.innerHTML = ""; document.body.textContent = "RESULT " + JSON.stringify(out, null, 1) + JSON.stringify(copied, null, 1) + " END"
}, 300)
