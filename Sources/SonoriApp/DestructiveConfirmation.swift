import AppKit

/// Native confirmation before irreversible actions (#132). Uses `NSAlert`, like the
/// existing consent prompts, so menu-bar panels and command menus can present it too.
struct DestructiveConfirmation: Equatable {
    let title: String
    let message: String
    let confirmTitle: String
    static let cancelTitle = "取消"

    static func clearPending(count: Int) -> Self {
        .init(title: "清空 \(count) 条待播回报？", message: "正在播放的不受影响。", confirmTitle: "清空")
    }
    static func removeHook(platform name: String) -> Self {
        .init(title: "移除 \(name) 的 Hook？", message: "之后 \(name) 的新会话不再交给 Sonori 播报；其他设置不动，可随时重新安装。", confirmTitle: "移除")
    }
    static func deleteKey(service: String) -> Self {
        .init(title: "断开\(service)并删除密钥？", message: "将从钥匙串删除\(service)的密钥；之后需要重新输入才能连接。", confirmTitle: "断开并删除")
    }

    /// Returns true only on an explicit click of the destructive button. Return does not
    /// confirm (no default button) and Esc maps to Cancel, per the HIG for destructive alerts.
    @MainActor func confirm() -> Bool {
        let alert = NSAlert()
        alert.alertStyle = .warning
        alert.messageText = title
        alert.informativeText = message
        let destructive = alert.addButton(withTitle: confirmTitle)
        destructive.hasDestructiveAction = true
        destructive.keyEquivalent = ""
        destructive.setAccessibilityIdentifier(AXID.confirmDestructive)
        let cancel = alert.addButton(withTitle: Self.cancelTitle)
        cancel.keyEquivalent = "\u{1b}"
        cancel.setAccessibilityIdentifier(AXID.confirmCancel)
        return alert.runModal() == .alertFirstButtonReturn
    }
}
