import XCTest
import SonoriAudio
@testable import SonoriApp

/// Pure phase → presentation mapping (#131).
@MainActor final class PlaybackPhaseTests: XCTestCase {
    func testLifecycleWordingStaysVerbatim() {
        XCTAssertEqual(PlaybackPhase.preparing.statusText, "正在准备摘要／译文")
        XCTAssertEqual(PlaybackPhase.synthesizing(provider: "minimax").statusText, "正在生成语音 · minimax")
        XCTAssertEqual(PlaybackPhase.awaitingSystemVoice.statusText, "等待系统语音开始")
        XCTAssertEqual(PlaybackPhase.playing(voice: "Tingting").statusText, "播放中 · Tingting")
        XCTAssertEqual(PlaybackPhase.playing(voice: nil).statusText, "播放中")
        XCTAssertEqual(PlaybackPhase.cue(label: "铃声").statusText, "提示音 · 铃声")
        XCTAssertEqual(PlaybackPhase.paused.statusText, "已暂停")
        XCTAssertEqual(PlaybackPhase.held.statusText, "勿扰中 · 已准备，等待朗读")
        XCTAssertNil(PlaybackPhase.idle.statusText)
        XCTAssertNil(PlaybackPhase.queued(count: 2).statusText)
    }

    func testIndicatorDistinguishesPreparingSynthesizingAndPlaying() {
        XCTAssertEqual(PlaybackPhase.preparing.indicator, .init(motion: .breathe, tint: .active))
        XCTAssertEqual(PlaybackPhase.synthesizing(provider: "x").indicator, .init(motion: .dots, tint: .active))
        XCTAssertEqual(PlaybackPhase.awaitingSystemVoice.indicator.motion, .dots)
        XCTAssertEqual(PlaybackPhase.playing(voice: nil).indicator, .init(motion: .pulse, tint: .active))
        XCTAssertEqual(PlaybackPhase.cue(label: "x").indicator.motion, .pulse)
    }

    func testRestingPhasesAreStill() {
        XCTAssertEqual(PlaybackPhase.idle.indicator.motion, .still)
        XCTAssertEqual(PlaybackPhase.queued(count: 1).indicator, .init(motion: .still, tint: .pending))
        XCTAssertEqual(PlaybackPhase.paused.indicator.motion, .still)
        XCTAssertEqual(PlaybackPhase.held.indicator, .init(motion: .still, tint: .attention))
    }

    func testReduceMotionStillsEveryIndicatorButKeepsTint() {
        let phases: [PlaybackPhase] = [.idle, .queued(count: 3), .preparing, .synthesizing(provider: "x"), .awaitingSystemVoice,
                                       .playing(voice: "v"), .cue(label: "c"), .paused, .held]
        for phase in phases {
            XCTAssertEqual(phase.indicator(reduceMotion: true).motion, .still, "\(phase)")
            XCTAssertEqual(phase.indicator(reduceMotion: true).tint, phase.indicator.tint, "\(phase)")
        }
    }

    func testAccessibilityTextNeverEmpty() {
        XCTAssertEqual(PlaybackPhase.idle.accessibilityText, "等待朗读")
        XCTAssertEqual(PlaybackPhase.queued(count: 2).accessibilityText, "2 条等待播放")
        XCTAssertEqual(PlaybackPhase.synthesizing(provider: "minimax").accessibilityText, "正在生成语音 · minimax")
    }

    func testResumeRestoresInFlightPhaseAndRecomputesResting() {
        XCTAssertEqual(PlaybackController.resumedPhase(.playing(voice: "v"), resting: .idle), .playing(voice: "v"))
        XCTAssertEqual(PlaybackController.resumedPhase(.synthesizing(provider: "p"), resting: .idle), .synthesizing(provider: "p"))
        XCTAssertEqual(PlaybackController.resumedPhase(.queued(count: 4), resting: .queued(count: 1)), .queued(count: 1))
        XCTAssertEqual(PlaybackController.resumedPhase(nil, resting: .idle), .idle)
        XCTAssertEqual(PlaybackController.resumedPhase(.paused, resting: .idle), .idle)
    }

    func testPhaseDotCycleStaysInRange() {
        for time in stride(from: -3.0, through: 6.0, by: 0.37) {
            let cycle = PhaseDot.cycle(time, period: 1.2)
            XCTAssertTrue((0..<1).contains(cycle))
            XCTAssertTrue((Theme.Motion.breatheFloor...1).contains(PhaseDot.breathe(time)))
            XCTAssertTrue((0...1).contains(PhaseDot.bead(time)))
        }
    }

    func testBackoffCountsDownAndIsStillAttention() {
        let start = Date(timeIntervalSinceReferenceDate: 100)
        let phase = PlaybackPhase.backingOff(provider: "minimax", retryAt: start.addingTimeInterval(2.2))
        XCTAssertEqual(phase.statusText(now: start), "MiniMax 限流 · 3 秒后重试")
        XCTAssertEqual(phase.statusText(now: start.addingTimeInterval(2.5)), "MiniMax 限流 · 正在重试")
        XCTAssertEqual(phase.capsuleNote(now: start.addingTimeInterval(1.5)), "1 秒后重试")
        XCTAssertEqual(phase.accessibilityText(now: start), "MiniMax 限流 · 3 秒后重试")
        XCTAssertEqual(phase.indicator, .init(motion: .still, tint: .attention))
        XCTAssertTrue(phase.isCountingDown)
        XCTAssertFalse(PlaybackPhase.playing(voice: nil).isCountingDown)
        XCTAssertNil(PlaybackPhase.playing(voice: nil).capsuleNote(now: start))
    }

    func testOnlyRateLimitTriggersBackoffAndNamesItself() {
        XCTAssertTrue(PlaybackController.isRateLimited(SpeechSynthesisFailure.rateLimited))
        for other: SpeechSynthesisFailure in [.quotaExceeded, .rejected, .configuration, .unreachable, .timedOut, .transport, .emptyAudio, .excessiveAudio] {
            XCTAssertFalse(PlaybackController.isRateLimited(other), "\(other)")
        }
        XCTAssertEqual(PlaybackController.failureEntry(provider: "minimax", error: SpeechSynthesisFailure.rateLimited), "MiniMax 限流")
        XCTAssertEqual(PlaybackController.failureEntry(provider: "minimax", error: SpeechSynthesisFailure.quotaExceeded), "minimax：额度或余额不足")
    }

    func testFailureReasonGroupsEverySynthesisFailure() {
        let expected: [(SpeechSynthesisFailure, PlaybackFailureReason)] = [
            (.rateLimited, .rateLimited), (.quotaExceeded, .quota), (.rejected, .credentials), (.configuration, .credentials),
            (.unreachable, .network), (.timedOut, .network), (.transport, .network), (.emptyAudio, .invalidAudio), (.excessiveAudio, .invalidAudio),
        ]
        for (failure, reason) in expected { XCTAssertEqual(PlaybackFailureReason(failure), reason, "\(failure)") }
        XCTAssertEqual(PlaybackFailureReason(AudioExecution.Failure.decode), .invalidAudio)
        XCTAssertEqual(PlaybackFailureReason(AudioExecution.Failure.resumeRejected), .other)
        XCTAssertEqual(PlaybackFailureReason(CancellationError()), .other)
        XCTAssertEqual(PlaybackFailureReason(nil), .other)
    }

    func testFailedPhaseShowsProviderReasonAndRedStillDot() {
        let phase = PlaybackPhase.failed(provider: "minimax", reason: .quota)
        XCTAssertEqual(phase.statusText, "MiniMax 生成失败 · 额度不足")
        XCTAssertEqual(phase.accessibilityText, "MiniMax 生成失败 · 额度不足")
        XCTAssertEqual(phase.capsuleNote(now: .now), "失败")
        XCTAssertEqual(phase.indicator, .init(motion: .still, tint: .failure))
        XCTAssertEqual(PlaybackPhase.failed(provider: "system", reason: .other).statusText, "播放失败")
        XCTAssertEqual(PlaybackController.resumedPhase(phase, resting: .idle), .idle)
    }
}
