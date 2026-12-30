import WebKit

let script = """
// Timers are slowed down in a window nobody sees, messages are not.
const out = [], wait = async () => { for (let i = 0; i < 5; i++) { document.body.offsetHeight; await new Promise(r => { const c = new MessageChannel(); c.port1.onmessage = r; c.port2.postMessage(0) }) } }
Object.defineProperty(document, "hidden", { value: false })
await look_up()
for (const where of ["#orchard", "#orchard/releases", "#all"]) {
  location.hash = where; await new Promise(r => setTimeout(r, 50))
  for (const y of [200, 500]) {
    scrollTo(0, y); await wait()
    const from = scrollY
    for (let i = 0; i < 4; i++) { state.agents[0].now = "Something new " + i; state.agents[0].state = i % 2 ? "idle" : "working"; draw(); await wait() }
    if (from < 50 || Math.abs(scrollY - from) > 1) out.push(`${where} went from ${from} to ${scrollY}`)
  }
}
return out.join(", ")
"""

NSApplication.shared.setActivationPolicy(.prohibited)
_ = Task { @MainActor in
    var failed = false
    for (width, height) in [(390, 600), (858, 578)] {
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
