import COxiBoot
import Foundation
import SwiftUI

// The privileged helper is this same executable, started as root through the system password
// dialog (see the Rust runner). Handle those launches before any UI is created.
let args = CommandLine.arguments
if args.count >= 5, args[1] == "--worker-files" {
    exit(oxi_run_worker_files(args[2], args[3], args[4]))
}
if args.count >= 2, args[1] == "--worker" {
    exit(oxi_run_worker_stdio())
}

OxiBootApp.main()
