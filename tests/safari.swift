import WebKit

let script = """
// Timers are slowed down in a window nobody sees, messages are not.
const out = [], wait = async () => { for (let i = 0; i < 5; i++) { document.body.offsetHeight; await new Promise(r => { const c = new MessageChannel(); c.port1.onmessage = r; c.port2.postMessage(0) }) } }
Object.defineProperty(document, "hidden", { value: false })
await look_up()
// The card furthest down. One above what is seen would move the page by as much as it grows, which is no mistake.
const last = () => state.agents.find(a => a.n === +[...document.querySelectorAll("#tree li[id^=A]")].at(-1).id.slice(1))
for (const where of ["#orchard", "#orchard/releases", "#all"]) {
  location.hash = where; await new Promise(r => setTimeout(r, 50))
  for (const y of [200, 500]) {
    scrollTo(0, y); await wait()
    const from = scrollY
    for (let i = 0; i < 4; i++) { const a = last(); a.now = "Something new " + i; a.state = i % 2 ? "idle" : "working"; draw(); await wait() }
    if (from < 50 || Math.abs(scrollY - from) > 1) out.push(`${where} went from ${from} to ${scrollY}`)
  }
}
// A nudge brings a notice on top and taking it back removes it. Neither moves what was tapped.
location.hash = "#orchard/releases"; await new Promise(r => setTimeout(r, 50))
for (const kind of ["nudge all", "nudge"]) {
  const find = key => document.querySelector(`[data-key="${key}"]`), at = e => Math.round(e.getBoundingClientRect().top), b = find(kind)
  b.scrollIntoView({ block: "center" }); await wait()
  const from = at(b); b.click(); await wait(); await look_up(); await wait()
  const box = find(kind.replace("nudge", "asked")), there = box && at(box)
  if (!(Math.abs(there - from) < 2) || !document.querySelector("#needs .ask")) out.push(`${kind} went from ${from} to ${there}`)
  await new Promise(r => setTimeout(r, 700)); find("undo 7 here").click(); await wait(); await look_up(); await wait()
  const back = find(kind) && at(find(kind))
  if (back === null || Math.abs(back - from) > 1) out.push(`${kind} came back at ${back}, not ${from}, page at ${scrollY} of ${document.documentElement.scrollHeight - innerHeight}`)
}
// The tree from left to right moves the page in both directions, and what is above it stays at the left.
location.hash = "#orchard"; await new Promise(r => setTimeout(r, 50)); document.querySelector("#turn").click(); await wait()
if (document.documentElement.scrollWidth > innerWidth) {
  const left = () => Math.round(document.querySelector("header").getBoundingClientRect().left), was = left()
  scrollTo(25, 150); await wait()
  if (scrollX !== 25 || scrollY !== 150) out.push(`the tree moved to ${scrollX}, ${scrollY}`)
  for (let i = 0; i < 4; i++) { const a = last(); a.now = "Something new " + i; a.state = i % 2 ? "idle" : "working"; draw(); await wait() }
  if (scrollX !== 25 || scrollY !== 150) out.push(`the tree went to ${scrollX}, ${scrollY}`)
  if (left() !== was) out.push(`the name went from ${was} to ${left()}`)
} else if (innerWidth < 500) out.push("the tree is not wider than the phone")
return out.join(", ")
"""

NSApplication.shared.setActivationPolicy(.prohibited)
_ = Task { @MainActor in
    var failed = false
    for (width, height) in [(390, 600), (667, 700), (858, 578)] {
        let view = WKWebView(frame: NSRect(x: 0, y: 0, width: width, height: height))
        let window = NSWindow(contentRect: view.frame, styleMask: .borderless, backing: .buffered, defer: false)
        window.isReleasedWhenClosed = false
        window.contentView = view
        let page = URL(fileURLWithPath: CommandLine.arguments[1])
        view.loadFileURL(page, allowingReadAccessTo: page.deletingLastPathComponent())
        while view.isLoading { try await Task.sleep(nanoseconds: 100_000_000) }
        do {
            let wrong = try await view.callAsyncJavaScript(script, contentWorld: .page) as? String ?? "No answer"
            print(width, wrong.isEmpty ? "stays where it is" : wrong)
            failed = failed || !wrong.isEmpty
        } catch { print(width, error); failed = true }
    }
    exit(failed ? 1 : 0)
}
DispatchQueue.main.asyncAfter(deadline: .now() + 40) { print("Took too long"); exit(1) }
NSApplication.shared.run()
