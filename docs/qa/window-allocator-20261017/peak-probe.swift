import Foundation
import Darwin
let pid = Int32(CommandLine.arguments[1])!
var usage = rusage_info_v4()
let status = withUnsafeMutablePointer(to: &usage) { p in
 p.withMemoryRebound(to: rusage_info_t?.self, capacity: 1) { proc_pid_rusage(pid, RUSAGE_INFO_V4, $0) }
}
guard status == 0 else { exit(1) }
let value: [String: Any] = ["pid": pid, "time": Date().timeIntervalSince1970, "footprintBytes": usage.ri_phys_footprint, "lifetimePeakBytes": usage.ri_lifetime_max_phys_footprint]
try JSONSerialization.data(withJSONObject: value, options: [.prettyPrinted, .sortedKeys]).write(to: URL(fileURLWithPath: CommandLine.arguments[2]))
