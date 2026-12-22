import XCTest
@testable import JuLingModels
@testable import CandidateUI

final class CandidateUISmokeTests: XCTestCase {
    func testModelsAccessible() {
        let vm = CandidateViewModel(head: "測試", status: "半形")
        XCTAssertFalse(vm.isEmpty)
    }
}
