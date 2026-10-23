import SonoriCore
import SonoriAudio

/// 「这条回报会这样播」 (#264): one fixed report, shown the way the current persona × content
/// style would word and shape it. The texts are hand-written examples of the two rules working
/// together, not model output; the card says so. Reading the original shows the report itself.
enum ComboSample {
    /// The agent's own final message, as a hook would deliver it.
    static let report = "登录页的时区 bug 已修好，三个相关测试通过；README 的安装命令也换成了新脚本。CI 上还有一个 e2e 用例偶发超时，原因没找到。要我继续查超时，还是先合并？"

    struct Rendering {
        let text: String
        /// nil when the original is read: no rewrite, no ceiling.
        let limit: Int?
        /// True when the persona has no hand-written wording here and the standard one stands in.
        let standardWording: Bool
        var count: Int { text.count }
    }

    /// `persona` nil is the standard editor; `shape` nil reads the original.
    static func render(persona: String?, shape: ContentStyle?, language: ReadingLanguage = .original) -> Rendering {
        guard let shape else { return Rendering(text: report, limit: nil, standardWording: false) }
        let known = persona.flatMap { texts[$0] }
        let wording = known ?? texts[""]!
        let text: String = switch shape {
        case .concise, .custom: wording.concise
        case .detailed: wording.detailed
        case .action: wording.action
        }
        return Rendering(text: text, limit: shape.cjkLimit(for: language), standardWording: persona != nil && known == nil)
    }

    private struct Wording { let concise: String; let detailed: String; let action: String }
    private static let texts: [String: Wording] = [
        "": Wording(
            concise: "登录页时区问题已修复，三个相关测试通过，README 安装命令同步更新。CI 还有一个 e2e 用例偶发超时，原因未查明。需要你决定先合并还是继续查。",
            detailed: "本轮修复了登录页的时区问题，改动后三个相关测试全部通过；顺带把 README 的安装命令换成了新脚本。CI 上还有一个端到端用例偶发超时，重跑能过，但原因没有找到，暂未处理。待你决定：先合并已完成的修复，还是继续排查超时再合。",
            action: "请决定是先合并时区修复，还是等超时问题查清。刚完成：登录页时区 bug 修好，三个测试通过，README 安装命令已更新。待处理一件：CI 的 e2e 用例偶发超时，原因未明。"),
        "serious": Wording(
            concise: "登录页时区问题已修复，相关测试三项通过，README 安装命令已更新。CI 中一个端到端用例偶发超时，原因尚未查明。请决定先行合并或继续排查。",
            detailed: "本轮工作修复了登录页的时区问题，三项相关测试全部通过，README 中的安装命令已替换为新脚本。CI 中仍有一个端到端用例偶发超时，重跑可通过，原因尚未查明，暂未处理。当前待决事项一项：先合并已完成的修复，或继续排查超时后再合并。",
            action: "请决定先合并时区修复，或待超时问题查明后再合并。已完成：登录页时区问题修复，三项测试通过，README 安装命令更新。待处理：CI 端到端用例偶发超时，原因未明。"),
        "sajiao": Wording(
            concise: "登录页的时区 bug 修好了呀～三个测试都过了，README 也顺手改好了，快夸夸我嘛。CI 还有一个 e2e 偶发超时没找到原因……要先合并还是我接着查呀？",
            detailed: "时区的 bug 我修好了哦～登录页那三个相关测试全都过了，README 的安装命令也换成新脚本了，是不是很厉害嘛。不过 CI 上有一个 e2e 用例偶发超时，重跑能过，可是原因我还没找到，先没动它。你来定嘛：先把修好的合并进去，还是等我把超时查清楚再合呀？",
            action: "你先定一下嘛：是先合并时区修复，还是等我查完超时呀？刚做完的：登录页时区 bug 修好了，三个测试过啦，README 也改好了。还剩一件：CI 的 e2e 用例偶发超时，原因还没找到……不是我的错嘛。"),
        "coquettish": Wording(
            concise: "登录页的时区 bug 修好啦，三个测试都通过，README 安装命令也换成新脚本了。CI 还有一个 e2e 用例偶发超时，原因暂时没找到。先合并还是继续查，看你哦。",
            detailed: "这轮把登录页的时区问题修好啦，三个相关测试全部通过，README 的安装命令也顺手换成了新脚本。CI 上还有一个端到端用例会偶发超时，重跑能过，但原因还没找到，先放着没动。接下来看你：先合并修好的部分，还是等超时查清再一起合。",
            action: "先请你拿个主意：合并时区修复，还是等超时查清。刚完成的：登录页时区 bug 修好，三个测试通过，README 安装命令更新啦。还剩一件：CI 的 e2e 用例偶发超时，原因没找到。"),
        "sultry": Wording(
            concise: "嗯……登录页的时区 bug，修好了。三个测试都过了，README 也顺手改了。CI 上还有一个 e2e 用例偶发超时，原因没找到。先合并，还是慢慢查……你说。",
            detailed: "时区那个问题……我修好了。登录页的三个相关测试都通过了，README 的安装命令也换成了新脚本。CI 上呢，还有一个端到端用例偶发超时，重跑能过，原因却没找到，就先放着了。接下来……你来定：先合并修好的，还是等我把超时也理清，再一起合。",
            action: "你来定……先合并时区修复，还是等超时查清。刚做完的：登录页时区 bug 修好了，三个测试通过，README 也改了。还有一件：CI 的 e2e 用例偶发超时，原因……还没找到。"),
        "huola": Wording(
            concise: "亲爱的，登录页的时区 bug 收拾干净了，三个测试全过，README 也顺手改了。CI 上还有个 e2e 偶发超时没查出来。先合并还是接着查，你一句话。",
            detailed: "宝贝，这轮干了三件事：登录页的时区 bug 修好，三个相关测试全过；README 的安装命令换成了新脚本。不痛快的只有一个：CI 上有个端到端用例偶发超时，重跑能过，原因没揪出来，先晾着。你拿主意，先合并修好的，还是等我把超时也办了再合。",
            action: "亲爱的，先拍板：合并时区修复，还是等超时查清。刚干完的：登录页时区 bug 修好，三个测试全过，README 改好了。剩一件：CI 的 e2e 用例偶发超时，原因没找到，别催。"),
    ]

    private static func languageName(_ language: VoiceLanguage?) -> String {
        switch language { case .chinese: "中文"; case .english: "英文"; case .japanese: "日文"; case .korean: "韩语"; case nil: "这个语言的" }
    }
    /// The direction the vendor receives for this speaker, in the shape it actually sends, or
    /// why it receives none.
    static func instructionLine(resolution: PersonaResolution, voice: VoiceProfile) -> String {
        let capability = DeliveryCapability.of(voice: voice)
        guard capability == .instructions else {
            return capability == .prosodyOnly ? "不发语音指令：\(LineupCatalog.providerName(voice.provider)) 只调语速和音高。" : "不发语音指令：\(LineupCatalog.providerName(voice.provider)) 这个音色不接受。"
        }
        guard let persona = resolution.delivery.persona else {
            return voice.delivery == DeliveryPreset.naturalID ? "不发语音指令：演绎「自然」按音色本来的样子念。"
                : "不发语音指令：当前人设和演绎没有\(languageName(resolution.language))声线指令。"
        }
        let sent = voice.provider == VoiceProvider.doubao.rawValue ? persona.cue : persona.speaker
        return "语音指令原文：\(sent)"
    }
}
