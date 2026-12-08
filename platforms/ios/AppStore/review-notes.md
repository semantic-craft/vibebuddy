# App Review Notes — VibeBuddy 2.0.0 (Build 75)

## Overview of the 2.0 Architecture Redesign
VibeBuddy 2.0 is a complete, ground-up redesign focused exclusively on being a native iOS audio briefing companion for VibeBuddy on macOS.

Key architectural simplifications in 2.0:
- **Single transport**: Private iCloud CloudKit database (`iCloud.com.vibebuddy.app`) with encrypted payload fields (`encryptedValues`) and CloudKit push notifications handled by a minimal `UNNotificationServiceExtension`.
- **Minimal permissions**: Requires no camera, microphone, local network access, or transport security exceptions. Only `audio` (user-initiated spoken audio playback) and `remote-notification` (CloudKit push delivery) background modes are declared.
- **Standalone offline evaluation**: Built-in Demo Mode ships with 3 real bundled AAC M4A spoken briefings so reviewers can evaluate every feature immediately without a Mac or iCloud account.

## How to Test (No Mac or Sign-In Required)

### 1. Launch Demo Mode & Inspect Briefings
1. Open **VibeBuddy**.
2. Tap the **Demo** button in the top status banner (or **Preview Demo Briefings** in the empty state, or toggle **Demo Mode** inside **Settings**).
3. Three sample voice briefings appear: two Chinese briefings (one completion report, one Time-Sensitive attention briefing) and one English release briefing.
4. Test the **All / Unplayed / Attention** filter chips at the top of the feed.
5. Tap any briefing card to inspect its structured detail view (headline, summary, bullet highlights, and full spoken script).

### 2. Verify Background Audio & Lock-Screen Controls (Guideline 2.5.4)
1. In Demo Mode, tap **Play Queue** in the pinned bottom mini player (or tap the Play button on any briefing card or detail screen).
2. Confirm spoken audio plays cleanly using `AVAudioSession` (`.playback`, mode `.spokenAudio`).
3. Lock the iPhone screen while audio is playing.
4. Verify audio continues seamlessly on the Lock Screen and auto-advances to the next unplayed briefing.
5. Verify Lock Screen media controls (`MPNowPlayingInfoCenter` / `MPRemoteCommandCenter`) display the briefing title and agent name, and respond to Pause, Play, Next, Previous, and playback speed changes (1.0x / 1.25x / 1.5x).
6. Pause playback and verify the audio session stops cleanly—VibeBuddy never plays silent audio or uses background audio for keep-alive.

### 3. Live iCloud Private Database Sync
- When signed into iCloud on both Mac and iPhone with the same Apple ID, VibeBuddy Mac publishes new encrypted `Cue` records to the user's private `Cues` zone in `iCloud.com.vibebuddy.app`.
- CloudKit `CKQuerySubscription` triggers a push notification; `VibeBuddyNotificationService` decrypts the title, summary, and optional M4A audio into the shared App Group cache (`group.com.vibebuddy.app`) for instant playback upon tapping the notification.
- Because all sync data lives strictly inside the user's private CloudKit database, no test account credentials are required or applicable.
