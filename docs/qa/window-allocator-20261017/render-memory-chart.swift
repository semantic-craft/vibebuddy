import AppKit
import Charts
import SwiftUI

private struct Reading: Decodable, Identifiable {
    let elapsedMinutes: Double
    let footprintMiB: Double
    var id: Double { elapsedMinutes }
}

private struct MemoryChart: View {
    let readings: [Reading]
    let lifetimePeak: Double
    private let originalBaseline = 39.6 // Original c887 native rows: 93.7 - 54.1, with rounding interval 39.5–39.7.
    var body: some View {
        VStack(alignment: .leading, spacing: 16) {
            Text("Sonori 真实常驻内存 · \(readings.last?.elapsedMinutes ?? 0, specifier: "%.1f") 分钟")
                .font(.system(size: 22, weight: .semibold))
            Chart {
                ForEach(readings) { reading in
                    LineMark(x: .value("分钟", reading.elapsedMinutes), y: .value("MiB", reading.footprintMiB))
                        .foregroundStyle(.blue).lineStyle(StrokeStyle(lineWidth: 2))
                }
                RuleMark(y: .value("原始基线", originalBaseline))
                    .foregroundStyle(.gray).lineStyle(StrokeStyle(lineWidth: 1, dash: [5, 4]))
                    .annotation(position: .top, alignment: .leading) { Text("原候选最初基线约 39.6 MiB").font(.system(size: 12)) }
                RuleMark(y: .value("原始基线 + 50 MiB", originalBaseline + 50))
                    .foregroundStyle(.red).lineStyle(StrokeStyle(lineWidth: 1, dash: [5, 4]))
                    .annotation(position: .top, alignment: .leading) { Text("原始基线 + 50 MiB").font(.system(size: 12)).foregroundStyle(.red) }
            }
            .chartXScale(domain: 0...max(61, readings.last?.elapsedMinutes ?? 0))
            .chartYScale(domain: 0...max(160, lifetimePeak * 1.1))
            .chartXAxisLabel("自独立探针首样本起 / 分钟")
            .chartYAxisLabel("物理占用 / MiB")
            Text("蓝线为内核采样值；初始探针采样与原生初始基线分开记录。内核历史峰值：\(lifetimePeak, specifier: "%.1f") MiB（不表示发生于末点）。")
                .font(.system(size: 12)).foregroundStyle(.secondary)
            Text("固定最初基线判断启动以来增长；暖机与后续滚动窗口另列，不替代原始起点。")
                .font(.system(size: 12)).foregroundStyle(.secondary)
        }
        .padding(24).frame(width: 1000, height: 480).background(.white).environment(\.colorScheme, .light)
    }
}

@main private enum RenderMemoryChart {
    @MainActor static func main() throws {
        let readings = try JSONDecoder().decode([Reading].self, from: Data(contentsOf: URL(fileURLWithPath: CommandLine.arguments[1])))
        let renderer = ImageRenderer(content: MemoryChart(readings: readings, lifetimePeak: Double(CommandLine.arguments[3])!))
        renderer.scale = 2
        guard let image = renderer.cgImage,
              let data = NSBitmapImageRep(cgImage: image).representation(using: .png, properties: [:]) else {
            throw NSError(domain: "MemoryChart", code: 1)
        }
        try data.write(to: URL(fileURLWithPath: CommandLine.arguments[2]))
    }
}
