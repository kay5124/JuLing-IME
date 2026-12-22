import AppKit
import JuLingModels

/// 契約佔位實作（由包 2 完整實作非啟動浮動候選窗）。
@MainActor
public final class CandidatePanelController: CandidateWindowPresenting {
    public var onSelectCandidate: ((Int) -> Void)?

    public init() {}

    public func show(viewModel: CandidateViewModel, anchorRect: CGRect) {}
    public func hide() {}
}
