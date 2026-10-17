import Foundation
import Darwin
let pid = Int32(CommandLine.arguments[1])!
let output = URL(fileURLWithPath: CommandLine.arguments[2])
var samples: [[String: Any]] = []
var timebase = mach_timebase_info_data_t()
mach_timebase_info(&timebase)
let count = Int(CommandLine.arguments[3])!
let interval = Double(CommandLine.arguments[4])!
for index in 0...count {
 var usage = rusage_info_v4()
 let status = withUnsafeMutablePointer(to: &usage) { pointer in
  pointer.withMemoryRebound(to: rusage_info_t?.self, capacity: 1) { proc_pid_rusage(pid, RUSAGE_INFO_V4, $0) }
 }
 guard status == 0 else { print("probe failed", status); exit(1) }
 let sample: [String: Any] = ["sample": index, "time": Date().timeIntervalSince1970, "pid": pid,
  "userTimeRaw": usage.ri_user_time, "systemTimeRaw": usage.ri_system_time,
  "timebaseNumer": timebase.numer, "timebaseDenom": timebase.denom,
  "interruptWakeups": usage.ri_interrupt_wkups, "packageIdleWakeups": usage.ri_pkg_idle_wkups,
  "rssBytes": usage.ri_resident_size, "footprintBytes": usage.ri_phys_footprint,
  "diskBytesWritten": usage.ri_diskio_byteswritten, "logicalWrites": usage.ri_logical_writes,
  "billedEnergyRaw": usage.ri_billed_energy]
 samples.append(sample)
 try JSONSerialization.data(withJSONObject: samples, options: [.prettyPrinted, .sortedKeys]).write(to: output, options: .atomic)
 print("sample", index, "pid", pid)
 fflush(stdout)
 if index < count { Thread.sleep(forTimeInterval: interval) }
}
