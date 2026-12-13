import Foundation
import Security
import CryptoKit



enum YandexURL {
    enum Kind {
        case userPlaylist(owner: String, kind: String)
        case uuidPlaylist(uuid: String)
        case track(id: String, albumId: String?)
    }

    static func isYandex(_ raw: String) -> Bool { parse(raw) != nil }

    static func parse(_ raw: String) -> Kind? {
        var text = raw.trimmingCharacters(in: .whitespacesAndNewlines)
        if let range = text.range(of: #"(?i)(https?://)?music\.yandex\.[a-z]+/\S+"#, options: .regularExpression) {
            text = String(text[range])
        }
        text = text.trimmingCharacters(in: CharacterSet(charactersIn: ".,;)>\"'"))
        if !text.lowercased().hasPrefix("http") { text = "https://" + text }
        guard let url = URL(string: text), let host = url.host?.lowercased(),
              host.hasPrefix("music.yandex.") else { return nil }
        let parts = url.path.split(separator: "/").map(String.init)

        
        if parts.count >= 4, parts[0] == "users", parts[2] == "playlists", Int(parts[3]) != nil {
            return .userPlaylist(owner: parts[1], kind: parts[3])
        }
        
        if parts.count >= 2, parts[0] == "playlists" {
            return .uuidPlaylist(uuid: parts[1])
        }
        
        if parts.count >= 4, parts[0] == "album", parts[2] == "track", Int(parts[3]) != nil {
            return .track(id: parts[3], albumId: Int(parts[1]) != nil ? parts[1] : nil)
        }
        
        if parts.count >= 2, parts[0] == "track", Int(parts[1]) != nil {
            return .track(id: parts[1], albumId: nil)
        }
        return nil
    }

    static func isPlaylist(_ raw: String) -> Bool {
        switch parse(raw) {
        case .userPlaylist, .uuidPlaylist: return true
        default: return false
        }
    }

    static func isTrack(_ raw: String) -> Bool {
        if case .track = parse(raw) { return true }
        return false
    }

    
    static func playlistKey(_ raw: String) -> String? {
        switch parse(raw) {
        case .userPlaylist(let owner, let kind): return "ym:\(owner.lowercased())/\(kind)"
        case .uuidPlaylist(let uuid): return "ym:\(uuid.lowercased())"
        default: return nil
        }
    }
}

struct YandexAccountPlaylist: Identifiable, Hashable {
    let id: String
    let title: String
    let url: String
    let trackCount: Int
    let coverURL: String?
}




enum YandexCredentials {
    private static let service = "com.pohib.playlistplayer.yandex"

    static var token: String? {
        get {
            let query: [String: Any] = [
                kSecClass as String: kSecClassGenericPassword,
                kSecAttrService as String: service,
                kSecReturnData as String: true,
                kSecMatchLimit as String: kSecMatchLimitOne
            ]
            var item: CFTypeRef?
            guard SecItemCopyMatching(query as CFDictionary, &item) == errSecSuccess,
                  let data = item as? Data,
                  let value = String(data: data, encoding: .utf8) else { return nil }
            return value
        }
        set {
            let query: [String: Any] = [
                kSecClass as String: kSecClassGenericPassword,
                kSecAttrService as String: service
            ]
            SecItemDelete(query as CFDictionary)
            guard let value = newValue?.trimmingCharacters(in: .whitespacesAndNewlines),
                  !value.isEmpty, let data = value.data(using: .utf8) else { return }
            var item = query
            item[kSecValueData as String] = data
            item[kSecAttrAccessible as String] = kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly
            SecItemAdd(item as CFDictionary, nil)
        }
    }

    private static let refreshService = "com.pohib.playlistplayer.yandex.refresh"

    static var refreshToken: String? {
        get {
            let query: [String: Any] = [
                kSecClass as String: kSecClassGenericPassword,
                kSecAttrService as String: refreshService,
                kSecReturnData as String: true,
                kSecMatchLimit as String: kSecMatchLimitOne
            ]
            var item: CFTypeRef?
            guard SecItemCopyMatching(query as CFDictionary, &item) == errSecSuccess,
                  let data = item as? Data else { return nil }
            return String(data: data, encoding: .utf8)
        }
        set {
            let query: [String: Any] = [
                kSecClass as String: kSecClassGenericPassword,
                kSecAttrService as String: refreshService
            ]
            SecItemDelete(query as CFDictionary)
            guard let value = newValue, !value.isEmpty, let data = value.data(using: .utf8) else { return }
            var item = query
            item[kSecValueData as String] = data
            item[kSecAttrAccessible as String] = kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly
            SecItemAdd(item as CFDictionary, nil)
        }
    }

    static var tokenExpiresAt: Date? {
        get { UserDefaults.standard.object(forKey: "yandex.oauth.expires_at") as? Date }
        set {
            if let newValue { UserDefaults.standard.set(newValue, forKey: "yandex.oauth.expires_at") }
            else { UserDefaults.standard.removeObject(forKey: "yandex.oauth.expires_at") }
        }
    }

    static func save(accessToken: String, refreshToken: String?, expiresIn: Double?) {
        token = accessToken
        if let refreshToken { self.refreshToken = refreshToken }
        if let expiresIn { tokenExpiresAt = Date().addingTimeInterval(expiresIn) }
    }

    static func clear() {
        token = nil
        refreshToken = nil
        tokenExpiresAt = nil
    }
}




@MainActor
final class YandexOAuthLogin {
    private static let clientID = "23cabbbdc6cd418abb4b39c32c41195d"
    private static let clientSecret = "53bc75238f0c4d08a118e51fe9203300"
    private static let oauthBase = URL(string: "https://oauth.yandex.ru")!
    private static let session: URLSession = {
        let configuration = URLSessionConfiguration.ephemeral
        configuration.waitsForConnectivity = true
        configuration.timeoutIntervalForRequest = 30
        configuration.timeoutIntervalForResource = 90
        return URLSession(configuration: configuration)
    }()

    private struct DeviceCode: Decodable {
        let deviceCode: String
        let userCode: String
        let verificationURL: String
        let verificationURLComplete: String?
        let expiresIn: Double
        let interval: Double?

        enum CodingKeys: String, CodingKey {
            case deviceCode = "device_code"
            case userCode = "user_code"
            case verificationURL = "verification_url"
            case verificationURLComplete = "verification_url_complete"
            case expiresIn = "expires_in"
            case interval
        }
    }

    private func formBody(_ fields: [String: String]) -> Data {
        let allowed = CharacterSet.alphanumerics.union(CharacterSet(charactersIn: "-._~"))
        let body = fields.map { key, value in
            let k = key.addingPercentEncoding(withAllowedCharacters: allowed) ?? key
            let v = value.addingPercentEncoding(withAllowedCharacters: allowed) ?? value
            return "\(k)=\(v)"
        }.joined(separator: "&")
        return Data(body.utf8)
    }

    private func post(_ path: String, fields: [String: String]) async throws -> (Data, HTTPURLResponse) {
        var request = URLRequest(url: Self.oauthBase.appendingPathComponent(path))
        request.httpMethod = "POST"
        request.setValue("application/x-www-form-urlencoded", forHTTPHeaderField: "Content-Type")
        request.setValue("application/json", forHTTPHeaderField: "Accept")
        request.httpBody = formBody(fields)

        
        
        
        let retryable: Set<URLError.Code> = [
            .networkConnectionLost, .notConnectedToInternet, .timedOut,
            .cannotConnectToHost, .cannotFindHost, .dnsLookupFailed
        ]
        var lastError: Error?
        for attempt in 0..<6 {
            try Task.checkCancellation()
            do {
                let (data, response) = try await Self.session.data(for: request)
                guard let http = response as? HTTPURLResponse else {
                    throw AppError(message: "Яндекс OAuth вернул некорректный ответ.")
                }
                return (data, http)
            } catch let error as URLError where retryable.contains(error.code) {
                lastError = error
                guard attempt < 5 else { break }
                let delay = min(pow(2.0, Double(attempt)), 12.0)
                try await Task.sleep(nanoseconds: UInt64(delay * 1_000_000_000))
            }
        }
        if let lastError { throw lastError }
        throw AppError(message: "Не удалось связаться с Яндекс OAuth.")
    }

    func signIn(onCode: @escaping @MainActor (String, URL) -> Void) async throws {
        let deviceID = String(UUID().uuidString.replacingOccurrences(of: "-", with: "").prefix(10))
        let (codeData, codeResponse) = try await post("device/code", fields: [
            "client_id": Self.clientID,
            "device_id": deviceID,
            "device_name": "PlaylistPlayer iOS"
        ])
        guard (200..<300).contains(codeResponse.statusCode),
              let code = try? JSONDecoder().decode(DeviceCode.self, from: codeData),
              let verificationURL = URL(string: code.verificationURLComplete ?? code.verificationURL) else {
            let payload = (try? JSONSerialization.jsonObject(with: codeData)) as? [String: Any]
            let reason = payload?["error_description"] as? String ?? payload?["error"] as? String
            throw AppError(message: reason ?? "Не удалось получить код входа Яндекс Музыки.")
        }

        onCode(code.userCode, verificationURL)

        var interval = max(code.interval ?? 5, 2)
        let deadline = Date().addingTimeInterval(max(code.expiresIn, 30))
        while Date() < deadline {
            try Task.checkCancellation()
            try await Task.sleep(nanoseconds: UInt64(interval * 1_000_000_000))

            let (tokenData, tokenResponse) = try await post("token", fields: [
                "grant_type": "device_code",
                "code": code.deviceCode,
                "client_id": Self.clientID,
                "client_secret": Self.clientSecret
            ])
            let payload = (try? JSONSerialization.jsonObject(with: tokenData)) as? [String: Any]
            if (200..<300).contains(tokenResponse.statusCode),
               let accessToken = payload?["access_token"] as? String,
               !accessToken.isEmpty {
                YandexCredentials.save(
                    accessToken: accessToken,
                    refreshToken: payload?["refresh_token"] as? String,
                    expiresIn: payload?["expires_in"] as? Double
                )
                return
            }

            let oauthError = payload?["error"] as? String
            if oauthError == "authorization_pending" { continue }
            if oauthError == "slow_down" {
                interval += 5
                continue
            }
            let detail = payload?["error_description"] as? String ?? oauthError
            throw AppError(message: detail ?? "Яндекс не подтвердил авторизацию.")
        }

        throw AppError(message: "Время действия кода входа истекло. Попробуй войти ещё раз.")
    }
}

private final class YandexDownloadXML: NSObject, XMLParserDelegate {
    var values: [String: String] = [:]
    private var current = ""
    func parser(_ parser: XMLParser, didStartElement elementName: String, namespaceURI: String?, qualifiedName qName: String?, attributes attributeDict: [String : String] = [:]) {
        current = elementName
    }
    func parser(_ parser: XMLParser, foundCharacters string: String) {
        values[current, default: ""] += string
    }
}

final class YandexClient {
    static let shared = YandexClient()

    private let base = "https://api.music.yandex.net"
    private let session: URLSession

    init() {
        let config = URLSessionConfiguration.ephemeral
        config.timeoutIntervalForRequest = 30
        session = URLSession(configuration: config)
    }

    private func refreshCredentialsIfNeeded() async {
        guard YandexCredentials.token != nil,
              let refreshToken = YandexCredentials.refreshToken,
              let expiresAt = YandexCredentials.tokenExpiresAt,
              expiresAt.timeIntervalSinceNow < 90 else { return }

        let allowed = CharacterSet.alphanumerics.union(CharacterSet(charactersIn: "-._~"))
        let fields = [
            "grant_type": "refresh_token",
            "refresh_token": refreshToken,
            "client_id": "23cabbbdc6cd418abb4b39c32c41195d",
            "client_secret": "53bc75238f0c4d08a118e51fe9203300"
        ]
        let body = fields.map { key, value in
            "\(key)=\(value.addingPercentEncoding(withAllowedCharacters: allowed) ?? value)"
        }.joined(separator: "&")
        var request = URLRequest(url: URL(string: "https://oauth.yandex.ru/token")!)
        request.httpMethod = "POST"
        request.setValue("application/x-www-form-urlencoded", forHTTPHeaderField: "Content-Type")
        request.httpBody = Data(body.utf8)

        do {
            let (data, response) = try await session.data(for: request)
            guard let http = response as? HTTPURLResponse,
                  (200..<300).contains(http.statusCode),
                  let payload = (try? JSONSerialization.jsonObject(with: data)) as? [String: Any],
                  let accessToken = payload["access_token"] as? String else {
                if let http = response as? HTTPURLResponse, http.statusCode == 400 {
                    YandexCredentials.clear()
                }
                return
            }
            YandexCredentials.save(
                accessToken: accessToken,
                refreshToken: payload["refresh_token"] as? String ?? refreshToken,
                expiresIn: payload["expires_in"] as? Double
            )
        } catch {
            
        }
    }

    private func request(_ path: String, method: String = "GET", form: [String: String]? = nil) async throws -> Any {
        await refreshCredentialsIfNeeded()
        guard let url = URL(string: base + path) else { throw AppError(message: "Некорректный адрес Яндекс Музыки.") }
        var req = URLRequest(url: url)
        req.httpMethod = method
        req.setValue("application/json", forHTTPHeaderField: "Accept")
        req.setValue("Yandex-Music-API", forHTTPHeaderField: "User-Agent")
        req.setValue("YandexMusicAndroid/24023231", forHTTPHeaderField: "X-Yandex-Music-Client")
        if let token = YandexCredentials.token {
            req.setValue("OAuth \(token)", forHTTPHeaderField: "Authorization")
        }
        if let form {
            var allowed = CharacterSet.alphanumerics
            allowed.insert(charactersIn: "-._~")
            let body = form.map { k, v in
                "\(k)=\(v.addingPercentEncoding(withAllowedCharacters: allowed) ?? v)"
            }.joined(separator: "&")
            req.httpBody = body.data(using: .utf8)
            req.setValue("application/x-www-form-urlencoded", forHTTPHeaderField: "Content-Type")
        }
        let data: Data
        let response: URLResponse
        do { (data, response) = try await session.data(for: req) }
        catch { throw AppError(message: "Не удалось связаться с Яндекс Музыкой. Проверь соединение.") }
        guard let http = response as? HTTPURLResponse else { throw AppError(message: "Неожиданный ответ Яндекс Музыки.") }
        switch http.statusCode {
        case 200..<300: break
        case 401, 403: throw AppError(message: "Яндекс не отдал данные без входа: плейлист приватный или доступ ограничен.")
        case 404: throw AppError(message: "Плейлист или трек не найден. Проверь ссылку и что плейлист публичный.")
        default: throw AppError(message: "Яндекс Музыка вернула ошибку \(http.statusCode).")
        }
        guard let obj = try? JSONSerialization.jsonObject(with: data) as? [String: Any], let result = obj["result"] else {
            throw AppError(message: "Яндекс Музыка вернула ответ неизвестного формата.")
        }
        return result
    }

    

    
    func fetchAccountPlaylists() async throws -> [YandexAccountPlaylist] {
        guard YandexCredentials.token != nil else {
            throw AppError(message: "Сначала подключи аккаунт Яндекс Музыки в настройках.")
        }
        guard let status = try await request("/account/status") as? [String: Any],
              let account = status["account"] as? [String: Any],
              let uid = Self.string(account["uid"]) else {
            throw AppError(message: "Не удалось определить пользователя Яндекс Музыки. Переподключи аккаунт.")
        }
        guard let raw = try await request("/users/\(uid)/playlists/list") as? [[String: Any]] else {
            throw AppError(message: "Яндекс Музыка вернула список плейлистов в неизвестном формате.")
        }
        var playlists = raw.compactMap { item -> YandexAccountPlaylist? in
            guard let kind = Self.string(item["kind"]), !kind.isEmpty else { return nil }
            let owner = Self.string(item["uid"]) ?? uid
            let title = (item["title"] as? String)?.trimmingCharacters(in: .whitespacesAndNewlines)
            let count = (item["trackCount"] as? NSNumber)?.intValue ?? (item["tracks"] as? [Any])?.count ?? 0
            let cover = (item["cover"] as? [String: Any])?["uri"] as? String
                ?? item["coverUri"] as? String
            return YandexAccountPlaylist(
                id: "\(owner):\(kind)",
                title: title?.isEmpty == false ? String(title!.prefix(120)) : "Плейлист",
                url: "https://music.yandex.ru/users/\(owner)/playlists/\(kind)",
                trackCount: max(0, count),
                coverURL: Self.coverURL(cover)
            )
        }

        
        
        
        
        if !playlists.contains(where: { $0.id == "\(uid):3" }) {
            let likedCount: Int
            if let likes = try? await request("/users/\(uid)/likes/tracks") as? [String: Any],
               let library = likes["library"] as? [String: Any],
               let tracks = library["tracks"] as? [Any] {
                likedCount = tracks.count
            } else {
                likedCount = 0
            }
            playlists.append(YandexAccountPlaylist(
                id: "\(uid):3",
                title: "Мне нравится",
                url: "https://music.yandex.ru/users/\(uid)/playlists/3",
                trackCount: likedCount,
                coverURL: nil
            ))
        }

        return playlists.sorted {
            $0.title.localizedCaseInsensitiveCompare($1.title) == .orderedAscending
        }
    }

    func fetchPlaylist(url: String) async throws -> (title: String, tracks: [Track]) {
        let path: String
        switch YandexURL.parse(url) {
        case .userPlaylist(let owner, let kind):
            let o = owner.addingPercentEncoding(withAllowedCharacters: .urlPathAllowed) ?? owner
            path = "/users/\(o)/playlists/\(kind)"
        case .uuidPlaylist(let uuid):
            path = "/playlist/\(uuid)"
        default:
            throw AppError(message: "Не похоже на ссылку на плейлист Яндекс Музыки.")
        }
        guard let result = try await request(path) as? [String: Any] else {
            throw AppError(message: "Яндекс Музыка вернула ответ неизвестного формата.")
        }
        let title = (result["title"] as? String)?.trimmingCharacters(in: .whitespacesAndNewlines)
        let items = result["tracks"] as? [[String: Any]] ?? []

        
        var full: [String: [String: Any]] = [:]
        var missing: [String] = []
        for item in items {
            guard let idStr = Self.string(item["id"]) ?? Self.string((item["track"] as? [String: Any])?["id"]) else { continue }
            if let track = item["track"] as? [String: Any] {
                full[idStr] = track
            } else {
                let album = Self.string(item["albumId"])
                missing.append(album.map { "\(idStr):\($0)" } ?? idStr)
            }
        }
        var start = 0
        while start < missing.count {
            let batch = Array(missing[start..<min(start + 100, missing.count)])
            if let list = try? await request("/tracks", method: "POST", form: ["track-ids": batch.joined(separator: ",")]) as? [[String: Any]] {
                for t in list { if let id = Self.string(t["id"]) { full[id] = t } }
            }
            start += 100
        }

        var tracks: [Track] = []
        for item in items {
            guard let idStr = Self.string(item["id"]) ?? Self.string((item["track"] as? [String: Any])?["id"]),
                  let dict = full[idStr], let track = Self.makeTrack(dict) else { continue }
            tracks.append(track)
        }
        if tracks.isEmpty { throw AppError(message: "Яндекс Музыка не вернула треков. Возможно, плейлист пуст или приватный.") }
        let name = (title?.isEmpty == false) ? String(title!.prefix(120)) : "Плейлист Яндекс Музыки"
        return (name, tracks)
    }

    func fetchTrack(url: String) async throws -> Track {
        guard case .track(let id, let albumId)? = YandexURL.parse(url) else {
            throw AppError(message: "Не похоже на ссылку на трек Яндекс Музыки.")
        }
        let ref = albumId.map { "\(id):\($0)" } ?? id
        guard let list = try await request("/tracks", method: "POST", form: ["track-ids": ref]) as? [[String: Any]],
              let dict = list.first, let track = Self.makeTrack(dict) else {
            throw AppError(message: "Яндекс Музыка не вернула трек.")
        }
        var t = track
        t.addedManually = true
        return t
    }

    
    
    func audioURL(for track: Track) async throws -> URL {
        guard let id = track.ymId else { throw AppError(message: "У трека нет ID Яндекс Музыки.") }
        guard YandexCredentials.token != nil else {
            throw AppError(message: "Для воспроизведения треков Яндекс Музыки войди через Яндекс ID в настройках приложения.")
        }
        let result = try await request("/tracks/\(id)/download-info") as? [[String: Any]] ?? []
        let variants = result.filter { ($0["preview"] as? Bool) != true }
        guard let variant = variants
            .filter({ ($0["codec"] as? String)?.lowercased() == "mp3" })
            .max(by: { ($0["bitrateInKbps"] as? Int ?? 0) < ($1["bitrateInKbps"] as? Int ?? 0) }),
              let raw = variant["downloadInfoUrl"] as? String,
              let infoURL = URL(string: raw) else {
            throw AppError(message: "Яндекс не предоставил полный аудиопоток. Проверь подписку и доступ к треку.")
        }
        if raw.lowercased().contains(".m3u8") { return infoURL }
        var request = URLRequest(url: infoURL)
        request.setValue("Yandex-Music-API", forHTTPHeaderField: "User-Agent")
        let (data, response) = try await session.data(for: request)
        guard let http = response as? HTTPURLResponse, (200..<300).contains(http.statusCode) else {
            throw AppError(message: "Не удалось получить аудиопоток Яндекс Музыки.")
        }
        let xml = YandexDownloadXML()
        let parser = XMLParser(data: data)
        parser.delegate = xml
        guard parser.parse(),
              let host = xml.values["host"], let path = xml.values["path"],
              let ts = xml.values["ts"], let salt = xml.values["s"] else {
            throw AppError(message: "Яндекс вернул неподдерживаемый формат аудиопотока.")
        }
        let signatureInput = "XGRlBW9FXlekgbPrRHuSi" + String(path.dropFirst()) + salt
        let digest = Insecure.MD5.hash(data: Data(signatureInput.utf8))
        let signature = digest.map { String(format: "%02x", $0) }.joined()
        guard let url = URL(string: "https://\(host)/get-mp3/\(signature)/\(ts)\(path)") else {
            throw AppError(message: "Яндекс вернул некорректную ссылку на аудио.")
        }
        return url
    }

    

    private static func string(_ v: Any?) -> String? {
        if let s = v as? String, !s.isEmpty { return s }
        if let n = v as? NSNumber { return n.stringValue }
        return nil
    }

    private static func coverURL(_ uri: String?) -> String? {
        guard var s = uri, !s.isEmpty else { return nil }
        s = s.replacingOccurrences(of: "%%", with: "400x400")
        if !s.hasPrefix("http") { s = "https://" + s }
        return s
    }

    private static func makeTrack(_ dict: [String: Any]) -> Track? {
        guard let id = string(dict["id"]) else { return nil }
        var title = (dict["title"] as? String ?? "").trimmingCharacters(in: .whitespacesAndNewlines)
        guard !title.isEmpty else { return nil }
        if let version = dict["version"] as? String, !version.isEmpty { title += " (\(version))" }
        let artists = (dict["artists"] as? [[String: Any]] ?? []).compactMap { $0["name"] as? String }
        let artist = artists.isEmpty ? "Неизвестный исполнитель" : artists.joined(separator: ", ")
        let albums = dict["albums"] as? [[String: Any]] ?? []
        let albumId = string(albums.first?["id"])
        let duration = ((dict["durationMs"] as? NSNumber)?.intValue ?? 0) / 1000
        let cover = coverURL(dict["coverUri"] as? String)
            ?? coverURL(albums.first?["coverUri"] as? String)
            ?? coverURL(dict["ogImage"] as? String)
        let page = albumId.map { "https://music.yandex.ru/album/\($0)/track/\(id)" } ?? "https://music.yandex.ru/track/\(id)"
        var track = Track(source: .yandex, artist: artist, title: title, duration: max(0, duration), coverURL: cover)
        track.ymId = id
        track.ymURL = page
        return track
    }
}
