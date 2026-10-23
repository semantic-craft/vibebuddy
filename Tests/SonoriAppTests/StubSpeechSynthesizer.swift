import AVFoundation

// No audio or network work. Tests release native delegate events explicitly.
final class StubSpeechSynthesizer: AVSpeechSynthesizer {
    var submitted: [AVSpeechUtterance] = []
    var stubPaused = false
    override var isPaused: Bool { stubPaused }
    override func speak(_ utterance: AVSpeechUtterance) { submitted.append(utterance) }
    override func pauseSpeaking(at boundary: AVSpeechBoundary) -> Bool { stubPaused = true; return true }
    override func continueSpeaking() -> Bool { stubPaused = false; return true }
    override func stopSpeaking(at boundary: AVSpeechBoundary) -> Bool { stubPaused = false; return true }
    func emitStart(_ utterance: AVSpeechUtterance) { delegate?.speechSynthesizer?(self, didStart: utterance) }
    func emitContinue(_ utterance: AVSpeechUtterance) { delegate?.speechSynthesizer?(self, didContinue: utterance) }
    func emitFinish(_ utterance: AVSpeechUtterance) { delegate?.speechSynthesizer?(self, didFinish: utterance) }
}
