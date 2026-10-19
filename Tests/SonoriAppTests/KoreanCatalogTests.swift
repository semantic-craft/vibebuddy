import Foundation
import Testing
import SonoriAudio
import SonoriCore
@testable import SonoriApp

@MainActor struct KoreanCatalogTests {
    @Test func helixAvailableInEverySupportedLanguage() {
        for language in VoiceLanguage.allCases {
            let groups = LineupCatalog.groups(query: "Helix", filter: VoiceFilter.allCases.first { $0.language == language }!, favorites: [], entries: LineupCatalog.makeEntries(systemVoices: []))
            #expect(groups.flatMap(\.1).contains { $0.binding.provider == "grok" && $0.binding.voiceID == "helix" && $0.binding.language == language.bcp47 })
        }
    }
    @Test func koreanGroupBindings() {
        let groups = LineupCatalog.groups(query: "", filter: .korean, favorites: [], entries: LineupCatalog.makeEntries(systemVoices: []))
        let voices = groups.flatMap(\.1).map(\.binding)
        #expect(voices.contains { $0.voiceID == "ko-KR-SunHiNeural" && $0.language == "ko-KR" })
        #expect(voices.contains { $0.voiceID == "ko-KR-InJoonNeural" && $0.language == "ko-KR" })
        #expect(voices.contains { $0.provider == "grok" && $0.voiceID == "eve" && $0.language == "ko-KR" })
        #expect(VoiceServices.providers == [.edgeTTS, .minimax, .gemini, .openai, .grok, .qwen, .doubao, .mimo])
        #expect(ReadingLanguage.ko.label == "韩语")
        #expect(ReadingLanguage.ko.accepts("ko-KR"))
        #expect(VoiceLanguage.korean.bcp47 == "ko-KR")
    }
    @Test func koreanTilesOfferVoicesFromQwenDoubaoAndMiniMax() {
        let tiles = LineupCatalog.providerTiles(language: .korean, favorites: nil, in: LineupCatalog.makeEntries(systemVoices: []))
        for provider in ["qwen", "doubao", "minimax"] {
            #expect((tiles.first { $0.provider == provider }?.count ?? 0) > 0, "\(provider)")
        }
    }
    @Test func koreanSummaryPrompt() throws {
        var reading = ReadingSettings(); reading.language = .ko; reading.summary = true
        var service = TextServiceSettings(); service.endpoint = "https://example.test/v1/chat/completions"; service.model = "stub"
        let request = try ReportTextService.request(text: "Task pending", reading: reading, service: service, key: "stub-key")
        let body = try JSONSerialization.jsonObject(with: request.httpBody!) as! [String: Any]
        let messages = body["messages"] as! [[String: String]]
        #expect(messages[0]["content"]!.contains("한국어로만 작성하세요"))
    }

}
