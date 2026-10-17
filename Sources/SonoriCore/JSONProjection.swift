import Foundation

/// Validates bounded JSON bytes without constructing objects for unconsumed
/// fields. Duplicate object keys follow JSONSerialization's first-value rule.
enum JSONProjection {
    enum Failure: Error { case malformed }

    static func array(_ data: Data, at path: [String], each: (Data) throws -> Void) throws {
        let data = try utf8(data)
        try data.withUnsafeBytes { raw in
            var scanner = Scanner(bytes: raw.bindMemory(to: UInt8.self))
            let selected = try scanner.value(depth: 0, path: path[...])
            scanner.whitespace()
            guard scanner.index == raw.count, let selected else { throw Failure.malformed }
            scanner.index = selected.lowerBound
            guard scanner.take(91) else { throw Failure.malformed }
            scanner.whitespace()
            if scanner.take(93) { return }
            while true {
                let start = scanner.index
                _ = try scanner.value(depth: 0, path: nil)
                try autoreleasepool { try each(data.subdata(in: start..<scanner.index)) }
                scanner.whitespace()
                if scanner.take(93) { return }
                guard scanner.take(44) else { throw Failure.malformed }
                scanner.whitespace()
                if scanner.take(93) { return }
            }
        }
    }

    /// JSONSerialization also accepts UTF-16/32 and a Unicode BOM. Keep those
    /// inputs working while the scanner itself operates on one byte encoding.
    private static func utf8(_ data: Data) throws -> Data {
        let head = Array(data.prefix(4))
        if head.contains(0) || head.starts(with: [254, 255]) || head.starts(with: [255, 254]) {
            // Keep Foundation's exact legacy-encoding acceptance. These unusual
            // encodings take the old materialising path, then release its graph.
            return try autoreleasepool {
                let object = try JSONSerialization.jsonObject(with: data)
                return try JSONSerialization.data(withJSONObject: object)
            }
        }
        guard String(data: data, encoding: .utf8) != nil else { throw Failure.malformed }
        return data.starts(with: [239, 187, 191]) ? Data(data.dropFirst(3)) : data
    }

    private struct Scanner {
        let bytes: UnsafeBufferPointer<UInt8>
        var index = 0
        var next: UInt8? { index < bytes.count ? bytes[index] : nil }
        mutating func whitespace() {
            while let c = next, c == 32 || c == 9 || c == 10 || c == 13 { index += 1 }
        }
        mutating func take(_ c: UInt8) -> Bool {
            guard next == c else { return false }
            index += 1; return true
        }
        mutating func string() throws -> Range<Int> {
            let start = index
            guard take(34) else { throw Failure.malformed }
            while let c = next {
                index += 1
                if c == 34 { return start..<index }
                guard c >= 32 else { throw Failure.malformed }
                if c != 92 { continue }
                guard let escape = next else { throw Failure.malformed }
                index += 1
                if [34, 92, 47, 98, 102, 110, 114, 116].contains(escape) { continue }
                guard escape == 117 else { throw Failure.malformed }
                let unit = try unicodeUnit()
                if (0xD800...0xDBFF).contains(unit) {
                    guard take(92), take(117), (0xDC00...0xDFFF).contains(try unicodeUnit()) else { throw Failure.malformed }
                } else if (0xDC00...0xDFFF).contains(unit) { throw Failure.malformed }
            }
            throw Failure.malformed
        }
        mutating func unicodeUnit() throws -> Int {
            var result = 0
            for _ in 0..<4 {
                guard let c = next else { throw Failure.malformed }
                let digit: Int
                switch c {
                case 48...57: digit = Int(c - 48)
                case 65...70: digit = Int(c - 65) + 10
                case 97...102: digit = Int(c - 97) + 10
                default: throw Failure.malformed
                }
                result = result * 16 + digit; index += 1
            }
            return result
        }
        mutating func number() throws {
            let start = index
            _ = take(45)
            if !take(48) {
                guard let c = next, (49...57).contains(c) else { throw Failure.malformed }
                repeat { index += 1 } while next.map { (48...57).contains($0) } == true
            }
            if take(46) {
                guard next.map({ (48...57).contains($0) }) == true else { throw Failure.malformed }
                repeat { index += 1 } while next.map { (48...57).contains($0) } == true
            }
            var exponent = false
            if take(101) || take(69) {
                exponent = true
                if !take(43) { _ = take(45) }
                guard next.map({ (48...57).contains($0) }) == true else { throw Failure.malformed }
                repeat { index += 1 } while next.map { (48...57).contains($0) } == true
            }
            if exponent || index - start > 19 {
                guard let number = Double(String(decoding: bytes[start..<index], as: UTF8.self)), number.isFinite else { throw Failure.malformed }
            }
        }
        mutating func value(depth: Int, path: ArraySlice<String>?) throws -> Range<Int>? {
            guard depth <= 512 else { throw Failure.malformed }
            whitespace()
            let start = index
            var selected: Range<Int>?
            var found = false
            guard let token = next else { throw Failure.malformed }
            if token == 123 || token == 91 { guard depth < 512 else { throw Failure.malformed } }
            switch token {
            case 123:
                index += 1; whitespace()
                if !take(125) {
                    while true {
                        let key = try string()
                        whitespace()
                        guard take(58) else { throw Failure.malformed }
                        var matches = false
                        if let name = path?.first, key.count <= 128 {
                            let rawKey = Data(bytes[key])
                            matches = (try JSONSerialization.jsonObject(with: rawKey, options: .fragmentsAllowed) as? String) == name
                        }
                        let child = try value(depth: depth + 1, path: matches && !found ? path?.dropFirst() : nil)
                        if matches && !found { selected = child; found = true }
                        whitespace()
                        if take(125) { break }
                        guard take(44) else { throw Failure.malformed }
                        whitespace()
                        if take(125) { break }
                    }
                }
            case 91:
                index += 1; whitespace()
                if !take(93) {
                    while true {
                        _ = try value(depth: depth + 1, path: nil)
                        whitespace()
                        if take(93) { break }
                        guard take(44) else { throw Failure.malformed }
                        whitespace()
                        if take(93) { break }
                    }
                }
            case 34: _ = try string()
            case 116, 102, 110:
                let literal: [UInt8] = next == 116 ? [116,114,117,101] : next == 102 ? [102,97,108,115,101] : [110,117,108,108]
                for c in literal { guard take(c) else { throw Failure.malformed } }
            case 45, 48...57: try number()
            default: throw Failure.malformed
            }
            return path?.isEmpty == true ? start..<index : selected
        }
    }
}
