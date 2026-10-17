import Foundation
@main struct ProjectionDifferential {
    static func main() throws {
var cases = [Data]()
let base = #"{"value":{"entries":[{"id":"kept","message":{"content":"中\\n文"}}]}}"#
for encoding in [String.Encoding.utf8, .utf16, .utf16BigEndian, .utf16LittleEndian, .utf32, .utf32BigEndian, .utf32LittleEndian] { cases.append(base.data(using: encoding)!) }
cases.append(Data([239,187,191]) + Data(base.utf8))
let forms = [
 #"{"v":0,"value":{"unused":[{},[1,true,null]],"entries":[]}}"#,
 #"{"value":{"entries":[{"a":1}]},"value":{"entries":[{"a":2}]}}"#,
 #"{"value":{"entries":[{"a":1}],"entries":[{"a":2}]}}"#,
 #"{"va\u006cue":{"entr\u0069es":[{"a":1}]}}"#,
 #"{"value":{"entries":[{"content":"\ud83d\ude00"}]}}"#,
 #"{"value":{"ignored":1e999,"entries":[]}}"#,
 #"{"value":{"ignored":"\ud800","entries":[]}}"#,
 #"{"value":{"ignored":[0,],"entries":[]}}"#,
 #"{"value":{"ignored":01,"entries":[]}}"#,
 #"{"value":{"entries":[]}} trailing"#,
 #"{"value":{"entries":[1]}}"#,
 #"{"value":{"entries":null}}"#]
cases += forms.map { Data($0.utf8) }
for extra in [#"{"value":{"entries":[],},}"#, #"{/*comment*/"value":{"entries":[]}}"#, #"{"value":{"entries":[],"ignored":1e308}}"#] { cases.append(Data(extra.utf8)) }
for depth in [500, 510, 511, 512, 513] { cases.append(Data(("{\"value\":{\"ignored\":" + String(repeating: "[", count: depth) + "0" + String(repeating: "]", count: depth) + ",\"entries\":[]}}").utf8)) }
for count in 0..<80 {
 let value: [String:Any] = ["ignored": Array(repeating: ["key": ["text":"😀 中\n文", "number":-0.25e10]], count: count), "entries": [["id":"kept-\(count)", "content":"Original \(count)"]]]
 cases.append(try JSONSerialization.data(withJSONObject: ["value":value]))
}
func original(_ data: Data) -> [[String:Any]]? {
 guard let root = try? JSONSerialization.jsonObject(with: data) as? [String:Any], let value = root["value"] as? [String:Any], let entries=value["entries"] as? [[String:Any]] else { return nil }; return entries
}
func projected(_ data: Data) -> [[String:Any]]? {
 var entries = [[String:Any]]()
 do { try JSONProjection.array(data, at: ["value","entries"]) { bytes in guard let entry = try JSONSerialization.jsonObject(with: bytes) as? [String:Any] else { throw JSONProjection.Failure.malformed }; entries.append(entry) };return entries } catch { return nil }
}
var mismatches = [Int]()
for (index,data) in cases.enumerated() {
 let before=original(data),after=projected(data)
 if (before == nil) != (after == nil) || (before != nil && !NSArray(array:before!).isEqual(to: after!)) { mismatches.append(index);print("DIFFERENCE case=\(index) originalValid=\(before != nil) projectedValid=\(after != nil)") }
}
print("JSON_PROJECTION_DIFFERENTIAL cases=\(cases.count) mismatches=\(mismatches.count)")
exit(mismatches.isEmpty ? 0 : 1)

    }
}
