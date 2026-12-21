import COxiBoot
import Foundation

// MARK: - Data returned by the Rust core

struct Drive: Decodable, Identifiable, Hashable {
    let name: String
    let path: String
    let vendor: String
    let model: String
    let size: UInt64
    let removable: Bool
    let usb: Bool
    let system: Bool
    let mounts: [String]

    var id: String { path }

    var title: String {
        let id = "\(vendor) \(model)".trimmingCharacters(in: .whitespaces)
        return "\(id.isEmpty ? "Unknown device" : id) [\(Core.humanSize(size))] (\(path))"
    }
}

struct ImageFacts: Decodable {
    let ok: Bool
    let file_size: UInt64?
    let compression: String?
    let label: String?
    let is_iso: Bool?
    let warning: String?
    let error: String?
}

struct HashResult: Decodable {
    let ok: Bool
    let md5: String?
    let sha1: String?
    let sha256: String?
    let sha512: String?
    let error: String?
}

struct Language: Decodable, Identifiable, Hashable {
    let code: String
    let name: String
    var id: String { code }
}

enum JobEvent {
    case log(String)
    case status(String)
    case progress(UInt64, UInt64)
    case done(String)
    case failed(String)
    case cancelled

    var isTerminal: Bool {
        switch self {
        case .done, .failed, .cancelled: return true
        default: return false
        }
    }

    init?(json: String) {
        guard let obj = try? JSONSerialization.jsonObject(with: Data(json.utf8)) as? [String: Any],
              let type = obj["type"] as? String else { return nil }
        let text = obj["text"] as? String ?? ""
        switch type {
        case "log": self = .log(text)
        case "status": self = .status(text)
        case "progress":
            let done = (obj["done"] as? NSNumber)?.uint64Value ?? 0
            let total = (obj["total"] as? NSNumber)?.uint64Value ?? 0
            self = .progress(done, total)
        case "done": self = .done(text)
        case "failed": self = .failed(text)
        case "cancelled": self = .cancelled
        default: return nil
        }
    }
}

// MARK: - Calls into Rust

enum Core {
    /// Takes ownership of a string returned by the core and frees it.
    static func take(_ p: UnsafeMutablePointer<CChar>?) -> String {
        guard let p else { return "" }
        defer { oxi_free_string(p) }
        return String(cString: p)
    }

    static func decode<T: Decodable>(_ json: String, as type: T.Type) -> T? {
        try? JSONDecoder().decode(type, from: Data(json.utf8))
    }

    static func devices(includeAll: Bool) -> [Drive] {
        decode(take(oxi_list_devices(includeAll ? 1 : 0)), as: [Drive].self) ?? []
    }

    static func inspect(_ path: String) -> ImageFacts? {
        decode(take(oxi_inspect_image(path)), as: ImageFacts.self)
    }

    static func hash(_ path: String) -> HashResult? {
        decode(take(oxi_hash_file(path)), as: HashResult.self)
    }

    static func languages() -> [Language] {
        decode(take(oxi_languages()), as: [Language].self) ?? []
    }

    static func strings(_ code: String) -> [String: String] {
        decode(take(oxi_strings(code)), as: [String: String].self) ?? [:]
    }

    static func detectLanguage() -> String { take(oxi_detect_language()) }
    static func savedLanguage() -> String { take(oxi_saved_language()) }
    static func saveLanguage(_ code: String) { oxi_save_language(code) }
    static var version: String { take(oxi_version()) }

    static func humanSize(_ bytes: UInt64) -> String {
        let units = ["B", "KB", "MB", "GB", "TB", "PB"]
        var v = Double(bytes)
        var i = 0
        while v >= 1024, i < units.count - 1 {
            v /= 1024
            i += 1
        }
        return i == 0 ? "\(bytes) B" : String(format: "%.1f %@", v, units[i])
    }
}

// MARK: - Jobs

/// Receives the events of one running job. Events arrive on a Rust thread and are forwarded to
/// the main queue. The box keeps itself alive until the terminal event has been delivered.
final class JobCallbackBox {
    let handler: (JobEvent) -> Void

    init(handler: @escaping (JobEvent) -> Void) { self.handler = handler }

    func deliver(_ json: String) {
        guard let event = JobEvent(json: json) else { return }
        let terminal = event.isTerminal
        DispatchQueue.main.async { self.handler(event) }
        if terminal { Unmanaged.passUnretained(self).release() }
    }
}

private let eventTrampoline: OxiEventCb = { json, user in
    guard let json, let user else { return }
    Unmanaged<JobCallbackBox>.fromOpaque(user).takeUnretainedValue().deliver(String(cString: json))
}

final class JobHandle {
    private var raw: OpaquePointer?

    fileprivate init(_ raw: OpaquePointer?) { self.raw = raw }

    func cancel() { if let raw { oxi_job_cancel(raw) } }

    deinit { if let raw { oxi_job_free(raw) } }
}

enum Jobs {
    private static func start(handler: @escaping (JobEvent) -> Void,
                              _ launch: (OxiEventCb, UnsafeMutableRawPointer) -> OpaquePointer?) -> JobHandle {
        let box = JobCallbackBox(handler: handler)
        let user = Unmanaged.passRetained(box).toOpaque()
        return JobHandle(launch(eventTrampoline, user))
    }

    static func writeImage(device: String, image: String, verify: Bool, eject: Bool,
                           handler: @escaping (JobEvent) -> Void) -> JobHandle {
        start(handler: handler) { cb, user in
            oxi_job_write_image(device, image, verify ? 1 : 0, eject ? 1 : 0, cb, user)
        }
    }

    static func format(device: String, gpt: Bool, exfat: Bool, label: String, quick: Bool,
                       handler: @escaping (JobEvent) -> Void) -> JobHandle {
        start(handler: handler) { cb, user in
            oxi_job_format(device, gpt ? 1 : 0, exfat ? 1 : 0, label, quick ? 1 : 0, cb, user)
        }
    }

    static func driveTest(device: String, passes: Int, handler: @escaping (JobEvent) -> Void) -> JobHandle {
        start(handler: handler) { cb, user in
            oxi_job_bad_blocks(device, Int32(passes), cb, user)
        }
    }
}
