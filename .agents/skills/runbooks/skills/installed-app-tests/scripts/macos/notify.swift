// notify <name> : posts one distributed notification. "com.apple.screenIsLocked" reaches every app that listens, not only Fenmark.
import Foundation
guard CommandLine.arguments.count == 2 else { print("usage: notify <notification name>"); exit(9) }
DistributedNotificationCenter.default().postNotificationName(.init(CommandLine.arguments[1]), object: nil, userInfo: nil, deliverImmediately: true)
RunLoop.current.run(until: Date().addingTimeInterval(0.05))
print("posted", CommandLine.arguments[1])
