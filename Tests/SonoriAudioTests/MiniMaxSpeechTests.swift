import Foundation
import Testing
@testable import SonoriAudio

struct MiniMaxSpeechTests {
    @Test func envelopeErrorsAndMalformedHexNeverBecomeAudio() throws {
        #expect(try MiniMaxSpeechSynthesizer.audio(from: Data(#"{"base_resp":{"status_code":0},"data":{"status":2,"audio":"4944aBff"}}"#.utf8)) == Data([73, 68, 171, 255]))
        for code in [1002, 1039] {
            #expect(throws: SpeechSynthesisFailure.rateLimited) {
                try MiniMaxSpeechSynthesizer.audio(from: Data("{\"base_resp\":{\"status_code\":\(code),\"status_msg\":\"secret\"}}".utf8))
            }
        }
        #expect(throws: SpeechSynthesisFailure.transport) {
            try MiniMaxSpeechSynthesizer.audio(from: Data(#"{"base_resp":{"status_code":0},"data":{"status":1,"audio":"494433"}}"#.utf8))
        }
        for code in [1008, 2056] {
            #expect(throws: SpeechSynthesisFailure.quotaExceeded) {
                try MiniMaxSpeechSynthesizer.audio(from: Data("{\"base_resp\":{\"status_code\":\(code)}}".utf8))
            }
        }
        #expect(throws: SpeechSynthesisFailure.configuration) {
            try MiniMaxSpeechSynthesizer.audio(from: Data(#"{"base_resp":{"status_code":1042}}"#.utf8))
        }
        for hex in ["abc", "0x12", "zz"] {
            #expect(throws: SpeechSynthesisFailure.transport) {
                try MiniMaxSpeechSynthesizer.audio(from: Data("{\"base_resp\":{\"status_code\":0},\"data\":{\"status\":2,\"audio\":\"\(hex)\"}}".utf8))
            }
        }
    }

}
