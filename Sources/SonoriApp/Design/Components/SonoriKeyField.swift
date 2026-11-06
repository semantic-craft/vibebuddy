import SwiftUI

/// A grouped Form draws a titled SecureField as borderless, right-aligned text with no
/// placeholder, so an empty key field looked like a plain label row. This keeps the title
/// on the left and gives the field a visible box plus a prompt that says whether a key is saved.
struct SonoriKeyField: View {
    let title: String
    @Binding var text: String
    var hasSavedKey = false
    /// Overrides the saved/unsaved prompt when the caller cannot tell whether a key exists.
    var prompt: String?
    var onSubmit: () -> Void = {}

    var body: some View {
        LabeledContent(title) {
            SecureField(title, text: $text, prompt: Text(prompt ?? (hasSavedKey ? "已保存，留空保留；输入则替换" : "粘贴 API 密钥")))
                .labelsHidden()
                .textFieldStyle(.roundedBorder)
                .frame(minWidth: Theme.Size.toolbarSearchWidth)
                .onSubmit(onSubmit)
        }
    }
}
