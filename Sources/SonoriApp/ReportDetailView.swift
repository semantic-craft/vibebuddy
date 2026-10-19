import SwiftUI
import SonoriCore

/// Presentation only: mutations remain the history host's existing actions.
struct ReportDetailView: View {
    let report: Report
    let speakerName: String
    let playbackLabel: String
    @Binding var comparesOriginal: Bool
    let markRead: () -> Void
    let replay: () -> Void
    let editVoice: () -> Void
    @State private var originalExpanded = false
    @State private var processingExpanded = false

    private var generated: (title: String, text: String)? {
        if let result = report.processed, !result.text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
            return (result.settings.summary ? "生成摘要" : "全文译文", result.text)
        }
        if let summary = report.summary, !summary.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
            return ("摘要", summary)
        }
        return nil
    }

    var body: some View {
        GeometryReader { geometry in
            ScrollView {
                VStack(alignment: .leading, spacing: Theme.Space.xl) {
                    header
                    notices
                    if let generated {
                        if comparesOriginal {
                            if geometry.size.width >= Theme.Size.historyCompareMin {
                                HStack(alignment: .top, spacing: Theme.Space.xxl) {
                                    generatedContent(generated)
                                        .frame(maxWidth: .infinity, alignment: .topLeading)
                                    originalContent
                                        .frame(maxWidth: .infinity, alignment: .topLeading)
                                }
                            } else {
                                generatedContent(generated)
                                Divider()
                                originalContent
                            }
                        } else {
                            generatedContent(generated)
                            SonoriDisclosure("查看原文", isExpanded: $originalExpanded) {
                                originalText.padding(.top, Theme.Space.md)
                            }
                            .accessibilityIdentifier(AXID.history("originalDisclosure"))
                        }
                    } else {
                        originalContent
                    }
                    Divider()
                    SonoriDisclosure("处理记录", isExpanded: $processingExpanded) {
                        processingRecord.padding(.top, Theme.Space.md)
                    }
                    .accessibilityIdentifier(AXID.history("processingDisclosure"))
                }
                .padding(Theme.Space.xxl)
                .frame(maxWidth: comparesOriginal ? .infinity : Theme.Size.readingWidth, alignment: .leading)
                .frame(maxWidth: .infinity, alignment: .leading)
            }
        }
        .background(Theme.Surface.canvas)
        .background(HistoryPreviewCapture(reportID: report.nativeID, comparesOriginal: comparesOriginal))
        .accessibilityIdentifier(AXID.history("detail"))
        .onChange(of: generated != nil) { _, available in
            if !available { comparesOriginal = false }
        }
    }

    private var header: some View {
        VStack(alignment: .leading, spacing: Theme.Space.md) {
            Text("\(speakerName) · \(PlatformInfo.info(for: report.agent.source).name)")
                .foregroundStyle(.secondary)
            Text(report.title).font(Theme.Font.title).textSelection(.enabled)
                .accessibilityIdentifier(AXID.history("detailTitle"))
            Text("\(report.isRead ? "已读" : "未读") · \(playbackLabel)")
                .foregroundStyle(.secondary)
                .accessibilityIdentifier(AXID.history("detailState"))
            ViewThatFits(in: .horizontal) {
                HStack(spacing: Theme.Space.sm) {
                    reportActions
                    Spacer(minLength: Theme.Space.sm)
                    comparisonControl
                }
                VStack(alignment: .leading, spacing: Theme.Space.sm) {
                    HStack(spacing: Theme.Space.sm) { reportActions }
                    comparisonControl
                }
            }
        }
    }

    @ViewBuilder private var reportActions: some View {
        Button(report.isRead ? "标为未读" : "标为已读", action: markRead)
            .accessibilityIdentifier(AXID.history("markRead"))
        Button(report.playback == .played ? "再次朗读" : "朗读回报", action: replay)
            .accessibilityIdentifier(AXID.history("replay"))
    }

    @ViewBuilder private var comparisonControl: some View {
        if generated != nil {
            Toggle("对照原文", isOn: $comparesOriginal).toggleStyle(.button)
                .help("同时显示生成内容与完整原文；关闭后返回阅读视图。")
                .accessibilityIdentifier(AXID.history("compareOriginal"))
        }
    }

    @ViewBuilder private var notices: some View {
        if let failure = report.failure {
            Label(failure, systemImage: "exclamationmark.triangle").foregroundStyle(.red)
                .textSelection(.enabled).accessibilityIdentifier(AXID.history("playbackFailure"))
        }
        if let failure = report.textFailure {
            Label(failure, systemImage: "exclamationmark.triangle").foregroundStyle(.orange)
                .textSelection(.enabled).accessibilityIdentifier(AXID.history("textFailure"))
        }
        if let fallback = report.voiceFallback {
            Label(fallback, systemImage: "info.circle").foregroundStyle(.orange)
                .textSelection(.enabled).accessibilityIdentifier(AXID.history("voiceFallback"))
        }
        if let voice = report.actualVoice {
            Text("最近使用声音：\(LineupCatalog.providerName(voice.provider)) · \(LineupCatalog.voiceName(voice)) · \(LineupCatalog.languageLabel(voice.language))")
                .foregroundStyle(.secondary).textSelection(.enabled)
                .accessibilityIdentifier(AXID.history("actualVoice"))
        }
    }

    private func generatedContent(_ content: (title: String, text: String)) -> some View {
        VStack(alignment: .leading, spacing: Theme.Space.md) {
            Text(content.title).font(Theme.Font.headline)
            Text(content.text).textSelection(.enabled).lineSpacing(Theme.Space.xs)
                .accessibilityIdentifier(AXID.history("generatedText"))
            Text("模型生成内容，请与原文对照。")
                .font(Theme.Font.meta).foregroundStyle(.secondary)
        }
        .frame(maxWidth: .infinity, alignment: .leading)
    }

    private var originalContent: some View {
        VStack(alignment: .leading, spacing: Theme.Space.md) {
            Text("原文").font(Theme.Font.headline)
            originalText
        }
        .frame(maxWidth: .infinity, alignment: .leading)
    }

    private var originalText: some View {
        Text(report.text).textSelection(.enabled).lineSpacing(Theme.Space.xs)
            .frame(maxWidth: .infinity, alignment: .leading)
            .accessibilityIdentifier(AXID.history("originalText"))
    }

    private var processingRecord: some View {
        VStack(alignment: .leading, spacing: Theme.Space.md) {
            Text("来源时间：\(report.occurredAt == Date(timeIntervalSince1970: 0) ? "未提供" : report.occurredAt.formatted())")
            Text("接收时间：\(report.receivedAt.formatted())")
            if let result = report.processed {
                Text("生成记录：\(result.settings.language.label) · \(result.model) · \(result.createdAt.formatted())")
            }
            Button("声音设置", action: editVoice)
                .accessibilityIdentifier(AXID.history("editVoice"))
        }
        .foregroundStyle(.secondary).textSelection(.enabled)
        .frame(maxWidth: .infinity, alignment: .leading)
    }
}
