import AppKit
import Foundation
import SwiftUI
import UniformTypeIdentifiers
import UserNotifications

enum Mode: Hashable { case image, format }
enum StatusKind: Equatable { case ready, starting, cancelling, finished, failed, custom(String) }

/// What the confirmation dialog is about to do.
struct PendingJob: Identifiable {
    enum Kind { case write, format, test }
    let id = UUID()
    let kind: Kind
    let drive: Drive
}

/// All state of the window. Everything is read and changed on the main thread.
final class AppModel: ObservableObject {
    // Drives
    @Published var drives: [Drive] = []
    @Published var selected: String?
    @Published var showInternal = false
    @Published var driveHealth = false
    @Published var passes = 1

    // Source and options
    @Published var mode: Mode = .image
    @Published var imagePath: String?
    @Published var imageFacts: ImageFacts?
    @Published var verify = true
    @Published var eject = false
    @Published var useGPT = false
    @Published var useExFAT = false
    @Published var label = ""
    @Published var quick = true
    @Published var showAdvanced = false

    // Progress
    @Published var isRunning = false
    @Published var status: StatusKind = .ready
    @Published var progress: Double?
    @Published var resultText: String?
    @Published var resultOK = true
    @Published var logLines: [String] = []

    // UI state
    @Published var pending: PendingJob?
    @Published var showLog = false
    @Published var showSettings = false
    @Published var showHash = false
    @Published var hashBusy = false
    @Published var hashResult: HashResult?
    @Published var dropTargeted = false

    // Language
    @Published var languages: [Language] = []
    @Published var strings: [String: String] = [:]
    @Published var languageChoice: String = ""   // "" = automatic

    private var handle: JobHandle?
    private var activity: NSObjectProtocol?
    private var queuedAfterTest: (() -> Void)?

    init() {
        // Development aids used to take the website screenshots.
        let env = ProcessInfo.processInfo.environment
        showInternal = env["OXIBOOT_SHOW_INTERNAL"] != nil
        showSettings = env["OXIBOOT_SHOW_SETTINGS"] != nil
        languages = Core.languages()
        languageChoice = Core.savedLanguage()
        loadStrings()
        requestNotificationPermission()
    }

    // MARK: Text

    func t(_ key: String) -> String { strings[key] ?? key }

    var statusText: String {
        switch status {
        case .ready: return t("StatusReady")
        case .starting: return t("StatusStarting")
        case .cancelling: return t("StatusCancelling")
        case .finished: return t("StatusFinished")
        case .failed: return t("StatusFailed")
        case .custom(let s): return s
        }
    }

    var driveCountText: String {
        t(drives.count == 1 ? "DriveOne" : "DriveMany").replacingOccurrences(of: "{n}", with: "\(drives.count)")
    }

    func loadStrings() {
        let code = languageChoice.isEmpty ? Core.detectLanguage() : languageChoice
        strings = Core.strings(code)
    }

    func setLanguage(_ code: String) {
        languageChoice = code
        Core.saveLanguage(code)
        loadStrings()
    }

    // MARK: Drives

    var selectedDrive: Drive? { drives.first { $0.path == selected } }

    func refreshDrives() {
        guard !isRunning else { return }
        let all = showInternal
        DispatchQueue.global(qos: .userInitiated).async {
            let found = Core.devices(includeAll: all)
            DispatchQueue.main.async {
                if found != self.drives { self.drives = found }
                if let s = self.selected, !found.contains(where: { $0.path == s }) { self.selected = nil }
                if self.selected == nil { self.selected = found.first { !$0.system }?.path }
            }
        }
    }

    // MARK: Image

    func chooseImage() {
        let panel = NSOpenPanel()
        panel.canChooseFiles = true
        panel.canChooseDirectories = false
        panel.allowsMultipleSelection = false
        panel.allowedContentTypes = ["iso", "img", "raw", "bin", "gz", "xz", "bz2", "zst", "dmg"]
            .compactMap { UTType(filenameExtension: $0) } + [.data]
        if panel.runModal() == .OK, let url = panel.url { setImage(url.path) }
    }

    func setImage(_ path: String) {
        imagePath = path
        imageFacts = nil
        DispatchQueue.global(qos: .userInitiated).async {
            let facts = Core.inspect(path)
            DispatchQueue.main.async {
                guard self.imagePath == path else { return }
                self.imageFacts = facts
                if let l = facts?.label, !l.isEmpty { self.label = l }
            }
        }
    }

    func computeChecksums() {
        guard let path = imagePath else { return }
        hashResult = nil
        hashBusy = true
        showHash = true
        DispatchQueue.global(qos: .userInitiated).async {
            let r = Core.hash(path)
            DispatchQueue.main.async {
                self.hashResult = r
                self.hashBusy = false
            }
        }
    }

    // MARK: Starting jobs

    var canStart: Bool {
        guard !isRunning, let d = selectedDrive, !d.system else { return false }
        return mode == .format || imageFacts?.ok == true
    }

    var canTest: Bool { !isRunning && (selectedDrive.map { !$0.system } ?? false) }

    func requestStart() {
        guard canStart, let d = selectedDrive else { return }
        pending = PendingJob(kind: mode == .image ? .write : .format, drive: d)
    }

    func requestTest() {
        guard canTest, let d = selectedDrive else { return }
        pending = PendingJob(kind: .test, drive: d)
    }

    func confirm(_ job: PendingJob) {
        pending = nil
        if driveHealth && job.kind != .test {
            // Run the drive test first, then the real job.
            queuedAfterTest = { [weak self] in self?.run(job) }
            run(PendingJob(kind: .test, drive: job.drive))
        } else {
            run(job)
        }
    }

    private func run(_ job: PendingJob) {
        isRunning = true
        status = .starting
        progress = nil
        resultText = nil
        let device = job.drive.path
        let onEvent: (JobEvent) -> Void = { [weak self] e in self?.handle(e) }
        switch job.kind {
        case .write:
            handle = Jobs.writeImage(device: device, image: imagePath ?? "", verify: verify, eject: eject, handler: onEvent)
        case .format:
            handle = Jobs.format(device: device, gpt: useGPT, exfat: useExFAT, label: label, quick: quick, handler: onEvent)
        case .test:
            handle = Jobs.driveTest(device: device, passes: passes, handler: onEvent)
        }
        activity = ProcessInfo.processInfo.beginActivity(
            options: [.userInitiated, .idleSystemSleepDisabled], reason: "Writing to a drive")
    }

    func cancel() {
        queuedAfterTest = nil
        status = .cancelling
        handle?.cancel()
    }

    private func handle(_ event: JobEvent) {
        switch event {
        case .log(let s): logLines.append(s)
        case .status(let s):
            logLines.append(s)
            status = .custom(s)
            progress = nil
        case .progress(let d, let total):
            progress = total == 0 ? 0 : min(1, Double(d) / Double(total))
            NSApp.dockTile.badgeLabel = "\(Int((progress ?? 0) * 100))%"
        case .done(let s): finish(ok: true, text: s)
        case .failed(let s): finish(ok: false, text: s)
        case .cancelled: finish(ok: false, text: "Cancelled")
        }
    }

    private func finish(ok: Bool, text: String) {
        logLines.append("\(ok ? "DONE" : "FAILED"): \(text)")
        handle = nil
        if let a = activity { ProcessInfo.processInfo.endActivity(a) }
        activity = nil
        NSApp.dockTile.badgeLabel = nil
        progress = nil
        if ok, let next = queuedAfterTest {
            queuedAfterTest = nil
            next()
            return
        }
        queuedAfterTest = nil
        isRunning = false
        status = ok ? .finished : .failed
        resultOK = ok
        resultText = text
        if ok { NSApp.requestUserAttention(.informationalRequest) } else { NSApp.requestUserAttention(.criticalRequest) }
        notify(title: "OxiBoot", body: "\(statusText): \(text)")
        refreshDrives()
    }

    // MARK: Notifications

    private func requestNotificationPermission() {
        guard Bundle.main.bundleIdentifier != nil else { return }
        UNUserNotificationCenter.current().requestAuthorization(options: [.alert, .sound]) { _, _ in }
    }

    private func notify(title: String, body: String) {
        guard Bundle.main.bundleIdentifier != nil else { return }
        let c = UNMutableNotificationContent()
        c.title = title
        c.body = body
        c.sound = .default
        UNUserNotificationCenter.current().add(UNNotificationRequest(identifier: UUID().uuidString, content: c, trigger: nil))
    }
}
