import CoreGraphics

/// 一個螢幕的幾何；座標一律是 AppKit 全域座標（左下原點、Y 向上，可為負）。
public struct CandidateScreen: Equatable, Sendable {
    public var frame: CGRect
    public var visibleFrame: CGRect

    public init(frame: CGRect, visibleFrame: CGRect) {
        self.frame = frame
        self.visibleFrame = visibleFrame
    }
}

/// 候選窗定位的純幾何計算，不碰任何視窗。
public enum CandidateWindowPositioner {
    /// 候選窗與游標上下緣的距離。
    public static let gap: CGFloat = 6
    /// 游標落在螢幕外多遠以內仍視為有效（部分程式回報的座標會差幾點）。
    static let tolerance: CGFloat = 40

    /// 候選窗左下角的位置：預設放游標下方，放不下翻到上方，最後夾在可用範圍內。
    public static func origin(
        anchorRect: CGRect,
        windowSize: CGSize,
        visibleFrame: CGRect
    ) -> CGPoint {
        let below = anchorRect.minY - windowSize.height - gap
        let above = anchorRect.maxY + gap
        let fitsBelow = below >= visibleFrame.minY
        let fitsAbove = above + windowSize.height <= visibleFrame.maxY
        let roomBelow = anchorRect.minY - visibleFrame.minY
        let roomAbove = visibleFrame.maxY - anchorRect.maxY
        let y = fitsBelow || (!fitsAbove && roomBelow >= roomAbove) ? below : above
        return CGPoint(
            x: clamp(
                anchorRect.minX,
                from: visibleFrame.minX,
                to: visibleFrame.maxX - windowSize.width
            ),
            y: clamp(y, from: visibleFrame.minY, to: visibleFrame.maxY - windowSize.height)
        )
    }

    /// 游標所在的螢幕；落在螢幕縫隙時取最近的一個。
    public static func screen(for anchorRect: CGRect, in screens: [CandidateScreen]) -> CandidateScreen? {
        let point = CGPoint(x: anchorRect.midX, y: anchorRect.midY)
        return screens.first { $0.frame.contains(point) }
            ?? screens.min { distance(point, $0.frame) < distance(point, $1.frame) }
    }

    /// 程式還沒回報游標時常給全零或遠在螢幕外的矩形，照用會讓候選窗閃現在角落。
    public static func isUsable(_ anchorRect: CGRect, in screens: [CandidateScreen]) -> Bool {
        let values = [
            anchorRect.origin.x, anchorRect.origin.y, anchorRect.size.width, anchorRect.size.height,
        ]
        guard values.allSatisfy(\.isFinite), !anchorRect.isInfinite, anchorRect.height > 0,
              anchorRect.origin != .zero else {
            return false
        }
        let point = CGPoint(x: anchorRect.midX, y: anchorRect.midY)
        return screens.contains { distance(point, $0.frame) <= tolerance }
    }

    /// 上限小於下限（視窗比螢幕大）時貼齊下限。
    private static func clamp(_ value: CGFloat, from low: CGFloat, to high: CGFloat) -> CGFloat {
        max(low, min(value, high))
    }

    private static func distance(_ point: CGPoint, _ rect: CGRect) -> CGFloat {
        let dx = max(rect.minX - point.x, 0, point.x - rect.maxX)
        let dy = max(rect.minY - point.y, 0, point.y - rect.maxY)
        return (dx * dx + dy * dy).squareRoot()
    }
}
