import AppKit

public final class AboutSettingsView: SurfaceStack {
    public let bridge: SonoriBridge
    private var expanded = false
    private var about: AboutSettingsSnapshot { bridge.settingsStore.value.settings.about }

    public init(bridge: SonoriBridge) {
        self.bridge = bridge
        super.init(gap: 16)
        observe(bridge.settingsStore) { [weak self] _ in self?.render() }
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

    private func render() {
        let bridge = self.bridge
        let update = about.update
        let auto = toggle("自动检查更新", update.autoCheckEnabled, "sonori.settings.about.autoCheckToggle") {
            bridge.send(.setAutoCheckUpdates($0))
        }
        var views: [NSView] = [row([heading("软件更新", 15), spring(), auto]), divider()]
        views += phaseContent()
        if !update.eligibility.isInAppInstallEligible {
            views += [divider(), row([symbol("lock.shield"), column([
                heading(update.eligibility.statusLabel, 13), detail(update.eligibility.detailExplanation)
            ], gap: 3)])]
        }
        views.append(row(actions() + [spring()]))
        setContent([identity(), card(views, gap: 12, inset: 16), license()])
    }

    private func identity() -> NSView {
        let icon = NSImageView().sized(width: 64, height: 64)
        icon.imageScaling = .scaleProportionallyUpOrDown
        icon.image = NSApplication.shared.applicationIconImage ?? NSImage(systemSymbolName: "bell.badge.fill", accessibilityDescription: nil)
        let channel = label(about.update.channel.title, 12, .medium, color: .secondaryLabelColor)
        channel.setAccessibilityLabel("安装渠道")
        channel.setAccessibilityValue(about.update.channel.title)
        let info = column([
            row([heading(about.appName, 20), detail("版本 \(about.version) (\(about.build)) · \(about.architecture)"), channel]),
            detail(about.tagline), detail("最低系统要求：macOS \(about.minimumSystemVersion)"), detail(about.copyright)
        ], gap: 4)
        let path = label(about.update.bundlePath, lines: 2)
        path.font = .monospacedSystemFont(ofSize: 12, weight: .regular)
        path.isSelectable = true
        return card([row([icon, info], gap: 16), detail("当前程序包路径"), path], inset: 16)
    }

    private func phaseContent() -> [NSView] {
        let bridge = self.bridge
        let status = label(phaseStatusSummary, lines: 0)
        var icon: NSView
        var notes = ""
        var actions: [NSView] = []
        switch about.update.phase {
        case .idle: icon = symbol("clock")
        case .checking, .downloading, .verifying, .installing:
            let progress = NSProgressIndicator().sized(width: 16, height: 16)
            progress.style = .spinning
            progress.controlSize = .small
            progress.startAnimation(nil)
            icon = progress
            if case .verifying(let target) = about.update.phase {
                status.stringValue = "正在校验新版本 \(target) 的 SHA-256 与签名…"
            }
            if case .installing(let target) = about.update.phase {
                status.stringValue = "正在安装 \(target) 并准备重启…"
            }
        case .upToDate(_, let latest):
            status.stringValue = Self.upToDateText(currentVersion: about.version, latestVersion: latest)
            icon = symbol("checkmark.circle.fill", color: .systemGreen)
        case .updateAvailable(_, _, _, let text, _, _, _):
            notes = text
            icon = symbol("arrow.down.circle.fill", color: .controlAccentColor)
        case .readyToInstall(let target, _, let text, _):
            notes = text
            status.stringValue = "版本 \(target) 已通过校验并就绪"
            icon = symbol("checkmark.seal.fill", color: .systemGreen)
        case .failed:
            icon = symbol("exclamationmark.triangle.fill", color: CalmNativeTheme.Surface.caution)
            actions = [button("忽略") { bridge.send(.dismissUpdateError) }]
        }
        status.setAccessibilityLabel("更新状态")
        status.setAccessibilityValue(phaseStatusSummary)
        var content: [NSView] = [row([icon, status, spring()] + actions)]
        if !notes.isEmpty { content.append(textBox(notes, height: 120)) }
        return content
    }

    private func actions() -> [NSView] {
        let bridge = self.bridge
        let checkID = "sonori.settings.about.checkButton"
        let releaseID = "sonori.settings.about.openReleaseButton"
        let eligibility = about.update.eligibility
        switch about.update.phase {
        case .idle, .upToDate:
            return [button("检查更新", checkID, enabled: eligibility.allowsNetworkCheck) { bridge.send(.checkForUpdates) }]
        case .checking, .downloading, .verifying, .installing:
            return [button("检查更新", checkID, enabled: false) { bridge.send(.checkForUpdates) }]
        case .updateAvailable(_, _, _, _, let url, _, _):
            let primary = eligibility.isInAppInstallEligible
                ? button("下载更新", "sonori.settings.about.downloadButton") { bridge.send(.downloadUpdate) }
                : link("前往版本页面", url, releaseID)
            return [primary, button("重新检查") { bridge.send(.checkForUpdates) }]
        case .readyToInstall:
            return [button("安装并重启", "sonori.settings.about.installButton") { bridge.send(.installUpdateAndRelaunch) }]
        case .failed(_, let retryable, _):
            if retryable {
                return [button("重试检查", checkID, enabled: eligibility.allowsNetworkCheck) { bridge.send(.checkForUpdates) }]
            }
            return [link("前往版本页面", about.releasesUrl, releaseID)]
        }
    }

    private func link(_ title: String, _ address: String, _ id: String? = nil) -> ActionButton {
        button(title, id) { if let url = URL(string: address) { NSWorkspace.shared.open(url) } }
    }

    private func textBox(_ text: String, height: CGFloat) -> NSView {
        let field = detail(text)
        field.isSelectable = true
        return scrolling(column([field], inset: 8)).sized(height: height)
    }

    private func license() -> NSView {
        let disclosure = button("查看许可证正文 (\(about.licenseSpdx))") { [weak self] in
            self?.expanded.toggle()
            self?.render()
        }
        disclosure.image = NSImage(systemSymbolName: expanded ? "chevron.down" : "chevron.right", accessibilityDescription: nil)
        disclosure.imagePosition = .imageLeading
        disclosure.isBordered = false
        var views: [NSView] = [
            row([heading("开放源代码与许可", 15), spring(), detail("SPDX: \(about.licenseSpdx)")]),
            row([link("访问 GitHub 仓库", about.repoUrl), link("全部版本说明", about.releasesUrl), spring()]),
            row([disclosure, spring()])
        ]
        if expanded { views.append(textBox(about.licenseText ?? "", height: 140)) }
        return card(views, gap: 12, inset: 16)
    }
}
