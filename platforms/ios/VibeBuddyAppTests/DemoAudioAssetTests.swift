import AVFoundation
import Foundation
import Testing
@testable import VibeBuddyApp

@Suite("Bundled Demo Mode M4A Assets")
struct DemoAudioAssetTests {
    @Test("All 3 bundled demo M4A audio clips exist, are under 200 KB, and decode as valid AAC audio")
    func demoAudioClipsIntegrity() throws {
        let hostBundle = Bundle.main
        #expect(DemoBroadcastFixtures.audioResourceNames.count == 3)

        for clipName in DemoBroadcastFixtures.audioResourceNames {
            let url = try #require(
                BroadcastAudioPlayer.demoAudioURL(named: clipName, in: hostBundle),
                "Missing bundled demo audio clip: \(clipName).m4a"
            )

            let data = try Data(contentsOf: url)
            #expect(data.count > 4_000, "Clip \(clipName).m4a unexpectedly small: \(data.count) bytes")
            #expect(data.count < 200_000, "Clip \(clipName).m4a exceeds 200 KB: \(data.count) bytes")
            #expect(data.count <= BroadcastWireConstants.maxAudioBytes)

            let audioFile = try AVAudioFile(forReading: url)
            let durationSeconds = Double(audioFile.length) / audioFile.fileFormat.sampleRate
            #expect(durationSeconds > 2.0, "Clip \(clipName).m4a duration too short: \(durationSeconds)s")
            #expect(audioFile.fileFormat.channelCount == 1)

            let player = try AVAudioPlayer(contentsOf: url)
            #expect(player.duration > 2.0)
        }
    }
}
