import Cocoa
import InputMethodKit
import JuLingCore
import JuLingModels
import JuLingSettings

let tabs: [String: JuLingSettingsTab] = [
    "--settings": .general, "--phrases": .library, "--diagnostics": .diagnostics,
    "--about": .about, "--check-update": .about
]
MainActor.assumeIsolated {
    let app = NSApplication.shared
    if let tab = CommandLine.arguments.dropFirst().compactMap({ tabs[$0] }).first {
        app.setActivationPolicy(.regular)
        JuLingSettingsLauncher.run(backend: JuLingSettingsBackend(), initialTab: tab)
    } else {
        let server = IMKServer(name: JuLingPaths.connectionName,
                               bundleIdentifier: Bundle.main.bundleIdentifier ?? JuLingPaths.bundleIdentifier)
        withExtendedLifetime(server) { app.run() }
    }
}
