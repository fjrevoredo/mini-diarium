// browser <bundle id> : title, address and page URL of the focused window. Uses accessibility, so macOS asks no Automation question.
import Cocoa
guard CommandLine.arguments.count == 2, let app = NSWorkspace.shared.runningApplications.first(where: { $0.bundleIdentifier?.lowercased() == CommandLine.arguments[1].lowercased() }) else { print("usage: browser <bundle id of a running browser>"); exit(9) }
let root = AXUIElementCreateApplication(app.processIdentifier)
func get(_ e: AXUIElement, _ k: String) -> Any? { var v: CFTypeRef?; return AXUIElementCopyAttributeValue(e, k as CFString, &v) == .success ? v : nil }
guard let f = get(root, "AXFocusedWindow") else { print("no focused window"); exit(1) }
let win = f as! AXUIElement
print("title:", get(win, "AXTitle") as? String ?? "")
var n = 0
func walk(_ e: AXUIElement, _ d: Int) {
  n += 1; if n > 3000 || d > 30 { return }
  let role = get(e, "AXRole") as? String
  if role == "AXTextField" { print("address:", get(e, "AXValue") as? String ?? "") }
  if role == "AXWebArea" { if let u = get(e, "AXURL") as? URL { print("page:", u) }; return }
  for c in (get(e, "AXChildren") as? [AXUIElement]) ?? [] { walk(c, d + 1) }
}
walk(win, 0)
