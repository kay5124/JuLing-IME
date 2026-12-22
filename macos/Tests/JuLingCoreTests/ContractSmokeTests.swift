import XCTest
@testable import JuLingCore
@testable import JuLingModels

final class ContractSmokeTests: XCTestCase {
    func testPopupViewParserSmoke() {
        let vm = PopupViewParser.parse("句翎ㄓㄨ\n  1. 住\n▶ 2. 注", status: "半形")
        XCTAssertEqual(vm.head, "句翎ㄓㄨ")
        XCTAssertEqual(vm.status, "半形")
        XCTAssertEqual(vm.rows.count, 2)
        XCTAssertTrue(vm.rows[1].selected)
        XCTAssertEqual(vm.rows[1].title, "注")
    }

    func testFFILinksRustVersion() throws {
        let repo = URL(fileURLWithPath: #filePath)
            .deletingLastPathComponent()
            .deletingLastPathComponent()
            .deletingLastPathComponent()
            .deletingLastPathComponent()
        let data = try Data(contentsOf: repo.appendingPathComponent("package.json"))
        let obj = try XCTUnwrap(JSONSerialization.jsonObject(with: data) as? [String: Any])
        let expected = try XCTUnwrap(obj["version"] as? String)
        XCTAssertEqual(JuLingEngineClient.version, expected)
    }
}
