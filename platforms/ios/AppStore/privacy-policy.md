# Privacy Policy — VibeBuddy

**Effective Date:** December 7, 2026  
**Bundle Identifier:** `com.vibebuddy.app`

## Summary
VibeBuddy is designed with strict data minimization. We do not operate backend servers, we do not create user accounts, we do not collect analytics or telemetry, and we never sell or share your data.

## Data Storage & Sync
- **Private iCloud Database Only**: When you use VibeBuddy with VibeBuddy for Mac under the same Apple ID, voice briefing summaries and short compressed audio clips are stored exclusively in your private Apple iCloud CloudKit container (`iCloud.com.vibebuddy.app`).
- **Encrypted Fields**: Briefing titles, summaries, highlights, spoken scripts, and audio payloads are written using CloudKit encrypted fields (`encryptedValues`). The developer cannot read, access, or recover data in your private iCloud database.
- **Local App Group Cache**: The notification service extension temporarily caches incoming decrypted briefings and audio clips inside the on-device App Group container (`group.com.vibebuddy.app`) for offline playback, automatically capped to the most recent 20 briefings.
- **Offline Demo Mode**: Demo Mode uses 3 static audio files bundled inside the application and makes zero network requests.

## Permissions
- **Notifications (Optional)**: Used solely to alert you when a new briefing arrives from your own Mac via CloudKit push notifications.
- **No Sensitive Hardware Access**: VibeBuddy does not request access to your camera, microphone, contacts, location, photos, Bluetooth peripherals, or local network.

## Third-Party SDKs & Tracking
VibeBuddy uses only Apple system frameworks (`SwiftUI`, `AVFoundation`, `MediaPlayer`, `CloudKit`, `UserNotifications`). It contains zero third-party analytics, advertising, or tracking SDKs.

## Data Deletion
You can clear local cached data at any time by deleting the app from your device, and you can manage or delete your private iCloud container data in **iOS Settings > Apple Account > iCloud > Manage Storage**.

## Contact
For privacy questions or support, please open an issue at:  
https://github.com/semantic-craft/vibebuddy/issues
