// windows app  -> number and frame of each window of the test app (FENMARK_TEST_DIR), and the capture permission
// windows dialogs -> system question windows that are on the screen (it does not click them)
import Cocoa
let mode = CommandLine.arguments.dropFirst().first ?? "app"
let all = (CGWindowListCopyWindowInfo([.optionOnScreenOnly], kCGNullWindowID) as? [[String: Any]]) ?? []
if mode == "dialogs" {
  for w in all {
    let o = (w["kCGWindowOwnerName"] as? String) ?? ""
    if ["UserNotificationCenter", "SecurityAgent", "CoreServicesUIAgent", "universalAccessAuthWarn"].contains(o) {
      print(w["kCGWindowNumber"]!, "SYSTEM DIALOG", o)
    }
  }
  exit(0)
}
guard let dir = ProcessInfo.processInfo.environment["FENMARK_TEST_DIR"], dir.hasPrefix("/") else { print("set FENMARK_TEST_DIR"); exit(9) }
let base = URL(fileURLWithPath: dir).resolvingSymlinksInPath().path + "/"
let pids = Set(NSWorkspace.shared.runningApplications.filter { $0.executableURL?.lastPathComponent == "mini-diarium" && $0.executableURL?.resolvingSymlinksInPath().path.hasPrefix(base) ?? false }.map { Int($0.processIdentifier) })
for w in all where pids.contains((w["kCGWindowOwnerPID"] as? Int) ?? -1) {
  let b = w["kCGWindowBounds"] as! [String: Any]
  print(w["kCGWindowNumber"]!, b["X"]!, b["Y"]!, b["Width"]!, b["Height"]!)
}
FileHandle.standardError.write("screen capture permission: \(CGPreflightScreenCaptureAccess())\n".data(using: .utf8)!)
