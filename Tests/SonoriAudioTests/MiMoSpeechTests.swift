import Foundation
import Testing
@testable import SonoriAudio

struct MiMoSpeechTests {
    @Test func incompleteAndInvalidAudioAreRejected() throws {
        for (finish, encoded, failure) in [("length", "AQI=", SpeechSynthesisFailure.transport),
                                           ("stop", "!invalid!", .transport),
                                           ("stop", "", .emptyAudio)] {
            let data = try JSONSerialization.data(withJSONObject: ["choices": [["finish_reason": finish,
                "message": ["audio": ["data": encoded]]]]])
            #expect(throws: failure) { try MiMoSpeechSynthesizer.audio(from: data) }
        }
    }
    @Test func catalogDoesNotOfferJapanese() {
        #expect(VoiceProvider.readAloudProviders.contains(.mimo))
        #expect(VoiceCatalog.voices(.readAloud, .mimo).count == 8)
        #expect(VoiceCatalog.voices(.readAloud, .mimo).allSatisfy { !$0.speaks(.japanese) })
    }
}
