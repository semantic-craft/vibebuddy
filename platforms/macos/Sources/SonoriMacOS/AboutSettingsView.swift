import AppKit
import SwiftUI

public struct AboutSettingsView: View {
    public let bridge: SonoriBridge
    @Environment(\.colorScheme) private var colorScheme

    public init(bridge: SonoriBridge) {
        self.bridge = bridge
    }

    private var about: AboutSettingsSnapshot { bridge.settingsStore.value.settings.about }

    public var body: some View {
        VStack(alignment: .leading, spacing: CalmNativeTheme.Space.lg) {
            identityCard
            updateCard
            openSourceCard
        }
    }

    private var identityCard: some View {
        VStack(alignment: .leading, spacing: CalmNativeTheme.Space.md) {
            HStack(alignment: .top, spacing: CalmNativeTheme.Space.lg) {
                appIconView
                    .frame(width: 64, height: 64)
                    .clipShape(RoundedRectangle(cornerRadius: 14, style: .continuous))
                    .overlay(RoundedRectangle(cornerRadius: 14, style: .continuous).strokeBorder(Color.primary.opacity(0.1), lineWidth: 1))

                VStack(alignment: .leading, spacing: 4) {
                    HStack(alignment: .firstTextBaseline, spacing: 8) {
                        Text(about.appName).font(.system(size: 20, weight: .bold))
                        Text("版本 \(about.version) (\(about.build)) · \(about.architecture)")
                            .font(.system(size: 12, weight: .medium, design: .monospaced)).foregroundStyle(.secondary)
                        channelPill(title: about.update.channel.title)
                    }
                    Text(about.tagline).font(.system(size: 13)).foregroundStyle(.secondary)
                    Text("最低系统要求：macOS \(about.minimumSystemVersion)").font(.system(size: 11)).foregroundStyle(.tertiary)
                    Text(about.copyright).font(.system(size: 11)).foregroundStyle(.tertiary)
                }
            }

            VStack(alignment: .leading, spacing: 2) {
                Text("当前程序包路径").font(.system(size: 12, weight: .medium)).foregroundStyle(.secondary)
                Text(about.update.bundlePath)
                    .font(.system(size: 12, design: .monospaced)).foregroundStyle(.primary)
                    .textSelection(.enabled).lineLimit(2)
            }
        }
        .padding(CalmNativeTheme.Space.lg)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(RoundedRectangle(cornerRadius: CalmNativeTheme.Radius.lg).fill(CalmNativeTheme.Surface.card(colorScheme)))
    }

    private var updateCard: some View {
        VStack(alignment: .leading, spacing: CalmNativeTheme.Space.md) {
            HStack {
                Text("软件更新").font(.system(size: 14, weight: .semibold))
                Spacer()
                Toggle(
                    "自动检查更新",
                    isOn: Binding(get: { about.update.autoCheckEnabled }, set: { bridge.send(.setAutoCheckUpdates($0)) })
                )
                .font(.system(size: 12))
                .accessibilityIdentifier("sonori.settings.about.autoCheckToggle")
            }

            Divider().opacity(CalmNativeTheme.Opacity.border)
            phaseStatusSection

            if !about.update.eligibility.isInAppInstallEligible {
                eligibilityNoticeSection
            }

            actionsSection
        }
        .padding(CalmNativeTheme.Space.lg)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(RoundedRectangle(cornerRadius: CalmNativeTheme.Radius.lg).fill(CalmNativeTheme.Surface.card(colorScheme)))
    }

    private var phaseStatusSummary: String {
        switch about.update.phase {
        case .idle:
            return about.update.lastCheckedSecs.map { "上次检查时间：\(formatCheckedTime(secs: $0))" } ?? "尚未检查更新"
        case .checking:
            return "正在检查更新"
        case .upToDate(_, let latestVersion):
            return Self.upToDateSummary(currentVersion: about.version, latestVersion: latestVersion)
        case .updateAvailable(_, let target, _, _, _, _, _):
            return "发现新版本 \(target)"
        case .downloading(let target):
            return "正在下载新版本 \(target)"
        case .verifying(let target):
            return "正在校验新版本 \(target)"
        case .readyToInstall(let target, _, _, _):
            return "新版本 \(target) 已就绪，准备安装"
        case .installing(let target):
            return "正在安装新版本 \(target)"
        case .failed(let msg, _, _):
            return "更新失败：\(msg)"
        }
    }

    @ViewBuilder
    private var phaseStatusSection: some View {
        phaseStatusContent
            .accessibilityLabel("更新状态")
            .accessibilityValue(phaseStatusSummary)
    }

    @ViewBuilder
    private var phaseStatusContent: some View {
        switch about.update.phase {
        case .idle:
            HStack(spacing: 8) {
                Image(systemName: "clock").foregroundStyle(.secondary)
                    .accessibilityHidden(true)
                let text = about.update.lastCheckedSecs.map { "上次检查：\(formatCheckedTime(secs: $0))" } ?? "尚未检查更新"
                Text(text).font(.system(size: 12)).foregroundStyle(.secondary)
            }
        case .checking:
            HStack(spacing: 8) {
                ProgressView().controlSize(.small)
                Text("正在检查更新…").font(.system(size: 12))
            }
        case .upToDate(_, let latestVersion):
            HStack(spacing: 8) {
                Image(systemName: "checkmark.circle.fill").foregroundStyle(.green)
                    .accessibilityHidden(true)
                Text(Self.upToDateText(currentVersion: about.version, latestVersion: latestVersion))
                    .font(.system(size: 12, weight: .medium))
            }
        case .updateAvailable(_, let target, _, let notes, _, _, _):
            VStack(alignment: .leading, spacing: 6) {
                HStack(spacing: 8) {
                    Image(systemName: "arrow.down.circle.fill").foregroundStyle(Color.accentColor)
                        .accessibilityHidden(true)
                    Text("发现新版本 \(target)").font(.system(size: 12, weight: .semibold))
                }
                if !notes.isEmpty { releaseNotesBox(notes: notes) }
            }
        case .downloading(let target):
            HStack(spacing: 8) {
                ProgressView().controlSize(.small)
                Text("正在下载 \(target)…").font(.system(size: 12))
            }
        case .verifying(let target):
            HStack(spacing: 8) {
                ProgressView().controlSize(.small)
                Text("正在校验新版本 \(target) 的 SHA-256 与签名…").font(.system(size: 12))
            }
        case .readyToInstall(let target, _, let notes, _):
            VStack(alignment: .leading, spacing: 6) {
                HStack(spacing: 8) {
                    Image(systemName: "checkmark.seal.fill").foregroundStyle(.green)
                        .accessibilityHidden(true)
                    Text("版本 \(target) 已通过校验并就绪").font(.system(size: 12, weight: .semibold))
                }
                if !notes.isEmpty { releaseNotesBox(notes: notes) }
            }
        case .installing(let target):
            HStack(spacing: 8) {
                ProgressView().controlSize(.small)
                Text("正在安装 \(target) 并准备重启…").font(.system(size: 12))
            }
        case .failed(let msg, _, _):
            HStack(alignment: .top, spacing: 8) {
                Image(systemName: "exclamationmark.triangle.fill")
                    .foregroundStyle(CalmNativeTheme.Surface.caution(colorScheme))
                    .accessibilityHidden(true)
                VStack(alignment: .leading, spacing: 2) {
                    Text("更新未能完成").font(.system(size: 12, weight: .semibold))
                    Text(msg).font(.system(size: 12)).foregroundStyle(.secondary)
                }
                Spacer()
                Button("忽略") { bridge.send(.dismissUpdateError) }.controlSize(.regular)
            }
        }
    }

    private func releaseNotesBox(notes: String) -> some View {
        ScrollView {
            Text(notes).font(.system(size: 12)).foregroundStyle(.secondary)
                .textSelection(.enabled).frame(maxWidth: .infinity, alignment: .leading).padding(8)
        }
        .frame(maxHeight: 120)
        .background(RoundedRectangle(cornerRadius: 6, style: .continuous).fill(Color.primary.opacity(0.04)))
    }

    private var eligibilityNoticeSection: some View {
        VStack(alignment: .leading, spacing: CalmNativeTheme.Space.sm) {
            Divider().opacity(CalmNativeTheme.Opacity.border)
            HStack(alignment: .top, spacing: 8) {
                Image(systemName: "lock.shield").foregroundStyle(.secondary)
                    .accessibilityHidden(true)
                VStack(alignment: .leading, spacing: 2) {
                    Text(about.update.eligibility.statusLabel).font(.system(size: 12, weight: .medium))
                    Text(about.update.eligibility.detailExplanation).font(.system(size: 12)).foregroundStyle(.secondary)
                }
            }
        }
    }

    @ViewBuilder
    private var actionsSection: some View {
        HStack(spacing: 10) {
            switch about.update.phase {
            case .idle, .upToDate:
                Button("检查更新") { bridge.send(.checkForUpdates) }
                    .disabled(!about.update.eligibility.allowsNetworkCheck)
                    .accessibilityIdentifier("sonori.settings.about.checkButton")
            case .checking, .downloading, .verifying, .installing:
                Button("检查更新") {}.disabled(true)
                    .accessibilityIdentifier("sonori.settings.about.checkButton")
            case .updateAvailable(_, _, _, _, let releaseUrl, _, _):
                if about.update.eligibility.isInAppInstallEligible {
                    Button("下载更新") { bridge.send(.downloadUpdate) }
                        .accessibilityIdentifier("sonori.settings.about.downloadButton")
                } else {
                    Button("前往版本页面") {
                        if let url = URL(string: releaseUrl) { NSWorkspace.shared.open(url) }
                    }
                    .accessibilityIdentifier("sonori.settings.about.openReleaseButton")
                }
                Button("重新检查") { bridge.send(.checkForUpdates) }
            case .readyToInstall:
                Button("安装并重启") { bridge.send(.installUpdateAndRelaunch) }
                    .accessibilityIdentifier("sonori.settings.about.installButton")
            case .failed(_, let retryable, _):
                if retryable {
                    Button("重试检查") { bridge.send(.checkForUpdates) }
                        .disabled(!about.update.eligibility.allowsNetworkCheck)
                        .accessibilityIdentifier("sonori.settings.about.checkButton")
                } else {
                    Button("前往版本页面") {
                        if let url = URL(string: about.releasesUrl) { NSWorkspace.shared.open(url) }
                    }
                    .accessibilityIdentifier("sonori.settings.about.openReleaseButton")
                }
            }
        }
    }

    private var openSourceCard: some View {
        VStack(alignment: .leading, spacing: CalmNativeTheme.Space.md) {
            HStack {
                Text("开放源代码与许可").font(.system(size: 14, weight: .semibold))
                Spacer()
                Text("SPDX: \(about.licenseSpdx)").font(.system(size: 11, weight: .medium, design: .monospaced)).foregroundStyle(.secondary)
            }

            HStack(spacing: 12) {
                Button("访问 GitHub 仓库") {
                    if let url = URL(string: about.repoUrl) { NSWorkspace.shared.open(url) }
                }
                .controlSize(.regular)

                Button("全部版本说明") {
                    if let url = URL(string: about.releasesUrl) { NSWorkspace.shared.open(url) }
                }
                .controlSize(.regular)
            }

            DisclosureGroup("查看许可证正文 (\(about.licenseSpdx))") {
                ScrollView {
                    Text(about.licenseText ?? "").font(.system(size: 12, design: .monospaced))
                        .foregroundStyle(.secondary).textSelection(.enabled).frame(maxWidth: .infinity, alignment: .leading).padding(8)
                }
                .frame(maxHeight: 140)
                .background(RoundedRectangle(cornerRadius: 6, style: .continuous).fill(Color.primary.opacity(0.04)))
            }
            .font(.system(size: 12))
        }
        .padding(CalmNativeTheme.Space.lg)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(RoundedRectangle(cornerRadius: CalmNativeTheme.Radius.lg).fill(CalmNativeTheme.Surface.card(colorScheme)))
    }

    private var appIconView: some View {
        let appIcon = NSApplication.shared.applicationIconImage
        return Group {
            if let appIcon, appIcon.isValid {
                Image(nsImage: appIcon).resizable().interpolation(.high)
            } else {
                ZStack {
                    Color.accentColor.opacity(0.15)
                    Image(systemName: "bell.badge.fill").font(.system(size: 32)).foregroundStyle(Color.accentColor)
                        .accessibilityHidden(true)
                }
            }
        }
    }

    private func channelPill(title: String) -> some View {
        Text(title)
            .font(.system(size: 11, weight: .semibold))
            .padding(.horizontal, 6)
            .padding(.vertical, 2)
            .background(Capsule().fill(Color.primary.opacity(0.08)))
            .foregroundStyle(.secondary)
            .accessibilityLabel("安装渠道")
            .accessibilityValue(title)
    }

    private static let checkedTimeFormatter: DateFormatter = {
        let formatter = DateFormatter()
        formatter.dateStyle = .short
        formatter.timeStyle = .short
        return formatter
    }()

    static func upToDateSummary(currentVersion: String, latestVersion _: String) -> String {
        "已是最新版本 \(currentVersion)"
    }

    static func upToDateText(currentVersion: String, latestVersion _: String) -> String {
        "VibeBuddy 已是最新版本 (\(currentVersion))"
    }

    private func formatCheckedTime(secs: Int64) -> String {
        let date = Date(timeIntervalSince1970: TimeInterval(secs))
        return Self.checkedTimeFormatter.string(from: date)
    }
}
