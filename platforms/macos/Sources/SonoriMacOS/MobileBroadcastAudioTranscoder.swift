@preconcurrency import AVFoundation
import AudioToolbox
import Foundation

public enum MobileBroadcastAudioTranscoder {
    public static let maxEncodedBytes = 240_000
    public static let targetSampleRate: Double = 24_000
    public static let targetBitRate = 24_000

    public static func transcodeToM4A(rawAudioData: Data) -> Data? {
        guard !rawAudioData.isEmpty else { return nil }

        let tempDir = FileManager.default.temporaryDirectory
            .appendingPathComponent("vibebuddy-m4a-\(UUID().uuidString)", isDirectory: true)
        do {
            try FileManager.default.createDirectory(at: tempDir, withIntermediateDirectories: true)
        } catch {
            return nil
        }
        defer {
            try? FileManager.default.removeItem(at: tempDir)
        }

        let inputExt = isWavHeader(rawAudioData) ? "wav" : "mp3"
        let inputURL = tempDir.appendingPathComponent("input.\(inputExt)")
        let outputURL = tempDir.appendingPathComponent("output.m4a")

        do {
            try rawAudioData.write(to: inputURL, options: .atomic)
            try encodeFile(from: inputURL, to: outputURL)
            let encoded = try Data(contentsOf: outputURL)
            guard !encoded.isEmpty, encoded.count <= maxEncodedBytes else {
                return nil
            }
            return encoded
        } catch {
            return nil
        }
    }

    private static func isWavHeader(_ data: Data) -> Bool {
        guard data.count >= 12 else { return false }
        let bytes = [UInt8](data.prefix(12))
        return bytes[0] == 0x52 && bytes[1] == 0x49 && bytes[2] == 0x46 && bytes[3] == 0x46
            && bytes[8] == 0x57 && bytes[9] == 0x41 && bytes[10] == 0x56 && bytes[11] == 0x45
    }

    private static func encodeFile(from inputURL: URL, to outputURL: URL) throws {
        let inputFile = try AVAudioFile(forReading: inputURL)
        let inputFormat = inputFile.processingFormat
        guard let targetPCMFormat = AVAudioFormat(
            commonFormat: .pcmFormatFloat32,
            sampleRate: targetSampleRate,
            channels: 1,
            interleaved: false
        ) else {
            throw NSError(domain: "MobileBroadcastAudioTranscoder", code: 1)
        }
        guard let converter = AVAudioConverter(from: inputFormat, to: targetPCMFormat) else {
            throw NSError(domain: "MobileBroadcastAudioTranscoder", code: 2)
        }

        let outputSettings: [String: Any] = [
            AVFormatIDKey: kAudioFormatMPEG4AAC,
            AVSampleRateKey: targetSampleRate,
            AVNumberOfChannelsKey: 1,
            AVEncoderBitRateKey: targetBitRate,
            AVEncoderAudioQualityKey: AVAudioQuality.medium.rawValue,
        ]

        // Scope outputFile so AVAudioFile finalizes and flushes the M4A moov box on deinit.
        do {
            let outputFile = try AVAudioFile(
                forWriting: outputURL,
                settings: outputSettings,
                commonFormat: .pcmFormatFloat32,
                interleaved: false
            )
            let inputChunkFrames: AVAudioFrameCount = 4096
            let outputChunkFrames: AVAudioFrameCount = 4096
            guard let readBuffer = AVAudioPCMBuffer(
                pcmFormat: inputFormat,
                frameCapacity: inputChunkFrames
            ),
            let writeBuffer = AVAudioPCMBuffer(
                pcmFormat: targetPCMFormat,
                frameCapacity: outputChunkFrames
            ) else {
                throw NSError(domain: "MobileBroadcastAudioTranscoder", code: 3)
            }

            var reachedEOF = false
            while true {
                var convertError: NSError?
                writeBuffer.frameLength = 0
                let status = converter.convert(to: writeBuffer, error: &convertError) { _, outStatus in
                    if reachedEOF {
                        outStatus.pointee = .endOfStream
                        return nil
                    }
                    readBuffer.frameLength = 0
                    do {
                        try inputFile.read(into: readBuffer, frameCount: inputChunkFrames)
                    } catch {
                        reachedEOF = true
                        outStatus.pointee = .endOfStream
                        return nil
                    }
                    if readBuffer.frameLength == 0 {
                        reachedEOF = true
                        outStatus.pointee = .endOfStream
                        return nil
                    }
                    outStatus.pointee = .haveData
                    return readBuffer
                }
                if let convertError {
                    throw convertError
                }
                if writeBuffer.frameLength > 0 {
                    try outputFile.write(from: writeBuffer)
                }
                if status == .endOfStream || status == .error {
                    break
                }
            }
        }
    }
}
