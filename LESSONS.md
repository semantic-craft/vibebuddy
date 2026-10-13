# LESSONS

Format: one-line rule — reason — evidence — Seen N×.

- **Parsers of third-party tool data must skip unknown record types; only an unparseable complete line is bad data.** — Cursor added a role-less `{"type":"turn_ended"}` tail to every transcript; requiring `role` on every row threw `malformed` and marked the whole Cursor platform 「出错」. — commit b728390 (`CursorSource.parse`, `testTurnEndedTailIsToleratedAndEndsTurn`); Helios 2026-10-13, 13/13 transcripts affected. — Seen 1×.
- **When a watched external file vanishes, look where the tool moves it (archive dir, same name) before failing, and treat "gone" as ended, not error.** — Codex moves finished rollouts into `~/.codex/archived_sessions/`; Sonori kept 5 connections permanently `.failed`. — commit b728390 (`SourceRoots.archivedCodexTranscript`, `testCodexTranscriptMovedToArchiveIsFollowedAndMissingOneEnds`). — Seen 1×.
- **Aggregate status must not let one failing item paint the whole group as failed; show "connected · N issues".** — 1 bad file among 208 Codex connections turned the platform red and hid the real cause. — commit b728390 (`PlatformHealth`). — Seen 1×.
- **Surface the error type (not paths/content) in user-facing failure text.** — The generic 「来源暂不可用…」 hid `malformed` vs ENOENT; diagnosis needed reading the inbox and files by hand. — commit b728390 (`AppModel.errorKind`). — Seen 1×.
- **New sources are off by default, and migration must never silently turn one on; gate scanning, reading and speech on an explicit opt-in.** — PR #67 added Grok Build under the "enabled unless disabled" default, so the upgrade auto-attached 94 sessions the user never asked for. Inferring "enabled" from existing connections would have kept that mistake. — `SourceKind.legacy` + `SourcePreferences.enabledSources`, `SourceOptInTests`, `testOptInPlatformIsNotPolledUntilEnabled` (this PR); Helios inbox 2026-10-13 had 94 grok-build connections. — Seen 1×.

