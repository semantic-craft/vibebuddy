import SwiftUI

struct AutoReceiveToggle: View {
    @Binding var isOn: Bool
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    var body: some View {
        Toggle(isOn: Binding(get: { isOn }, set: { enabled in
            withAnimation(Theme.Motion.or(Theme.Motion.normal, reduce: reduceMotion)) { isOn = enabled }
        })) {
            SonoriRow { Text("新会话自动接收"); Spacer() }
        }
        .toggleStyle(.checkbox).controlSize(.regular).font(Theme.Font.body).hitArea()
        .accessibilityIdentifier(AXID.autoReceiveToggle)
        .accessibilityLabel("新会话自动接收")
        .accessibilityValue(isOn ? "已开启" : "已关闭")
    }
}
