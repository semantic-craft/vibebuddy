import SwiftUI
import UserNotifications

struct SettingsView: View {
    @Bindable var store: BroadcastStore
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        NavigationStack {
            Form {
                iCloudSection
                notificationsSection
                playbackSection
                demoModeSection
                aboutSection
            }
            .navigationTitle("Settings")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .topBarTrailing) {
                    Button("Done") {
                        store.isShowingSettings = false
                        dismiss()
                    }
                    .accessibilityLabel("Close Settings")
                    .accessibilityIdentifier("settings_done_button")
                }
            }
        }
    }

    private var iCloudSection: some View {
        Section {
            HStack {
                Label("Status", systemImage: store.syncAvailability.isSynced ? "icloud.fill" : "icloud")
                Spacer()
                Text(store.syncAvailability.shortLabel)
                    .foregroundStyle(store.syncAvailability.isSynced ? .green : .secondary)
                    .font(.subheadline)
            }

            HStack {
                Text("Container")
                Spacer()
                Text(BroadcastWireConstants.containerIdentifier)
                    .font(.caption.monospaced())
                    .foregroundStyle(.secondary)
            }

            if let synced = store.lastSyncedAt {
                HStack {
                    Text("Last Synced")
                    Spacer()
                    Text(synced.formatted(date: .omitted, time: .shortened))
                        .foregroundStyle(.secondary)
                }
            }

            Button {
                Task { await store.refresh() }
            } label: {
                HStack {
                    Label("Sync iCloud Now", systemImage: "arrow.triangle.2.circlepath")
                    Spacer()
                    if store.isSyncing {
                        ProgressView()
                            .controlSize(.small)
                    }
                }
            }
            .disabled(store.isSyncing)
            .accessibilityLabel("Sync broadcasts from iCloud now")
            .accessibilityIdentifier("settings_sync_now_button")
        } header: {
            Text("iCloud Private Sync")
        } footer: {
            Text("Broadcasts from VibeBuddy Mac sync through your private iCloud database with end-to-end encrypted titles and voice clips. Use the same Apple ID on Mac and iPhone.")
        }
    }

    private var notificationsSection: some View {
        Section {
            HStack {
                Label("Alerts", systemImage: "bell.badge")
                Spacer()
                Text(notificationStatusLabel)
                    .foregroundStyle(.secondary)
            }

            Button {
                Task { await store.requestNotificationAuthorization() }
            } label: {
                Label("Enable Broadcast Notifications", systemImage: "bell.and.waves.left.and.right")
            }
            .accessibilityLabel("Enable Broadcast Notifications")
            .accessibilityIdentifier("settings_enable_notifications_button")
        } header: {
            Text("Notifications")
        } footer: {
            Text("Attention briefings use Time-Sensitive delivery so urgent agent pauses reach you promptly without silent background polling.")
        }
    }

    private var playbackSection: some View {
        Section {
            Toggle("Auto-Play Unplayed Queue", isOn: $store.autoPlayQueue)
                .accessibilityLabel("Auto-Play Unplayed Queue")
                .accessibilityIdentifier("settings_autoplay_toggle")

            Picker(
                "Playback Speed",
                selection: Binding(
                    get: { store.player.playbackSpeed },
                    set: { store.setPlaybackSpeed($0) }
                )
            ) {
                ForEach(PlaybackSpeed.allCases) { speed in
                    Text(speed.label).tag(speed)
                }
            }
            .accessibilityLabel("Default playback speed")
            .accessibilityIdentifier("settings_speed_picker")
        } header: {
            Text("Audio & Lock Screen")
        } footer: {
            Text("Audio plays through AVAudioSession spoken-audio mode with Lock Screen and headphone controls for play, pause, skip, and speed.")
        }
    }

    private var demoModeSection: some View {
        Section {
            Toggle("Demo Mode", isOn: $store.isDemoMode)
                .accessibilityLabel("Toggle offline Demo Mode")
                .accessibilityIdentifier("settings_demo_mode_toggle")

            if store.isDemoMode {
                Button {
                    store.resetDemoPlayedState()
                } label: {
                    Label("Mark All Demo Briefings Unplayed", systemImage: "arrow.counterclockwise")
                }
                .accessibilityLabel("Reset demo briefings to unplayed")
                .accessibilityIdentifier("settings_reset_demo_button")
            }
        } header: {
            Text("Offline Demo Mode")
        } footer: {
            Text("Explore 3 bundled M4A briefings without a Mac or iCloud sign-in. Tap Play Queue and lock your screen to verify background audio controls.")
        }
    }

    private var aboutSection: some View {
        Section {
            HStack {
                Text("Version")
                Spacer()
                Text("\(appVersionString) (\(appBuildString))")
                    .foregroundStyle(.secondary)
            }

            HStack {
                Text("Privacy")
                Spacer()
                Text("Private iCloud Only · Zero Tracking")
                    .font(.caption)
                    .foregroundStyle(.secondary)
            }
        } header: {
            Text("About VibeBuddy")
        } footer: {
            Text("VibeBuddy 2.0 is a focused voice broadcast companion. It requires no camera, microphone, local network scanning, or third-party servers.")
        }
    }

    private var notificationStatusLabel: String {
        switch store.notificationAuthorization {
        case .authorized: return "Enabled"
        case .provisional: return "Provisional"
        case .ephemeral: return "Ephemeral"
        case .denied: return "Denied"
        case .notDetermined: return "Not Requested"
        @unknown default: return "Unknown"
        }
    }

    private var appVersionString: String {
        Bundle.main.infoDictionary?["CFBundleShortVersionString"] as? String ?? "2.0.0"
    }

    private var appBuildString: String {
        Bundle.main.infoDictionary?["CFBundleVersion"] as? String ?? "75"
    }
}
