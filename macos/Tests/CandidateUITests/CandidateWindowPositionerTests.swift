import XCTest
@testable import CandidateUI

final class CandidateWindowPositionerTests: XCTestCase {
    private let main = CGRect(x: 0, y: 0, width: 1440, height: 900)
    private let left = CGRect(x: -1920, y: 0, width: 1920, height: 1080)

    private func origin(_ anchor: CGRect, _ size: CGSize, _ visible: CGRect) -> CGPoint {
        CandidateWindowPositioner.origin(anchorRect: anchor, windowSize: size, visibleFrame: visible)
    }

    func testPlacesWindowBelowCaret() {
        let point = origin(
            CGRect(x: 300, y: 500, width: 2, height: 20), CGSize(width: 240, height: 260), main
        )
        XCTAssertEqual(point, CGPoint(x: 300, y: 234))
    }

    func testFlipsAboveCaretNearBottom() {
        let point = origin(
            CGRect(x: 300, y: 120, width: 2, height: 20), CGSize(width: 240, height: 260), main
        )
        XCTAssertEqual(point, CGPoint(x: 300, y: 146))
    }

    func testNegativeScreenClampsRightEdgeAndFlips() {
        let point = origin(
            CGRect(x: -40, y: 100, width: 2, height: 20), CGSize(width: 300, height: 220), left
        )
        XCTAssertEqual(point, CGPoint(x: -300, y: 126))
    }

    func testClampsLeftEdge() {
        let point = origin(
            CGRect(x: -1925, y: 600, width: 2, height: 20), CGSize(width: 300, height: 220), left
        )
        XCTAssertEqual(point, CGPoint(x: -1920, y: 374))
    }

    func testOversizedWindowSticksToVisibleOrigin() {
        let visible = CGRect(x: 10, y: 80, width: 400, height: 300)
        let point = origin(
            CGRect(x: 200, y: 200, width: 2, height: 20), CGSize(width: 900, height: 700), visible
        )
        XCTAssertEqual(point, visible.origin)
    }

    func testRespectsDockAndMenuBar() {
        let visible = CGRect(x: 0, y: 80, width: 1440, height: 795)
        let size = CGSize(width: 240, height: 260)
        XCTAssertEqual(origin(CGRect(x: 300, y: 340, width: 2, height: 20), size, visible).y, 366)
        XCTAssertEqual(origin(CGRect(x: 300, y: 346, width: 2, height: 20), size, visible).y, 80)
    }

    func testStaysInsideWhenNeitherSideFits() {
        let visible = CGRect(x: 0, y: 0, width: 800, height: 400)
        let size = CGSize(width: 200, height: 300)
        XCTAssertEqual(origin(CGRect(x: 50, y: 220, width: 2, height: 20), size, visible).y, 0)
        XCTAssertEqual(origin(CGRect(x: 50, y: 160, width: 2, height: 20), size, visible).y, 100)
    }

    func testPicksScreenContainingCaretOrNearest() {
        let screens = [
            CandidateScreen(frame: main, visibleFrame: main),
            CandidateScreen(frame: left, visibleFrame: left),
        ]
        func pick(_ x: CGFloat, _ y: CGFloat) -> CGRect? {
            let anchor = CGRect(x: x, y: y, width: 2, height: 20)
            return CandidateWindowPositioner.screen(for: anchor, in: screens)?.frame
        }
        XCTAssertEqual(pick(300, 500), main)
        XCTAssertEqual(pick(-40, 100), left)
        XCTAssertEqual(pick(300, 950), main)
        XCTAssertNil(CandidateWindowPositioner.screen(for: main, in: []))
    }

    func testRejectsCaretRectsThatWouldFlashInACorner() {
        let screens = [CandidateScreen(frame: main, visibleFrame: main)]
        func usable(_ rect: CGRect) -> Bool {
            CandidateWindowPositioner.isUsable(rect, in: screens)
        }
        XCTAssertFalse(usable(.zero))
        XCTAssertFalse(usable(CGRect(x: 0, y: 0, width: 1, height: 18)))
        XCTAssertFalse(usable(CGRect(x: 300, y: 500, width: 2, height: 0)))
        XCTAssertFalse(usable(.null))
        XCTAssertFalse(usable(.infinite))
        XCTAssertFalse(usable(CGRect(x: -9000, y: 100, width: 2, height: 20)))
        XCTAssertFalse(usable(CGRect(x: CGFloat.nan, y: 100, width: 2, height: 20)))
        XCTAssertTrue(usable(CGRect(x: 300, y: 500, width: 0, height: 18)))
        XCTAssertTrue(usable(CGRect(x: -5, y: 500, width: 1, height: 18)))
    }
}
