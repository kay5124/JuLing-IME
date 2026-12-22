import AppKit
import SwiftUI

@main
@MainActor
final class InstallerApp: NSObject, NSApplicationDelegate, NSWindowDelegate {
    private var window: NSWindow?
    private var model: InstallerModel?

    static func main() {
        let app = NSApplication.shared
        let delegate = InstallerApp()
        app.delegate = delegate
        app.setActivationPolicy(.regular)
        withExtendedLifetime(delegate) { app.run() }
    }

    func applicationDidFinishLaunching(_ notification: Notification) {
        let resources = Bundle.main.resourceURL ?? Bundle.main.bundleURL
        let package = InstallerPackage(launcher: resources.appendingPathComponent(InstallerPackage.launcherName, isDirectory: true))
        let installed = FileManager.default.homeDirectoryForCurrentUser
            .appendingPathComponent("Library/Input Methods/JuLing.app/Contents/Info.plist")
        let model = InstallerModel(
            version: Bundle.main.infoDictionary?["CFBundleShortVersionString"] as? String ?? "",
            installedVersion: NSDictionary(contentsOf: installed)?["CFBundleShortVersionString"] as? String,
            install: { try package.install() }
        )
        self.model = model

        let menu = NSMenu()
        let item = NSMenuItem()
        item.submenu = NSMenu()
        item.submenu?.addItem(withTitle: "結束安裝程式", action: #selector(NSApplication.terminate(_:)), keyEquivalent: "q")
        menu.addItem(item)
        NSApp.mainMenu = menu

        let window = NSWindow(contentRect: CGRect(origin: .zero, size: InstallerView.size),
                              styleMask: [.titled, .closable, .miniaturizable], backing: .buffered, defer: false)
        window.title = "安裝句翎注音"
        window.backgroundColor = Theme.paneColor
        window.isReleasedWhenClosed = false
        window.delegate = self
        window.contentView = NSHostingView(rootView: InstallerView(
            model: model, icon: NSApp.applicationIconImage, close: { NSApp.terminate(nil) }
        ))
        window.center()
        window.makeKeyAndOrderFront(nil)
        self.window = window
        NSApp.activate(ignoringOtherApps: true)
    }

    func windowShouldClose(_ sender: NSWindow) -> Bool { model?.step != .installing }

    func applicationShouldTerminate(_ sender: NSApplication) -> NSApplication.TerminateReply {
        model?.step == .installing ? .terminateCancel : .terminateNow
    }

    func applicationShouldTerminateAfterLastWindowClosed(_ sender: NSApplication) -> Bool { true }
}
