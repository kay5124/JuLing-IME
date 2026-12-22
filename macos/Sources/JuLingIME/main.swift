import Cocoa
import CandidateUI
import JuLingCore
import JuLingModels
import JuLingSettings

/// 契約佔位入口（由包 1 完整實作 IMKServer 與雙模式啟動）。
@main
struct JuLingMain {
    static func main() {
        _ = JuLingCorePlaceholder.rustEngineVersion
    }
}
