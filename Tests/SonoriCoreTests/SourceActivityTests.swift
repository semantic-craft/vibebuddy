import XCTest
import SonoriCore

/// #140: the tier policy is a pure mapping; boundaries are checked on a virtual clock.
final class SourceActivityTests: XCTestCase {
    func testTierBoundariesAndNextCheckOnVirtualClock() {
        let change = Date(timeIntervalSince1970: 1_800_000_000)
        func at(_ quiet: TimeInterval) -> SourceActivitySchedule {
            SourceActivityPolicy.schedule(lastChange: change, now: change.addingTimeInterval(quiet))
        }
        let cases: [(TimeInterval, SourceActivityTier, TimeInterval?)] = [
            (-5, .active, 3),               // change stamped ahead of the clock
            (0, .active, 3), (119.999, .active, 3),
            (120, .warm, 15), (1_799.999, .warm, 15),
            (1_800, .idle, 60), (86_400, .idle, 60),
            (86_400.001, .dormant, nil),
        ]
        for (quiet, tier, interval) in cases {
            let now = change.addingTimeInterval(quiet)
            XCTAssertEqual(at(quiet), SourceActivitySchedule(tier: tier, nextCheck: interval.map { now.addingTimeInterval($0) }),
                           "quiet for \(quiet) s")
        }
    }
}
