import UIKit
import WebKit

/// A web view that takes the sizes of a folding phone. Folded, the browser's buttons cover 84 of its 466 points.
final class Phone: UIViewController {
    let web: WKWebView = {
        let c = WKWebViewConfiguration()
        c.ignoresViewportScaleLimits = true      // as Safari has it
        c.defaultWebpagePreferences.preferredContentMode = .mobile
        return WKWebView(frame: .zero, configuration: c)
    }()
    override func viewDidLoad() { view.addSubview(web); web.scrollView.contentInsetAdjustmentBehavior = .always }
    func be(_ width: CGFloat, covered: CGFloat) {
        view.frame = CGRect(x: 0, y: 0, width: width, height: 620)
        additionalSafeAreaInsets = UIEdgeInsets(top: 0, left: 0, bottom: 0, right: covered)
        web.frame = view.bounds
        view.layoutIfNeeded()
    }
    func scale() async -> Double { (try? await web.callAsyncJavaScript("return visualViewport.scale", contentWorld: .page) as? Double) ?? 0 }
    /// As Safari leaves it: 466 / 382.
    func magnify() async -> Bool {
        for _ in 0..<12 {
            web.scrollView.zoom(to: CGRect(x: 0, y: 0, width: web.bounds.width / 1.22, height: 400), animated: false)
            for _ in 0..<4 { await nap(0.05); if await scale() > 1.1 { return true } }
        }
        return false
    }
}
func nap(_ seconds: Double) async { try? await Task.sleep(nanoseconds: UInt64(seconds * 1e9)) }

@MainActor func story(_ p: Phone) async -> Bool {
    p.be(875, covered: 0)
    p.web.load(URLRequest(url: URL(string: CommandLine.arguments[1])!))
    while p.web.isLoading { await nap(0.05) }
    await nap(1)
    var good = await p.scale() == 1
    for (name, width, covered) in [("open", 875.0, 0.0), ("folded", 466.0, 84.0), ("open again", 875.0, 0.0)] {
        p.be(width, covered: covered); await nap(0.4)
        guard await p.magnify() else { print(name, "could not be magnified. Is the window covered?"); return false }
        var time = 0.0
        while time < 4, await p.scale() > 1.02 { await nap(0.1); time += 0.1 }
        let right = await p.scale() <= 1.02
        print(name, right ? "is right again after \(String(format: "%.1f", time)) s" : "stays magnified")
        good = good && right
    }
    // Whoever zooms by hand, and not right after folding, keeps what it is.
    await nap(3.2)
    guard await p.magnify() else { print("could not be magnified"); return false }
    await nap(2)
    let kept = await p.scale() > 1.1
    print(kept ? "zoomed by hand it stays" : "takes back what was zoomed by hand")
    return good && kept
}

final class Scene: UIResponder, UIWindowSceneDelegate {
    var window: UIWindow?
    func scene(_ scene: UIScene, willConnectTo session: UISceneSession, options: UIScene.ConnectionOptions) {
        let outer = UIViewController(), phone = Phone()
        window = UIWindow(windowScene: scene as! UIWindowScene)
        window!.rootViewController = outer
        outer.addChild(phone); outer.view.addSubview(phone.view); phone.didMove(toParent: outer)
        window!.makeKeyAndVisible()
        Task { @MainActor in exit(await story(phone) ? 0 : 1) }
    }
}
@main final class App: UIResponder, UIApplicationDelegate {
    func application(_ application: UIApplication, didFinishLaunchingWithOptions options: [UIApplication.LaunchOptionsKey: Any]? = nil) -> Bool {
        DispatchQueue.main.asyncAfter(deadline: .now() + 40) { print("Took too long"); exit(1) }
        return true
    }
    func application(_ application: UIApplication, configurationForConnecting session: UISceneSession, options: UIScene.ConnectionOptions) -> UISceneConfiguration {
        let c = UISceneConfiguration(name: nil, sessionRole: session.role); c.delegateClass = Scene.self; return c
    }
}
