import Foundation

public enum InstallChannel: String, Codable, Equatable, Sendable {
    case developerIdRelease
    case localDevelopment
    case adHocOrPreview
    case isolatedQa

    public var title: String {
        switch self {
        case .developerIdRelease: return "Developer ID 公证发行版"
        case .localDevelopment: return "Apple Development 本地开发构建"
        case .adHocOrPreview: return "未安装预览构建"
        case .isolatedQa: return "隔离验收实例"
        }
    }
}

public enum InstallEligibilitySnapshot: Codable, Equatable, Sendable {
    case eligible(channel: InstallChannel, installPath: String)
    case ineligibleIsolatedQa
    case ineligibleUninstalledLocation(currentPath: String)
    case ineligibleDualDailyInstall(currentPath: String, conflictingPath: String)
    case ineligibleLocalDevelopmentSignature(installPath: String)
    case ineligibleAdHocSignature(installPath: String)
    case ineligibleReadOnlyVolume(installPath: String)

    private enum CodingKeys: String, CodingKey {
        case status, channel, installPath, currentPath, conflictingPath
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        let status = try c.decode(String.self, forKey: .status)
        switch status {
        case "eligible":
            let ch = try c.decode(InstallChannel.self, forKey: .channel)
            let p = try c.decode(String.self, forKey: .installPath)
            self = .eligible(channel: ch, installPath: p)
        case "ineligibleIsolatedQa":
            self = .ineligibleIsolatedQa
        case "ineligibleUninstalledLocation":
            self = .ineligibleUninstalledLocation(currentPath: try c.decode(String.self, forKey: .currentPath))
        case "ineligibleDualDailyInstall":
            self = .ineligibleDualDailyInstall(
                currentPath: try c.decode(String.self, forKey: .currentPath),
                conflictingPath: try c.decode(String.self, forKey: .conflictingPath)
            )
        case "ineligibleLocalDevelopmentSignature":
            self = .ineligibleLocalDevelopmentSignature(installPath: try c.decode(String.self, forKey: .installPath))
        case "ineligibleAdHocSignature":
            self = .ineligibleAdHocSignature(installPath: try c.decode(String.self, forKey: .installPath))
        case "ineligibleReadOnlyVolume":
            self = .ineligibleReadOnlyVolume(installPath: try c.decode(String.self, forKey: .installPath))
        default:
            throw DecodingError.dataCorruptedError(
                forKey: .status,
                in: c,
                debugDescription: "Unknown InstallEligibility status: \(status)"
            )
        }
    }

    public func encode(to encoder: Encoder) throws {
        var c = encoder.container(keyedBy: CodingKeys.self)
        switch self {
        case .eligible(let ch, let p):
            try c.encode("eligible", forKey: .status)
            try c.encode(ch, forKey: .channel)
            try c.encode(p, forKey: .installPath)
        case .ineligibleIsolatedQa:
            try c.encode("ineligibleIsolatedQa", forKey: .status)
        case .ineligibleUninstalledLocation(let p):
            try c.encode("ineligibleUninstalledLocation", forKey: .status)
            try c.encode(p, forKey: .currentPath)
        case .ineligibleDualDailyInstall(let curr, let conf):
            try c.encode("ineligibleDualDailyInstall", forKey: .status)
            try c.encode(curr, forKey: .currentPath)
            try c.encode(conf, forKey: .conflictingPath)
        case .ineligibleLocalDevelopmentSignature(let p):
            try c.encode("ineligibleLocalDevelopmentSignature", forKey: .status)
            try c.encode(p, forKey: .installPath)
        case .ineligibleAdHocSignature(let p):
            try c.encode("ineligibleAdHocSignature", forKey: .status)
            try c.encode(p, forKey: .installPath)
        case .ineligibleReadOnlyVolume(let p):
            try c.encode("ineligibleReadOnlyVolume", forKey: .status)
            try c.encode(p, forKey: .installPath)
        }
    }

    public var isEligible: Bool {
        if case .eligible = self { return true }
        return false
    }

    public var isInAppInstallEligible: Bool { isEligible }

    public var allowsNetworkCheck: Bool {
        if case .ineligibleIsolatedQa = self { return false }
        return true
    }

    public var statusLabel: String {
        switch self {
        case .eligible: return "支持应用内更新"
        case .ineligibleIsolatedQa: return "隔离验收模式"
        case .ineligibleUninstalledLocation: return "未安装在标准位置"
        case .ineligibleDualDailyInstall: return "存在冲突的日常安装"
        case .ineligibleLocalDevelopmentSignature: return "本地开发签名"
        case .ineligibleAdHocSignature: return "非公证发行签名"
        case .ineligibleReadOnlyVolume: return "当前安装目录只读或无写入权限"
        }
    }

    public var detailExplanation: String {
        switch self {
        case .eligible(_, let path):
            return "当前安装位于 \(path)，具备应用内自动替换与钥匙串静默继承资格。"
        case .ineligibleIsolatedQa:
            return "当前正在隔离验收实例中运行，已禁用所有自动联网与应用内原地替换。"
        case .ineligibleUninstalledLocation(let path):
            return "当前正在临时或预览路径运行（\(path)）。原地自动替换仅允许安装在 /Applications 或 ~/Applications 下的发行版本。"
        case .ineligibleDualDailyInstall(let curr, let conf):
            return "检测到多处日常安装：当前运行于 \(curr)，但同时存在 \(conf)。为防止 LaunchServices 注册紊乱，请先清理多余副本。"
        case .ineligibleLocalDevelopmentSignature(let path):
            return "当前安装（\(path)）为 Apple Development 本地开发签名。若直接替换为 Developer ID 发行版，macOS 安全子系统会使钥匙串访问权限失效并频繁弹窗。请使用 build-app.sh 或手动重装。"
        case .ineligibleAdHocSignature(let path):
            return "当前安装（\(path)）非 Developer ID 签名。为保障系统安全与钥匙串凭据稳定，已禁止自动原地替换。"
        case .ineligibleReadOnlyVolume(let path):
            return "当前安装（\(path)）位于只读宗卷或当前用户无写入权限的目录中，已禁用原地自动替换。请手动下载安装包更新。"
        }
    }
}

public struct ReleaseAssetInfoSnapshot: Codable, Equatable, Sendable {
    public let name: String
    public let downloadUrl: String
    public let byteSize: UInt64
}

public enum UpdatePhaseSnapshot: Codable, Equatable, Sendable {
    case idle
    case checking
    case upToDate(checkedAtSecs: Int64, latestVersion: String)
    case updateAvailable(
        checkedAtSecs: Int64,
        targetVersion: String,
        publishedAt: String?,
        releaseNotes: String,
        releaseUrl: String,
        archiveAsset: ReleaseAssetInfoSnapshot,
        checksumAsset: ReleaseAssetInfoSnapshot
    )
    case downloading(targetVersion: String)
    case verifying(targetVersion: String)
    case readyToInstall(targetVersion: String, stagedBundlePath: String, releaseNotes: String, releaseUrl: String)
    case installing(targetVersion: String)
    case failed(message: String, retryable: Bool, occurredAtSecs: Int64)

    private enum CodingKeys: String, CodingKey {
        case phase, checkedAtSecs, latestVersion, targetVersion, publishedAt
        case releaseNotes, releaseUrl, archiveAsset, checksumAsset, stagedBundlePath
        case message, retryable, occurredAtSecs
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        let phase = try c.decode(String.self, forKey: .phase)
        switch phase {
        case "idle":
            self = .idle
        case "checking":
            self = .checking
        case "upToDate":
            self = .upToDate(
                checkedAtSecs: try c.decode(Int64.self, forKey: .checkedAtSecs),
                latestVersion: try c.decode(String.self, forKey: .latestVersion)
            )
        case "updateAvailable":
            self = .updateAvailable(
                checkedAtSecs: try c.decode(Int64.self, forKey: .checkedAtSecs),
                targetVersion: try c.decode(String.self, forKey: .targetVersion),
                publishedAt: try c.decodeIfPresent(String.self, forKey: .publishedAt),
                releaseNotes: try c.decode(String.self, forKey: .releaseNotes),
                releaseUrl: try c.decode(String.self, forKey: .releaseUrl),
                archiveAsset: try c.decode(ReleaseAssetInfoSnapshot.self, forKey: .archiveAsset),
                checksumAsset: try c.decode(ReleaseAssetInfoSnapshot.self, forKey: .checksumAsset)
            )
        case "downloading":
            self = .downloading(targetVersion: try c.decode(String.self, forKey: .targetVersion))
        case "verifying":
            self = .verifying(targetVersion: try c.decode(String.self, forKey: .targetVersion))
        case "readyToInstall":
            self = .readyToInstall(
                targetVersion: try c.decode(String.self, forKey: .targetVersion),
                stagedBundlePath: try c.decode(String.self, forKey: .stagedBundlePath),
                releaseNotes: try c.decode(String.self, forKey: .releaseNotes),
                releaseUrl: try c.decode(String.self, forKey: .releaseUrl)
            )
        case "installing":
            self = .installing(targetVersion: try c.decode(String.self, forKey: .targetVersion))
        case "failed":
            self = .failed(
                message: try c.decode(String.self, forKey: .message),
                retryable: try c.decode(Bool.self, forKey: .retryable),
                occurredAtSecs: try c.decode(Int64.self, forKey: .occurredAtSecs)
            )
        default:
            throw DecodingError.dataCorruptedError(
                forKey: .phase,
                in: c,
                debugDescription: "Unknown UpdatePhase tag: \(phase)"
            )
        }
    }

    public func encode(to encoder: Encoder) throws {
        var c = encoder.container(keyedBy: CodingKeys.self)
        switch self {
        case .idle:
            try c.encode("idle", forKey: .phase)
        case .checking:
            try c.encode("checking", forKey: .phase)
        case .upToDate(let checkedAtSecs, let latestVersion):
            try c.encode("upToDate", forKey: .phase)
            try c.encode(checkedAtSecs, forKey: .checkedAtSecs)
            try c.encode(latestVersion, forKey: .latestVersion)
        case .updateAvailable(let chk, let ver, let pub, let notes, let url, let arch, let sum):
            try c.encode("updateAvailable", forKey: .phase)
            try c.encode(chk, forKey: .checkedAtSecs)
            try c.encode(ver, forKey: .targetVersion)
            try c.encodeIfPresent(pub, forKey: .publishedAt)
            try c.encode(notes, forKey: .releaseNotes)
            try c.encode(url, forKey: .releaseUrl)
            try c.encode(arch, forKey: .archiveAsset)
            try c.encode(sum, forKey: .checksumAsset)
        case .downloading(let ver):
            try c.encode("downloading", forKey: .phase)
            try c.encode(ver, forKey: .targetVersion)
        case .verifying(let ver):
            try c.encode("verifying", forKey: .phase)
            try c.encode(ver, forKey: .targetVersion)
        case .readyToInstall(let ver, let path, let notes, let url):
            try c.encode("readyToInstall", forKey: .phase)
            try c.encode(ver, forKey: .targetVersion)
            try c.encode(path, forKey: .stagedBundlePath)
            try c.encode(notes, forKey: .releaseNotes)
            try c.encode(url, forKey: .releaseUrl)
        case .installing(let ver):
            try c.encode("installing", forKey: .phase)
            try c.encode(ver, forKey: .targetVersion)
        case .failed(let msg, let ret, let occ):
            try c.encode("failed", forKey: .phase)
            try c.encode(msg, forKey: .message)
            try c.encode(ret, forKey: .retryable)
            try c.encode(occ, forKey: .occurredAtSecs)
        }
    }
}

public struct UpdateSnapshotState: Codable, Equatable, Sendable {
    public let autoCheckEnabled: Bool
    public let eligibility: InstallEligibilitySnapshot
    public let channel: InstallChannel
    public let currentVersion: String
    public let currentBuild: String
    public let currentArchitecture: String
    public let bundlePath: String
    public let phase: UpdatePhaseSnapshot
    public let lastCheckedSecs: Int64?
}

public struct AboutSettingsSnapshot: Codable, Equatable, Sendable {
    public let appName: String
    public let tagline: String
    public let copyright: String
    public let version: String
    public let build: String
    public let architecture: String
    public let minimumSystemVersion: String
    public let repoUrl: String
    public let releasesUrl: String
    public let licenseSpdx: String
    public internal(set) var licenseText: String?
    public let update: UpdateSnapshotState
}

public struct MenuBarUpdatePillSnapshot: Codable, Equatable, Sendable {
    public let title: String
    public let actionLabel: String
    public let isReadyToInstall: Bool
    public let axId: String
}
