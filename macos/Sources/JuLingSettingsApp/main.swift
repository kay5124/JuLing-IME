import AppKit
import JuLingCore
import JuLingModels
import JuLingSettings

MainActor.assumeIsolated {
    let tab = JuLingSettingsTab.requested(by: CommandLine.arguments) ?? .general
    JuLingSettingsLauncher.run(backend: JuLingSettingsBackend(), initialTab: tab)
}
