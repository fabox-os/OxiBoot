import SwiftUI

struct OxiBootApp: App {
    @StateObject private var model = AppModel()

    var body: some Scene {
        WindowGroup {
            ContentView()
                .environmentObject(model)
                .frame(minWidth: 560, idealWidth: 600, minHeight: 800, idealHeight: 940)
                .preferredColorScheme(.dark)
        }
        .windowResizability(.contentMinSize)
        .commands {
            CommandGroup(replacing: .newItem) {
                Button(model.t("ChooseImage")) { model.chooseImage() }.keyboardShortcut("o")
            }
            CommandMenu(model.t("TargetDrive")) {
                Button(model.t("Rescan")) { model.refreshDrives() }.keyboardShortcut("r")
                Divider()
                Button(model.t("Start")) { model.requestStart() }.disabled(!model.canStart)
                Button(model.t("DriveTest")) { model.requestTest() }.disabled(!model.canTest)
                Button(model.t("Cancel")) { model.cancel() }.keyboardShortcut(".").disabled(!model.isRunning)
                Divider()
                Button(model.t("Log")) { model.showLog = true }.keyboardShortcut("l")
            }
        }

        // Preferences (Cmd+,) with the same language picker as the gear button.
        Settings {
            SettingsView().environmentObject(model).preferredColorScheme(.dark)
        }
    }
}
