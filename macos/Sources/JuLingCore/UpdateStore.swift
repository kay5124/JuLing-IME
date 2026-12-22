import Darwin
import Foundation
import JuLingModels

struct UpdateStore {
    let caches: URL
    private var directory: URL {
        caches.appendingPathComponent(JuLingPaths.bundleIdentifier).appendingPathComponent("updates")
    }
    private let unsafePath = JuLingBackendError("更新目錄或檔案不安全，已停止操作")

    private func withDirectory<T>(create: Bool, action: (Int32) throws -> T) throws -> T {
        let flags = O_RDONLY | O_DIRECTORY | O_NOFOLLOW | O_CLOEXEC
        let root = open(caches.path, flags)
        guard root >= 0 else { throw unsafePath }
        defer { close(root) }
        func child(_ parent: Int32, _ name: String, privateMode: Bool) throws -> Int32 {
            if create && mkdirat(parent, name, 0o700) != 0 && errno != EEXIST { throw unsafePath }
            let fd = openat(parent, name, flags)
            guard fd >= 0 else { throw unsafePath }
            var st = stat()
            guard fstat(fd, &st) == 0, st.st_uid == getuid(),
                  privateMode ? (st.st_mode & 0o7777 == 0o700) : (st.st_mode & 0o022 == 0) else {
                close(fd)
                throw unsafePath
            }
            return fd
        }
        let app = try child(root, JuLingPaths.bundleIdentifier, privateMode: false)
        defer { close(app) }
        let updates = try child(app, "updates", privateMode: true)
        defer { close(updates) }
        return try action(updates)
    }

    func save(_ data: Data) throws -> URL {
        try withDirectory(create: true) { dir in
            let name = "JuLing-\(UUID().uuidString).dmg"
            let fd = openat(dir, name, O_WRONLY | O_CREAT | O_EXCL | O_NOFOLLOW | O_CLOEXEC, 0o600)
            guard fd >= 0 else { throw unsafePath }
            var complete = false
            defer {
                close(fd)
                if !complete { unlinkat(dir, name, 0) }
            }
            try data.withUnsafeBytes { buffer in
                guard let base = buffer.baseAddress else { throw unsafePath }
                var offset = 0
                while offset < buffer.count {
                    let n = write(fd, base.advanced(by: offset), buffer.count - offset)
                    if n < 0 && errno == EINTR { continue }
                    guard n > 0 else { throw JuLingBackendError("無法寫入更新檔") }
                    offset += n
                }
            }
            guard fsync(fd) == 0 else { throw JuLingBackendError("無法儲存更新檔") }
            complete = true
            cleanupOldFiles(in: dir, keeping: name)
            return directory.appendingPathComponent(name)
        }
    }

    private func cleanupOldFiles(in dir: Int32, keeping currentName: String) {
        let dupFd = dup(dir)
        guard dupFd >= 0 else { return }
        guard let stream = fdopendir(dupFd) else {
            close(dupFd)
            return
        }
        defer { closedir(stream) }
        while let entry = readdir(stream) {
            let fileName = withUnsafePointer(to: entry.pointee.d_name) { ptr in
                ptr.withMemoryRebound(to: CChar.self, capacity: Int(NAME_MAX) + 1) {
                    String(cString: $0)
                }
            }
            if fileName != currentName, fileName.hasPrefix("JuLing-"), fileName.hasSuffix(".dmg") {
                unlinkat(dir, fileName, 0)
            }
        }
    }

    func reopen(_ url: URL, size: Int, verify: (Data) throws -> Void,
                openFile: (URL, () throws -> Void) throws -> Void) throws {
        guard url.isFileURL, url == directory.appendingPathComponent(url.lastPathComponent) else { throw unsafePath }
        try withDirectory(create: false) { dir in
            let fd = openat(dir, url.lastPathComponent, O_RDONLY | O_NONBLOCK | O_NOFOLLOW | O_CLOEXEC)
            guard fd >= 0 else { throw unsafePath }
            defer { close(fd) }
            var st = stat()
            guard fstat(fd, &st) == 0, st.st_mode & S_IFMT == S_IFREG,
                  st.st_uid == getuid(), st.st_nlink == 1, st.st_mode & 0o7777 == 0o600,
                  st.st_size == size else { throw unsafePath }
            var bytes = Data(count: size)
            try bytes.withUnsafeMutableBytes { buffer in
                guard let base = buffer.baseAddress else { throw unsafePath }
                var offset = 0
                while offset < size {
                    let n = read(fd, base.advanced(by: offset), size - offset)
                    if n < 0 && errno == EINTR { continue }
                    guard n > 0 else { throw unsafePath }
                    offset += n
                }
            }
            try verify(bytes)
            func checkPath() throws {
                var current = stat()
                guard lstat(url.path, &current) == 0, current.st_dev == st.st_dev, current.st_ino == st.st_ino,
                      current.st_mode == st.st_mode, current.st_size == st.st_size, current.st_nlink == 1,
                      current.st_ctimespec.tv_sec == st.st_ctimespec.tv_sec,
                      current.st_ctimespec.tv_nsec == st.st_ctimespec.tv_nsec else { throw unsafePath }
            }
            try checkPath()
            try openFile(url, checkPath)
        }
    }
}
