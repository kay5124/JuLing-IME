/// 動作完成後給使用者看的一句話。
enum Notice: Equatable {
    case success(String)
    case info(String)
    case failure(String)

    var text: String {
        switch self {
        case .success(let text), .info(let text), .failure(let text): return text
        }
    }

    var isFailure: Bool {
        if case .failure = self { return true }
        return false
    }
}
