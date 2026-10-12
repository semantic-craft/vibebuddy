import Foundation
import SonoriCore

/// Original synthesized PCM; no downloaded assets, system sounds, or network.
enum ChimeAudio {
    static func wave(_ chime: ProgressChime) -> Data {
        let index = ProgressChime.allCases.firstIndex(of: chime) ?? 0
        let rate = 22050
        let duration = 0.36 + Double(index % 5) * 0.08
        let count = Int(Double(rate) * duration)
        var data = Data()
        func word(_ value: UInt32, bytes: Int) {
            for offset in 0..<bytes { data.append(UInt8((value >> (8 * offset)) & 255)) }
        }
        data.append(contentsOf: "RIFF".utf8); word(UInt32(36 + count * 2), bytes: 4)
        data.append(contentsOf: "WAVEfmt ".utf8); word(16, bytes: 4); word(1, bytes: 2)
        word(1, bytes: 2); word(UInt32(rate), bytes: 4); word(UInt32(rate * 2), bytes: 4)
        word(2, bytes: 2); word(16, bytes: 2); data.append(contentsOf: "data".utf8); word(UInt32(count * 2), bytes: 4)
        for i in 0..<count {
            let t = Double(i) / Double(rate)
            let frequency = 440 + Double(index) * 73
            let envelope = min(1, t / 0.008) * pow(max(0, 1 - t / duration), 2)
            let overtone = sin(2 * .pi * frequency * (1.5 + Double(index % 3) / 2) * t)
            let wave = sin(2 * .pi * frequency * t) + 0.25 * overtone
            let sample = Int16(wave * envelope * 15000)
            word(UInt32(UInt16(bitPattern: sample)), bytes: 2)
        }
        return data
    }
}
