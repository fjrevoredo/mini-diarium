import Cocoa
import ApplicationServices
setvbuf(stdout,nil,_IONBF,0)
let a = Array(CommandLine.arguments.dropFirst())
// UI driver for the Fenmark test build. It selects only an app inside FENMARK_TEST_DIR, never an installed one.
func die(_ m:String,_ c:Int32)->Never{ print(m); exit(c) }
if a.isEmpty { die("usage: ax verb [arg …] …   (verbs: see README.md)",9) }
guard let dir = ProcessInfo.processInfo.environment["FENMARK_TEST_DIR"], dir.hasPrefix("/"), dir.count>5 else { die("set FENMARK_TEST_DIR to the absolute test folder",9) }
// The name test is necessary: the WebKit helper has a relative path, which can look like a path in the current folder.
// With a locked screen the accessibility calls do not come back. Stop before the first one, and stop after a time limit.
if let d=CGSessionCopyCurrentDictionary() as? [String:Any], (d["CGSSessionScreenIsLocked"] as? Bool) == true { die("SCREEN LOCKED",5) }
alarm(UInt32(ProcessInfo.processInfo.environment["AX_LIMIT_S"] ?? "") ?? 120)
let base=URL(fileURLWithPath:dir).resolvingSymlinksInPath().path+"/"
let running=NSWorkspace.shared.runningApplications.filter{ $0.executableURL?.lastPathComponent=="mini-diarium" && $0.executableURL?.resolvingSymlinksInPath().path.hasPrefix(base) ?? false }
if running.count>1 { die("more than one test app runs: "+running.map{"\($0.processIdentifier) \($0.executableURL?.path ?? "?")"}.joined(separator:", "),1) }
guard let app = running.first else { die("no app",1) }
let pid = app.processIdentifier
let root = AXUIElementCreateApplication(pid)
AXUIElementSetAttributeValue(root,"AXEnhancedUserInterface" as CFString,true as CFTypeRef)
func g(_ e:AXUIElement,_ k:String)->Any?{ var v:CFTypeRef?; return AXUIElementCopyAttributeValue(e,k as CFString,&v) == .success ? v : nil }
func s(_ e:AXUIElement,_ k:String)->String{ if let x=g(e,k) as? String {return x}; if let n=g(e,k) as? NSNumber {return n.stringValue}; return "" }
func label(_ e:AXUIElement)->[String]{ ["AXTitle","AXDescription","AXValue","AXPlaceholderValue","AXDOMIdentifier","AXHelp"].map{s(e,$0)}.filter{!$0.isEmpty} }
func kids(_ e:AXUIElement)->[AXUIElement]{ (g(e,"AXChildren") as? [AXUIElement]) ?? [] }
@discardableResult func walk(_ e:AXUIElement,_ d:Int=0,_ f:(AXUIElement)->Bool)->Bool{ if f(e){return true}; if d>60 {return false}; for c in kids(e){ if walk(c,d+1,f){return true} }; return false }
// An open native sheet is modal: search only there.
func roots()->[AXUIElement]{ let ws=(g(root,"AXWindows") as? [AXUIElement]) ?? []; for w in ws { for c in kids(w) where s(c,"AXRole")=="AXSheet" { return [c] } }; return ws }
let clickable:Set<String>=["AXButton","AXCheckBox","AXRadioButton","AXMenuItem","AXLink","AXTab","AXPopUpButton","AXMenuButton","AXDisclosureTriangle"]
func find(_ t:String,_ roles:Set<String>,last:Bool=false)->AXUIElement?{ for exact in [true,false] { var r:AXUIElement?
  for w in roots(){ walk(w){ e in guard roles.contains(s(e,"AXRole")), label(e).contains(where:{ exact ? $0==t : $0.contains(t) }), (g(e,"AXEnabled") as? Bool) ?? true else {return false}; r=e; return !last }; if r != nil && !last {break} }
  if r != nil {return r} }; return nil }
func until<T>(_ sec:Double,_ f:()->T?)->T?{ let end=Date().addingTimeInterval(sec); repeat { if let x=f(){return x}; usleep(15000) } while Date()<end; return nil }
func fr(_ e:AXUIElement)->CGRect{ var p=CGPoint.zero, z=CGSize.zero; if let v=g(e,"AXPosition"){AXValueGetValue(v as! AXValue,.cgPoint,&p)}; if let v=g(e,"AXSize"){AXValueGetValue(v as! AXValue,.cgSize,&z)}; return CGRect(origin:p,size:z) }
func text()->[String]{ var o:[String]=[]; for w in roots(){ walk(w){ e in let r=s(e,"AXRole"), l=label(e); if !l.isEmpty { o.append(r.dropFirst(2)+(((g(e,"AXEnabled") as? Bool) ?? true) ? "":"(off)")+" | "+l.joined(separator:" | ")) }; return false } }; return o }
func front(){ app.activate(options:[]); _=until(2){ app.isActive ? true:nil }; if !app.isActive { let q=Process(); q.executableURL=URL(fileURLWithPath:"/usr/bin/osascript"); q.arguments=["-e","tell application \"System Events\" to set frontmost of (first process whose unix id is \(pid)) to true"]; try! q.run(); q.waitUntilExit(); _=until(2){ app.isActive ? true:nil } }; if !app.isActive { print("not active"); exit(3) } }
var lastKey=Date()
func key(_ c:Int,_ str:String?=nil,_ fl:CGEventFlags=[]){ for d in [true,false]{ let ev=CGEvent(keyboardEventSource:nil,virtualKey:CGKeyCode(c),keyDown:d)!; ev.flags=fl; if let x=str { let u=Array(x.utf16); ev.keyboardSetUnicodeString(stringLength:u.count,unicodeString:u)}; ev.postToPid(pid) }; lastKey=Date(); usleep(9000) }
func press(_ t:String,_ sec:Double=6,last:Bool=false)->Bool{ guard let e=until(sec,{find(t,clickable,last:last)}) else { print("NOT FOUND \(t)"); return false }; AXUIElementPerformAction(e,"AXPress" as CFString); return true }
func focus(_ e:AXUIElement){ front(); AXUIElementSetAttributeValue(e,"AXFocused" as CFString,true as CFTypeRef); usleep(120000) }
// a script: verb arg verb arg …
var i=0; func next()->String{ i+=1; return i<=a.count ? a[i-1] : "" }
while i<a.count { let v=next(); switch v {
 case "note": let n=next(); let gap=Date().timeIntervalSince(lastKey); DistributedNotificationCenter.default().postNotificationName(.init(n),object:nil,userInfo:nil,deliverImmediately:true); let f=DateFormatter(); f.dateFormat="HH:mm:ss.SSS"; print("\(f.string(from:Date())) posted \(n), \(Int(gap*1000)) ms after last key"); RunLoop.current.run(until:Date().addingTimeInterval(0.02))
 case "size": var sz=CGSize(width:Double(next())!,height:Double(next())!); let w=((g(root,"AXWindows") as? [AXUIElement]) ?? [])[0]; var pt=CGPoint(x:20,y:45); AXUIElementSetAttributeValue(w,"AXPosition" as CFString,AXValueCreate(.cgPoint,&pt)!); AXUIElementSetAttributeValue(w,"AXSize" as CFString,AXValueCreate(.cgSize,&sz)!); usleep(500000); print("window",fr(w))
 case "frames": let w=roots()[0]; let wf=fr(w); var c:[(String,CGRect)]=[]; let rs=clickable.union(["AXTextField","AXTextArea"])
   walk(w){ e in if rs.contains(s(e,"AXRole")), !s(e,"AXSubrole").contains("Button") || s(e,"AXSubrole")=="AXToggle" { let f=fr(e); if f.width>0 && f.height>0 { c.append((String(s(e,"AXRole").dropFirst(2))+" "+(label(e).first ?? "?").prefix(40),f)) } }; return false }
   print("controls \(c.count)")
   for (n,f) in c { if f.minX < wf.minX-1 || f.maxX > wf.maxX+1 { print("OUTSIDE-X",n,f) } }
   for a in 0..<c.count { for b in (a+1)..<max(a+1,c.count) { let i=c[a].1.intersection(c[b].1); if !i.isNull && i.width>2 && i.height>2 && !c[a].1.insetBy(dx:-1,dy:-1).contains(c[b].1) && !c[b].1.insetBy(dx:-1,dy:-1).contains(c[a].1) { print("OVERLAP",c[a].0,"<>",c[b].0,i) } } }
 case "pid": print(pid)
 case "dump": text().forEach{print($0.prefix(330).replacingOccurrences(of:"\n",with:"⏎"))}
 case "press": if !press(next()){exit(2)}
 case "after": let l=next(), b=next(); var seen=false; var r:AXUIElement?
   _=until(6){ () -> Bool? in seen=false; for w in roots(){ if walk(w,0,{ e in let lb=label(e); if !seen { if lb.contains(l){seen=true}; return false }; if clickable.contains(s(e,"AXRole")) && lb.contains(b) {r=e; return true}; return false }) {return true} }; return nil }
   if let e=r { AXUIElementPerformAction(e,"AXPress" as CFString) } else { print("NOT FOUND \(b) after \(l)"); exit(2) }
 case "last": if !press(next(),last:true){exit(2)}
 case "try": _=press(next(),0.6)
 case "type": let l=next(), t=next(); guard let e=until(6,{find(l,["AXTextField","AXTextArea"])}) else {print("NOT FOUND field \(l)"); exit(2)}; focus(e); for c in t { key(0,String(c)) }; usleep(80000)
 case "replace": let l=next(), t=next(); guard let e=until(6,{find(l,["AXTextField","AXTextArea"])}) else {print("NOT FOUND field \(l)"); exit(2)}; focus(e)
   var r=CFRange(location:0,length:s(e,"AXValue").utf16.count); AXUIElementSetAttributeValue(e,"AXSelectedTextRange" as CFString,AXValueCreate(.cfRange,&r)!); usleep(60000); if r.length>0 {key(51)}; for c in t { key(0,String(c)) }; usleep(80000)
 case "area": let t=next(); guard let e=until(6,{ () -> AXUIElement? in var r:AXUIElement?; for w in roots(){ walk(w){ if s($0,"AXRole")=="AXTextArea"{r=$0;return true};return false} }; return r}) else {print("no area"); exit(2)}; focus(e); for c in t { key(0,String(c)) }; usleep(80000)
 case "key": let c=Int(next())!; front(); key(c)
 case "mod": let c=Int(next())!, m=next(); var fl:CGEventFlags=[]; if m.contains("c"){fl.insert(.maskCommand)}; if m.contains("t"){fl.insert(.maskControl)}; if m.contains("s"){fl.insert(.maskShift)}; if m.contains("o"){fl.insert(.maskAlternate)}; front(); key(c,nil,fl)
 case "wait": let t=next(), n=Double(next())!; let st=Date(); let r=until(n){ text().first{$0.contains(t)} }; print(r.map{"\(String(format:"%.2f",Date().timeIntervalSince(st)))s \($0.prefix(300))"} ?? "TIMEOUT \(t)"); if r==nil {exit(4)}
 case "has": let t=next(); let m=text().filter{$0.contains(t)}; print("has[\(t)] \(m.count)"); m.prefix(4).forEach{print("   ",$0.prefix(260).replacingOccurrences(of:"\n",with:"⏎"))}
 case "gone": let t=next(); print(until(20){ text().contains{$0.contains(t)} ? nil:true } == true ? "gone \(t)":"STILL \(t)")
 case "path": // native file dialog: go to a path
   let p=next(); guard until(6,{ (((g(root,"AXWindows") as? [AXUIElement]) ?? []).contains{ kids($0).contains{s($0,"AXRole")=="AXSheet"} || s($0,"AXSubrole")=="AXDialog" }) ? true:nil }) != nil else {print("no dialog");exit(2)}
   usleep(500000); front()
   let q=Process(); q.executableURL=URL(fileURLWithPath:"/usr/bin/osascript"); q.arguments=["-e","tell application \"System Events\"\nif unix id of (first process whose frontmost is true) is not \(pid) then error \"not front\"\nkeystroke \"g\" using {command down, shift down}\nend tell"]; try! q.run(); q.waitUntilExit(); if q.terminationStatus != 0 {exit(3)}
   usleep(900000); var lastF:AXUIElement?; for w in roots(){ walk(w){ if s($0,"AXRole")=="AXTextField"{lastF=$0}; return false } }
   if let f=lastF { AXUIElementSetAttributeValue(f,"AXValue" as CFString,p as CFTypeRef) }; usleep(700000); front()
   let q2=Process(); q2.executableURL=q.executableURL; q2.arguments=["-e","tell application \"System Events\"\nif unix id of (first process whose frontmost is true) is not \(pid) then error \"not front\"\nkey code 36\nend tell"]; try! q2.run(); q2.waitUntilExit(); if q2.terminationStatus != 0 {exit(3)}; usleep(900000)
 case "setname": // Save As field of a native save dialog
   let n=next(); var f0:AXUIElement?; for w in roots(){ walk(w){ if s($0,"AXRole")=="AXTextField" && !label($0).contains("tag editor"){f0=$0;return true}; return false } }
   if let f=f0 { AXUIElementSetAttributeValue(f,"AXFocused" as CFString,true as CFTypeRef); AXUIElementSetAttributeValue(f,"AXValue" as CFString,n as CFTypeRef); usleep(200000) } else {print("no name field");exit(2)}
 case "sleep": usleep(UInt32(Double(next())!*1e6))
 default: print("bad verb \(v)"); exit(9) } }
