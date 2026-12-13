import Foundation

struct GitHubAppRelease: Decodable {
    struct Asset: Decodable {
        let name: String
        let browserDownloadURL: URL
        let size: Int

        enum CodingKeys: String, CodingKey {
            case name
            case browserDownloadURL = "browser_download_url"
            case size
        }
    }

    let name: String
    let body: String?
    let publishedAt: Date?
    let assets: [Asset]

    enum CodingKeys: String, CodingKey {
        case name
        case body
        case publishedAt = "published_at"
        case assets
    }
}

struct AppUpdateInfo {
    let releaseName: String
    let releaseNotes: String
    let publishedAt: Date?
    let downloadURL: URL
    let fileSize: Int
    let latestVersion: String?
    let installedVersion: String
    let latestBuild: Int?
    let installedBuild: Int?

    var isUpdateAvailable: Bool {
        if let latestVersion {
            let comparison = Self.compareVersions(latestVersion, installedVersion)
            if comparison != 0 { return comparison > 0 }
        }
        guard let latestBuild, let installedBuild else { return false }
        return latestBuild > installedBuild
    }

    private static func compareVersions(_ lhs: String, _ rhs: String) -> Int {
        let left = lhs.split(separator: ".").map { Int($0) ?? 0 }
        let right = rhs.split(separator: ".").map { Int($0) ?? 0 }
        for index in 0..<max(left.count, right.count) {
            let a = index < left.count ? left[index] : 0
            let b = index < right.count ? right[index] : 0
            if a != b { return a > b ? 1 : -1 }
        }
        return 0
    }
}

enum AppUpdateError: LocalizedError {
    case invalidResponse
    case releaseNotFound
    case ipaNotFound
    case downloadFailed

    var errorDescription: String? {
        switch self {
        case .invalidResponse:
            "GitHub вернул некорректный ответ."
        case .releaseNotFound:
            "Релиз iOS-приложения не найден."
        case .ipaNotFound:
            "В последнем релизе не найден файл PlaylistPlayer.ipa."
        case .downloadFailed:
            "Не удалось скачать IPA-файл."
        }
    }
}

enum AppUpdateService {
    private static let releaseURL = URL(
        string: "https://api.github.com/repos/pohib/ios-playlist-player/releases/tags/ios-latest"
    )!

    static var installedVersion: String {
        Bundle.main.infoDictionary?["CFBundleShortVersionString"] as? String ?? "0.0.0"
    }

    static var installedBuild: Int? {
        guard let value = Bundle.main.infoDictionary?["CFBundleVersion"] as? String else { return nil }
        return Int(value)
    }

    static func checkForUpdates() async throws -> AppUpdateInfo {
        var request = URLRequest(url: releaseURL)
        request.setValue("application/vnd.github+json", forHTTPHeaderField: "Accept")
        request.setValue("PlaylistPlayer-iOS", forHTTPHeaderField: "User-Agent")

        let (data, response) = try await URLSession.shared.data(for: request)
        guard let response = response as? HTTPURLResponse,
              (200..<300).contains(response.statusCode) else {
            throw AppUpdateError.invalidResponse
        }

        let decoder = JSONDecoder()
        decoder.dateDecodingStrategy = .iso8601
        let release = try decoder.decode(GitHubAppRelease.self, from: data)
        guard let asset = release.assets.first(where: { $0.name == "PlaylistPlayer.ipa" }) else {
            throw AppUpdateError.ipaNotFound
        }

        let versionPattern = #"(?im)^Version:\s*([0-9]+(?:\.[0-9]+){1,2})\s*$"#
        let latestVersion = release.body.flatMap { body -> String? in
            guard let range = body.range(of: versionPattern, options: .regularExpression) else { return nil }
            return body[range].split(separator: ":").last.map { $0.trimmingCharacters(in: .whitespaces) }
        }

        let buildPattern = #"(?im)^Build:\s*(\d+)\s*$"#
        let latestBuild = release.body.flatMap { body -> Int? in
            guard let range = body.range(of: buildPattern, options: .regularExpression) else { return nil }
            let value = body[range].split(whereSeparator: { !$0.isNumber }).last
            return value.flatMap { Int($0) }
        }

        return AppUpdateInfo(
            releaseName: release.name,
            releaseNotes: release.body?
                .components(separatedBy: .newlines)
                .filter { line in
                    line.range(of: #"(?i)^(Version|Build|Commit):"#, options: .regularExpression) == nil
                }
                .joined(separator: "\n")
                .trimmingCharacters(in: .whitespacesAndNewlines) ?? "",
            publishedAt: release.publishedAt,
            downloadURL: asset.browserDownloadURL,
            fileSize: asset.size,
            latestVersion: latestVersion,
            installedVersion: installedVersion,
            latestBuild: latestBuild,
            installedBuild: installedBuild
        )
    }

    static func downloadIPA(from url: URL) async throws -> URL {
        let (temporaryURL, response) = try await URLSession.shared.download(from: url)
        guard let response = response as? HTTPURLResponse,
              (200..<300).contains(response.statusCode) else {
            throw AppUpdateError.downloadFailed
        }

        let documents = FileManager.default.urls(for: .documentDirectory, in: .userDomainMask)[0]
        let destination = documents.appendingPathComponent("PlaylistPlayer-update.ipa")
        try? FileManager.default.removeItem(at: destination)
        try FileManager.default.moveItem(at: temporaryURL, to: destination)
        return destination
    }
}
