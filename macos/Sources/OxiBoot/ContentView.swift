import AppKit
import SwiftUI
import UniformTypeIdentifiers

struct ContentView: View {
    @EnvironmentObject var m: AppModel

    var body: some View {
        VStack(spacing: 0) {
            VStack(spacing: 14) {
                Header()
                ScrollView(showsIndicators: false) {
                    VStack(spacing: 14) {
                        TargetCard()
                        SourceCard()
                        OptionsCard()
                    }
                    .disabled(m.isRunning)
                    .opacity(m.isRunning ? 0.6 : 1)
                }
            }
            .padding(.horizontal, 18)
            .padding(.top, 14)
            BottomBar()
        }
        .foregroundColor(Theme.text)
        .background(LinearGradient(colors: [Theme.bgTop, Theme.bgBottom], startPoint: .top, endPoint: .bottom))
        .overlay(
            RoundedRectangle(cornerRadius: 0)
                .stroke(Theme.orange, style: StrokeStyle(lineWidth: 3, dash: [10, 6]))
                .opacity(m.dropTargeted ? 1 : 0)
                .padding(6)
                .allowsHitTesting(false))
        .onDrop(of: [.fileURL], isTargeted: $m.dropTargeted) { providers in
            guard let p = providers.first else { return false }
            p.loadItem(forTypeIdentifier: UTType.fileURL.identifier, options: nil) { item, _ in
                if let data = item as? Data, let url = URL(dataRepresentation: data, relativeTo: nil) {
                    DispatchQueue.main.async {
                        m.mode = .image
                        m.setImage(url.path)
                    }
                }
            }
            return true
        }
        .onAppear { scheduleSnapshotIfRequested() }
        .task {
            // Poll for drives being plugged in or removed.
            while !Task.isCancelled {
                m.refreshDrives()
                try? await Task.sleep(nanoseconds: 2_000_000_000)
            }
        }
        .alert(item: $m.pending) { job in
            Alert(
                title: Text(m.t("ConfirmTitle")),
                message: Text("\(about(job))\n\(job.drive.title)\n\n\(m.t("EraseWarn"))"),
                primaryButton: .destructive(Text(m.t("EraseContinue"))) { m.confirm(job) },
                secondaryButton: .cancel(Text(m.t("Cancel"))))
        }
        .sheet(isPresented: $m.showSettings) { SettingsView().environmentObject(m) }
        .sheet(isPresented: $m.showLog) { LogView().environmentObject(m) }
        .sheet(isPresented: $m.showHash) { HashView().environmentObject(m) }
    }

    /// `OXIBOOT_SHOT=/path.png` saves an image of the window after a moment and quits.
    private func scheduleSnapshotIfRequested() {
        guard let path = ProcessInfo.processInfo.environment["OXIBOOT_SHOT"] else { return }
        DispatchQueue.main.asyncAfter(deadline: .now() + 4) {
            // A sheet (for example Settings) is a window of its own: capture it when one is open.
            let main = NSApp.windows.first(where: { $0.isVisible && $0.contentView != nil })
            let target = main?.attachedSheet ?? main
            guard let view = target?.contentView,
                  let rep = view.bitmapImageRepForCachingDisplay(in: view.bounds) else { exit(2) }
            view.cacheDisplay(in: view.bounds, to: rep)
            if let data = rep.representation(using: .png, properties: [:]) {
                try? data.write(to: URL(fileURLWithPath: path))
            }
            // Publish the window number and stay alive a little, so a script can run
            // `screencapture -l` and get the whole window including its title bar buttons.
            if let n = target?.windowNumber { try? "\(n)".write(toFile: path + ".id", atomically: true, encoding: .utf8) }
            DispatchQueue.main.asyncAfter(deadline: .now() + 8) { exit(0) }
        }
    }

    private func about(_ job: PendingJob) -> String {
        switch job.kind {
        case .write: return m.t("AboutWrite")
        case .format: return m.t("AboutFormat")
        case .test: return m.t("AboutTest")
        }
    }
}

// MARK: - Header

struct Header: View {
    @EnvironmentObject var m: AppModel

    var body: some View {
        HStack(spacing: 16) {
            Image(nsImage: NSApp.applicationIconImage)
                .resizable()
                .frame(width: 68, height: 68)
            VStack(alignment: .leading, spacing: 2) {
                (Text("Oxi").foregroundColor(Theme.text) + Text("Boot").foregroundColor(Theme.orange))
                    .font(.system(size: 36, weight: .bold))
                Text(m.t("Tagline")).font(.system(size: 14.5)).foregroundColor(Theme.muted).lineLimit(1)
            }
            Spacer()
            Text(m.isRunning ? m.t("Busy") : m.driveCountText)
                .font(.system(size: 15))
                .foregroundColor(m.isRunning ? Theme.orange : Theme.muted)
            Button { m.showSettings = true } label: {
                Image(systemName: "gearshape.fill").font(.system(size: 18)).foregroundColor(Theme.orange)
                    .frame(width: 42, height: 42)
                    .background(Theme.field, in: RoundedRectangle(cornerRadius: 12))
                    .overlay(RoundedRectangle(cornerRadius: 12).stroke(Theme.edgeHi, lineWidth: 1))
            }
            .buttonStyle(.plain)
            .help(m.t("Settings"))
        }
    }
}

// MARK: - Cards

struct TargetCard: View {
    @EnvironmentObject var m: AppModel

    var body: some View {
        Card {
            VStack(alignment: .leading, spacing: 12) {
                StepTitle(number: 1, title: m.t("TargetDrive"), hint: m.t("TargetHint"))
                HStack(spacing: 10) {
                    Picker("", selection: Binding(get: { m.selected ?? "" }, set: { m.selected = $0.isEmpty ? nil : $0 })) {
                        if m.selected == nil || m.drives.isEmpty { Text(m.t("NoDrive")).tag("") }
                        ForEach(m.drives) { d in
                            Text(d.system ? "⚠ \(d.title) (\(m.t("SystemDisk")))" : d.title).tag(d.path)
                        }
                    }
                    .labelsHidden()
                    .frame(maxWidth: .infinity)
                    Button { m.refreshDrives() } label: {
                        Image(systemName: "arrow.clockwise").font(.system(size: 17, weight: .semibold)).foregroundColor(Theme.orange)
                            .frame(width: 42, height: 42)
                            .background(Theme.field, in: RoundedRectangle(cornerRadius: 12))
                            .overlay(RoundedRectangle(cornerRadius: 12).stroke(Theme.edgeHi, lineWidth: 1))
                    }
                    .buttonStyle(.plain)
                    .help(m.t("Rescan"))
                }
                if let d = m.selectedDrive {
                    HStack(spacing: 10) {
                        if d.system {
                            Chip(text: m.t("SystemLocked"), color: Theme.danger)
                        } else if !d.mounts.isEmpty {
                            Chip(text: m.t("Mounted"), color: Theme.ok, symbol: "checkmark")
                            Text(d.mounts.joined(separator: ", ")).font(.system(size: 13.5)).foregroundColor(Theme.muted).lineLimit(1)
                        } else {
                            Chip(text: m.t("ReadyChip"), color: Theme.ok, symbol: "checkmark")
                        }
                    }
                }
                HStack {
                    Toggle(m.t("ShowInternal"), isOn: $m.showInternal)
                        .toggleStyle(OxiCheckStyle())
                        .onChange(of: m.showInternal) { _ in m.refreshDrives() }
                    Spacer()
                    Text(m.t("DriveHealth")).font(.system(size: 15))
                    Toggle("", isOn: $m.driveHealth).toggleStyle(.switch).tint(Theme.orange).labelsHidden()
                        .help(m.t("DriveHealthTip"))
                }
            }
        }
    }
}

struct SourceCard: View {
    @EnvironmentObject var m: AppModel

    var body: some View {
        Card {
            VStack(alignment: .leading, spacing: 12) {
                StepTitle(number: 2, title: m.t("Source"))
                HStack(spacing: 14) {
                    Text(m.t("BootSelection")).font(.system(size: 15.5))
                    Picker("", selection: $m.mode) {
                        Text(m.t("DiskOrIso")).tag(Mode.image)
                        Text(m.t("NonBootable")).tag(Mode.format)
                    }
                    .labelsHidden()
                    .frame(width: 230)
                    Spacer()
                }
                if m.mode == .format {
                    Text(m.t("FormatInfo")).foregroundColor(Theme.muted)
                } else {
                    HStack(alignment: .top) {
                        VStack(alignment: .leading, spacing: 6) {
                            Text(m.imagePath.map { ($0 as NSString).lastPathComponent } ?? m.t("NoImage"))
                                .font(.system(size: 15, weight: m.imagePath == nil ? .regular : .semibold))
                                .foregroundColor(m.imagePath == nil ? Theme.muted : Theme.text)
                                .lineLimit(2)
                            if let f = m.imageFacts {
                                if f.ok {
                                    HStack(spacing: 8) {
                                        Chip(text: (f.is_iso ?? false) ? "ISO 9660" : "RAW", color: Theme.orange)
                                        Chip(text: Core.humanSize(f.file_size ?? 0))
                                        if let c = f.compression, c != "none" { Chip(text: c) }
                                    }
                                    if let w = f.warning { Text("⚠ \(w)").font(.system(size: 13)).foregroundColor(Theme.warn) }
                                } else if let e = f.error {
                                    Text(e).foregroundColor(Theme.danger)
                                }
                            }
                            if m.imagePath != nil {
                                Button(m.t("Checksums")) { m.computeChecksums() }.buttonStyle(.link).foregroundColor(Theme.orangeHi)
                            }
                        }
                        Spacer()
                        Button { m.chooseImage() } label: {
                            Label(m.t("ChooseImage"), systemImage: "folder")
                        }
                        .buttonStyle(OxiButtonStyle(kind: .accent))
                        .keyboardShortcut("o")
                    }
                    HStack(spacing: 8) {
                        ForEach(["ISO", "IMG", "DMG", "etc"], id: \.self) { t in
                            Text(t).font(.system(size: 14)).foregroundColor(Theme.muted)
                                .padding(.horizontal, 11).padding(.vertical, 6)
                                .background(Theme.fieldHi, in: RoundedRectangle(cornerRadius: 9))
                                .overlay(RoundedRectangle(cornerRadius: 9).stroke(Theme.edge, lineWidth: 1))
                        }
                    }
                }
            }
        }
    }
}

struct OptionsCard: View {
    @EnvironmentObject var m: AppModel

    var body: some View {
        Card {
            VStack(alignment: .leading, spacing: 12) {
                StepTitle(number: 3, title: m.t("Options"))
                if m.mode == .image {
                    Toggle(m.t("Verify"), isOn: $m.verify).toggleStyle(OxiCheckStyle())
                    Toggle(m.t("Poweroff"), isOn: $m.eject).toggleStyle(OxiCheckStyle())
                } else {
                    Grid(alignment: .leading, horizontalSpacing: 14, verticalSpacing: 10) {
                        GridRow {
                            Text(m.t("PartitionScheme"))
                            Picker("", selection: $m.useGPT) {
                                Text("MBR").tag(false)
                                Text("GPT").tag(true)
                            }
                            .pickerStyle(.segmented).labelsHidden().frame(width: 160)
                        }
                        GridRow {
                            Text(m.t("FileSystem"))
                            Picker("", selection: $m.useExFAT) {
                                Text("FAT32").tag(false)
                                Text("exFAT").tag(true)
                            }
                            .pickerStyle(.segmented).labelsHidden().frame(width: 160)
                        }
                        GridRow {
                            Text(m.t("Label"))
                            TextField("", text: $m.label).textFieldStyle(.plain).fieldBox().frame(width: 220)
                        }
                    }
                    Toggle(m.t("QuickFormat"), isOn: $m.quick).toggleStyle(OxiCheckStyle())
                    Toggle(m.t("Poweroff"), isOn: $m.eject).toggleStyle(OxiCheckStyle())
                }
                Button { withAnimation { m.showAdvanced.toggle() } } label: {
                    HStack(spacing: 8) {
                        Image(systemName: m.showAdvanced ? "chevron.down" : "chevron.right").frame(width: 18)
                        Text(m.t("Advanced"))
                    }
                }
                .buttonStyle(.plain)
                if m.showAdvanced {
                    HStack {
                        Text(m.t("BadBlocks"))
                        Stepper(value: $m.passes, in: 1...4) { Text("\(m.passes) \(m.t("Passes"))").foregroundColor(Theme.muted) }
                    }
                }
            }
        }
    }
}

// MARK: - Bottom bar

struct BottomBar: View {
    @EnvironmentObject var m: AppModel

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            HStack(spacing: 10) {
                Image(systemName: m.resultOK || m.isRunning ? "checkmark.circle" : "xmark.circle")
                    .font(.system(size: 22)).foregroundColor(m.resultOK || m.isRunning ? Theme.ok : Theme.danger)
                Text(m.statusText).font(.system(size: 17, weight: .bold))
                Spacer()
                if let p = m.progress, m.isRunning { Text("\(Int(p * 100))%").foregroundColor(Theme.muted) }
            }
            if let r = m.resultText, !m.isRunning {
                Text(r).font(.system(size: 13.5)).foregroundColor(m.resultOK ? Theme.ok : Theme.danger).lineLimit(3)
            }
            ProgressBar(value: m.isRunning ? m.progress : 0, indeterminate: m.isRunning && m.progress == nil)
            HStack(spacing: 10) {
                Button { m.showLog = true } label: { Label(m.t("Log"), systemImage: "doc.text") }
                    .buttonStyle(OxiButtonStyle(kind: .plain))
                Spacer()
                if m.isRunning {
                    Button(m.t("Cancel")) { m.cancel() }
                        .buttonStyle(OxiButtonStyle(kind: .primary)).keyboardShortcut(".")
                } else {
                    Button { m.requestTest() } label: { Label(m.t("DriveTest"), systemImage: "speedometer") }
                        .buttonStyle(OxiButtonStyle(kind: .plain)).disabled(!m.canTest).help(m.t("DriveTestTip"))
                    Button { m.requestStart() } label: { Label(m.t("Start"), systemImage: "play") }
                        .buttonStyle(OxiButtonStyle(kind: .primary)).disabled(!m.canStart)
                        .keyboardShortcut(.return)
                }
            }
        }
        .padding(.horizontal, 18)
        .padding(.vertical, 14)
        .background(Color.black.opacity(0.25))
    }
}

struct ProgressBar: View {
    let value: Double?
    let indeterminate: Bool
    @State private var phase: CGFloat = 0

    var body: some View {
        GeometryReader { geo in
            ZStack(alignment: .leading) {
                RoundedRectangle(cornerRadius: 6).fill(Theme.track)
                if indeterminate {
                    RoundedRectangle(cornerRadius: 5)
                        .fill(LinearGradient(colors: [Theme.orangeLo, Theme.orangeHi], startPoint: .leading, endPoint: .trailing))
                        .frame(width: geo.size.width * 0.22)
                        .offset(x: (geo.size.width + 40) * phase - 20)
                        .onAppear { withAnimation(.linear(duration: 1.4).repeatForever(autoreverses: false)) { phase = 1 } }
                } else if let v = value, v > 0 {
                    RoundedRectangle(cornerRadius: 5)
                        .fill(LinearGradient(colors: [Theme.orangeLo, Theme.orangeHi], startPoint: .leading, endPoint: .trailing))
                        .frame(width: max(6, (geo.size.width - 3) * v))
                        .padding(1.5)
                }
                RoundedRectangle(cornerRadius: 6).stroke(Theme.edge, lineWidth: 1)
            }
        }
        .frame(height: 12)
        .clipShape(RoundedRectangle(cornerRadius: 6))
    }
}

// MARK: - Sheets

struct SettingsView: View {
    @EnvironmentObject var m: AppModel
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        VStack(alignment: .leading, spacing: 16) {
            HStack {
                Label(m.t("Settings"), systemImage: "gearshape.fill").font(.system(size: 19, weight: .bold))
                Spacer()
                Button { dismiss() } label: { Image(systemName: "xmark.circle.fill").font(.system(size: 18)) }.buttonStyle(.plain)
            }
            Label(m.t("Language"), systemImage: "globe").font(.system(size: 15, weight: .semibold))
            Picker("", selection: Binding(get: { m.languageChoice }, set: { m.setLanguage($0) })) {
                Text(m.t("AutoLang")).tag("")
                Divider()
                ForEach(m.languages) { l in Text(l.name).tag(l.code) }
            }
            .labelsHidden()
            .frame(width: 320)
            Text("OxiBoot \(Core.version)").font(.system(size: 12.5)).foregroundColor(Theme.muted)
        }
        .padding(22)
        .frame(minWidth: 380)
        .background(Theme.cardBottom)
        .foregroundColor(Theme.text)
    }
}

struct LogView: View {
    @EnvironmentObject var m: AppModel
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            HStack {
                Text(m.t("Log").uppercased()).font(.system(size: 13, weight: .bold)).foregroundColor(Theme.muted)
                Spacer()
                Button(m.t("Copy")) {
                    NSPasteboard.general.clearContents()
                    NSPasteboard.general.setString(m.logLines.joined(separator: "\n"), forType: .string)
                }
                Button(m.t("HideLog")) { dismiss() }
            }
            ScrollView {
                Text(m.logLines.joined(separator: "\n"))
                    .font(.system(size: 12, design: .monospaced))
                    .foregroundColor(Theme.muted)
                    .textSelection(.enabled)
                    .frame(maxWidth: .infinity, alignment: .leading)
            }
        }
        .padding(18)
        .frame(width: 560, height: 360)
        .background(Theme.cardBottom)
    }
}

struct HashView: View {
    @EnvironmentObject var m: AppModel
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            HStack {
                Text(m.t("Checksums").trimmingCharacters(in: CharacterSet(charactersIn: "….")))
                    .font(.system(size: 18, weight: .bold))
                Spacer()
                Button { dismiss() } label: { Image(systemName: "xmark.circle.fill").font(.system(size: 18)) }.buttonStyle(.plain)
            }
            if m.hashBusy {
                ProgressView().progressViewStyle(.linear).tint(Theme.orange)
            } else if let r = m.hashResult {
                if r.ok {
                    ForEach([("MD5", r.md5), ("SHA-1", r.sha1), ("SHA-256", r.sha256), ("SHA-512", r.sha512)], id: \.0) { name, value in
                        Text(name).font(.system(size: 12)).foregroundColor(Theme.muted)
                        Text(value ?? "").font(.system(size: 12, design: .monospaced)).textSelection(.enabled)
                    }
                } else {
                    Text(r.error ?? "").foregroundColor(Theme.danger)
                }
            }
        }
        .padding(20)
        .frame(width: 520)
        .background(Theme.cardBottom)
        .foregroundColor(Theme.text)
    }
}
