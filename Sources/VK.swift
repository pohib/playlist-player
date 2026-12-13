import Foundation



enum VKURL {
    typealias Ref = (owner: String, id: String, key: String?)

    
    private static func normalize(_ raw: String) -> String {
        let parts = raw.split(whereSeparator: { $0.isWhitespace }).map(String.init)
        var text = parts.first(where: { $0.lowercased().contains("vk.") })
            ?? raw.trimmingCharacters(in: .whitespacesAndNewlines)
        text = text.trimmingCharacters(in: CharacterSet(charactersIn: "<>\"'«»()"))
        if !text.lowercased().hasPrefix("http") { text = "https://" + text }
        return text
    }

    private static func isVKHost(_ host: String) -> Bool {
        host == "vk.com" || host.hasSuffix(".vk.com") || host == "vk.ru" || host.hasSuffix(".vk.ru")
    }

    private static func match(_ patterns: [String], in raw: String) -> Ref? {
        let text = normalize(raw)
        guard let comps = URLComponents(string: text), let host = comps.host?.lowercased(), isVKHost(host)
        else { return nil }
        let decoded = text.removingPercentEncoding ?? text
        for pattern in patterns {
            guard let regex = try? NSRegularExpression(pattern: pattern) else { continue }
            let range = NSRange(decoded.startIndex..., in: decoded)
            guard let m = regex.firstMatch(in: decoded, range: range) else { continue }
            func group(_ i: Int) -> String? {
                let r = m.range(at: i)
                guard r.location != NSNotFound, let rr = Range(r, in: decoded) else { return nil }
                return String(decoded[rr])
            }
            guard let owner = group(1), let id = group(2) else { continue }
            
            let queryKey = comps.queryItems?.first { ["access_hash", "access_key", "key"].contains($0.name) }?.value
            return (owner, id, group(3) ?? queryKey)
        }
        return nil
    }

    
    
    static func parsePlaylist(_ raw: String) -> Ref? {
        match([#"music/playlist/(-?\d+)_(\d+)(?:_([A-Za-z0-9]+))?"#,
               #"audio(-\d+)_(\d+)_([A-Fa-f0-9]{16,})"#,
               #"playlist/(-?\d+)_(\d+)(?:_([A-Za-z0-9]+))?"#,
               #"audio_playlist(-?\d+)_(\d+)(?:[/_]([A-Za-z0-9]+))?"#], in: raw)
    }

    
    
    static func isUnsupportedPlaylistLink(_ raw: String) -> Bool {
        
        
        let value = raw.trimmingCharacters(in: .whitespacesAndNewlines)
        guard value.count <= 4096,
              let schemeRange = value.range(of: "://") else { return false }
        let afterScheme = value[schemeRange.upperBound...]
        guard let slash = afterScheme.firstIndex(of: "/") else { return false }
        let host = afterScheme[..<slash].lowercased()
        guard host == "vk.ru" || host == "www.vk.ru" || host == "vk.com" || host == "www.vk.com" else {
            return false
        }
        let path = afterScheme[slash...]
        guard let marker = path.range(of: "audio_playlist", options: [.caseInsensitive]) else { return false }
        var suffix = path[marker.upperBound...]
        if suffix.first == "-" { suffix = suffix.dropFirst() }
        let ownerDigits = suffix.prefix(while: { $0.isNumber })
        guard !ownerDigits.isEmpty else { return false }
        suffix = suffix.dropFirst(ownerDigits.count)
        guard suffix.first == "_" else { return false }
        suffix = suffix.dropFirst()
        let playlistDigits = suffix.prefix(while: { $0.isNumber })
        guard !playlistDigits.isEmpty else { return false }
        suffix = suffix.dropFirst(playlistDigits.count)
        return suffix.isEmpty || suffix.first == "?" || suffix.first == "#" || suffix.first == "&"
    }

    static func parseTrack(_ raw: String) -> Ref? {
        match([#"track/(-?\d+)_(\d+)(?:_([A-Za-z0-9]+))?"#,
               #"audio(-?\d+)_(\d+)(?:_([A-Za-z0-9]+))?"#], in: raw)
    }

    
    static func canonicalPlaylist(_ r: Ref) -> String {
        "https://m.vk.ru/audio_playlist\(r.owner)_\(r.id)" + (r.key.map { "/\($0)" } ?? "")
    }

    
    static func expandShort(_ raw: String) async -> String {
        guard let url = URL(string: normalize(raw)), let host = url.host?.lowercased(),
              host == "vk.cc" || host == "vk.link" else { return raw }
        var req = URLRequest(url: url)
        req.setValue(VKClient.userAgent, forHTTPHeaderField: "User-Agent")
        let result = try? await URLSession.shared.data(for: req)
        return result?.1.url?.absoluteString ?? raw
    }
}



private final class VKNoRedirectDelegate: NSObject, URLSessionTaskDelegate {
    func urlSession(
        _ session: URLSession,
        task: URLSessionTask,
        willPerformHTTPRedirection newRequest: URLRequest,
        completionHandler: @escaping (URLRequest?) -> Void
    ) {
        completionHandler(nil)
    }
}

final class VKClient {
    static let shared = VKClient()
    static let userAgent = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36"

    private let base = "https://web.api.vk.ru/method"
    private let clientID = "6287487"
    private let webClientParameter = "QbYic1K3lEV5kTGiqlq2"
    private let scopes = "audio_anonymous,video_anonymous,photos_anonymous"
    private let version = "5.289"
    private let maxTracks = 5000
    private let batchSize = 50

    private let session: URLSession
    private let webAudioSession: URLSession
    private var token: String?
    private var tokenExpiresAt: TimeInterval = 0
    private var referer = "https://vk.ru/"
    private var webAudioSessionReady = false

    init() {
        let config = URLSessionConfiguration.ephemeral
        config.httpShouldSetCookies = true
        config.timeoutIntervalForRequest = 30
        if let storage = config.httpCookieStorage {
            let cookieProperties: [[HTTPCookiePropertyKey: Any]] = [
                [.domain: ".vk.ru", .path: "/", .name: "remixaudio_show_alert_today", .value: "0", .secure: "TRUE"],
                [.domain: ".vk.ru", .path: "/", .name: "remixmdevice", .value: "1920/1080/2/!!-!!!!", .secure: "TRUE"]
            ]
            let cookies = cookieProperties.compactMap { HTTPCookie(properties: $0) }
            storage.setCookies(cookies, for: URL(string: "https://m.vk.ru/")!, mainDocumentURL: URL(string: "https://m.vk.ru/")!)
        }
        session = URLSession(configuration: config)

        let webAudioConfig = URLSessionConfiguration.ephemeral
        webAudioConfig.httpShouldSetCookies = true
        webAudioConfig.httpCookieStorage = config.httpCookieStorage
        webAudioSession = URLSession(
            configuration: webAudioConfig,
            delegate: VKNoRedirectDelegate(),
            delegateQueue: nil
        )
    }

    

    private static func encode(_ form: [String: String]) -> String {
        var allowed = CharacterSet.alphanumerics
        allowed.insert(charactersIn: "-._~")
        func esc(_ s: String) -> String { s.addingPercentEncoding(withAllowedCharacters: allowed) ?? s }
        return form.map { "\(esc($0.key))=\(esc($0.value))" }.joined(separator: "&")
    }

    private func send(_ url: URL, form: [String: String], extraHeaders: [String: String]) async throws -> Data {
        var req = URLRequest(url: url)
        req.httpMethod = "POST"
        req.httpBody = Self.encode(form).data(using: .utf8)
        req.setValue(Self.userAgent, forHTTPHeaderField: "User-Agent")
        req.setValue("ru-RU,ru;q=0.9,en-US;q=0.8,en;q=0.7", forHTTPHeaderField: "Accept-Language")
        req.setValue("application/x-www-form-urlencoded", forHTTPHeaderField: "Content-Type")
        req.setValue("https://vk.ru", forHTTPHeaderField: "Origin")
        for (k, v) in extraHeaders { req.setValue(v, forHTTPHeaderField: k) }
        let (data, response) = try await session.data(for: req)
        guard let http = response as? HTTPURLResponse, (200..<300).contains(http.statusCode) else {
            throw AppError(message: "VK вернул ошибку HTTP.")
        }
        return data
    }

    private func ensureToken() async throws -> String {
        if let t = token, Date().timeIntervalSince1970 < tokenExpiresAt - 60 { return t }
        do {
            
            var boot = URLRequest(url: URL(string: "https://m.vk.ru/")!)
            boot.setValue(Self.userAgent, forHTTPHeaderField: "User-Agent")
            boot.setValue("text/html", forHTTPHeaderField: "Accept")
            _ = try? await session.data(for: boot)

            
            var modals = URLComponents(string: "https://vk.ru/al_index.php")!
            modals.queryItems = [URLQueryItem(name: "act", value: "modals")]
            _ = try? await send(modals.url!, form: ["act": "modals", "al": "1", "module": "audio"],
                                extraHeaders: ["Referer": referer, "X-Requested-With": "XMLHttpRequest"])

            
            var form = [
                "client_secret": webClientParameter,
                "client_id": clientID,
                "scopes": scopes,
                "isApiOauthAnonymEnabled": "false",
                "version": "1",
                "app_id": clientID
            ]
            if let t = token { form["anonymous_token"] = t }
            var login = URLComponents(string: "https://login.vk.ru/")!
            login.queryItems = [URLQueryItem(name: "act", value: "get_anonym_token")]
            let data = try await send(login.url!, form: form, extraHeaders: ["Referer": "https://vk.ru/"])

            guard let obj = try JSONSerialization.jsonObject(with: data) as? [String: Any],
                  obj["type"] as? String == "okay",
                  let d = obj["data"] as? [String: Any],
                  let t = d["access_token"] as? String, t.hasPrefix("anonym.")
            else { throw AppError(message: "VK не выдал анонимный токен. Возможно, публичный API временно недоступен.") }
            let exp = Self.int(d["expired_at"]) ?? Self.int(d["expires"]) ?? 0
            token = t
            tokenExpiresAt = TimeInterval(exp)
            return t
        } catch let e as AppError {
            throw e
        } catch {
            throw AppError(message: "Не удалось получить анонимный токен VK. Проверь соединение.")
        }
    }

    private func call(_ method: String, _ data: [String: String]) async throws -> [String: Any] {
        var form = data
        form["access_token"] = try await ensureToken()
        var comps = URLComponents(string: "\(base)/\(method)")!
        comps.queryItems = [URLQueryItem(name: "v", value: version),
                            URLQueryItem(name: "client_id", value: clientID)]
        let raw: Data
        do {
            raw = try await send(comps.url!, form: form,
                                 extraHeaders: ["Accept": "application/json", "Referer": referer])
        } catch let e as AppError { throw e }
        catch { throw AppError(message: "Не удалось получить данные VK (\(method)).") }
        guard let obj = (try? JSONSerialization.jsonObject(with: raw)) as? [String: Any] else {
            throw AppError(message: "VK вернул ответ неизвестного формата.")
        }
        if let err = obj["error"] as? [String: Any] {
            let code = Self.int(err["error_code"]) ?? -1
            let detail = (err["error_msg"] as? String)?.trimmingCharacters(in: .whitespacesAndNewlines)
            if [5, 15, 18, 203].contains(code) {
                throw AppError(message: "VK не разрешил доступ к аудио. Проверь, что ссылка ведёт на публичный трек или плейлист.")
            }
            if code == 28 {
                throw AppError(message: "VK отклонил авторизацию приложения для метода \(method): \(detail ?? "ключ приложения недоступен").")
            }
            throw AppError(message: "VK API вернул ошибку \(code) для метода \(method)\(detail.map { ": \(String($0.prefix(180)))" } ?? "").")
        }
        return obj
    }

    

    func fetchPlaylist(url: String) async throws -> (title: String, coverURL: String?, tracks: [Track]) {
        guard let p = VKURL.parsePlaylist(url) else {
            throw AppError(message: "Не похоже на ссылку на плейлист VK.")
        }
        referer = url.trimmingCharacters(in: .whitespacesAndNewlines)

        
        
        var titleData = ["owner_id": p.owner, "playlist_id": p.id, "extended": "1"]
        if let k = p.key { titleData["access_key"] = k }
        let titlePayload = try? await call("audio.getPlaylistById", titleData)
        let playlistResponse = titlePayload?["response"] as? [String: Any]
        let resolvedAccessKey = p.key
            ?? (playlistResponse?["access_key"] as? String)
            ?? (playlistResponse?["access_hash"] as? String)
        let name = (playlistResponse?["title"] as? String)?
            .trimmingCharacters(in: .whitespacesAndNewlines)

        var tracks: [Track] = []
        let directItems = Self.items(titlePayload ?? [:])
        if !directItems.isEmpty {
            
            
            tracks = directItems.compactMap { item in
                guard let owner = Self.int(item["owner_id"]),
                      let id = Self.int(item["id"]) else { return nil }
                let accessKey = (item["access_key"] as? String)
                    ?? (item["track_access_key"] as? String)
                let audioId = (item["audio_id"] as? String)
                    ?? ("\(owner)_\(id)" + (accessKey.map { "_\($0)" } ?? ""))
                return Self.makeTrack(item, audioId: audioId)
            }
        }

        
        
        if tracks.isEmpty {
            let entity = "\(p.owner)_\(p.id)" + (resolvedAccessKey.map { "_\($0)" } ?? "")
            let idsPayload = try await call("audio.getIdsBySource", [
                "source": "playlist", "entity_id": entity, "ref": ""
            ])
            let refs = (idsPayload["response"] as? [String: Any])?["audios"] as? [[String: Any]] ?? []
            if refs.count > maxTracks {
                throw AppError(message: "Плейлист больше \(maxTracks) треков.")
            }
            let audioIds = refs.compactMap { $0["audio_id"] as? String }.filter { $0.count <= 200 }
            if audioIds.isEmpty {
                throw AppError(message: "VK не вернул композиции. Проверь, что плейлист публичный.")
            }

            var fullIdByKey: [String: String] = [:]
            for id in audioIds {
                fullIdByKey[id.split(separator: "_").prefix(2).joined(separator: "_")] = id
            }

            var fetched: [Track] = []
            var offset = 0
            while offset < audioIds.count {
                let batch = Array(audioIds[offset..<min(offset + batchSize, audioIds.count)])
                let payload = try await call("audio.getById", ["audios": batch.joined(separator: ",")])
                for item in Self.items(payload) {
                    let key = "\(Self.int(item["owner_id"]) ?? 0)_\(Self.int(item["id"]) ?? 0)"
                    if let track = Self.makeTrack(item, audioId: fullIdByKey[key]) {
                        fetched.append(track)
                    }
                }
                offset += batchSize
            }
            if fetched.isEmpty {
                throw AppError(message: "VK не вернул метаданные аудиозаписей.")
            }

            
            var position: [String: Int] = [:]
            for (index, id) in audioIds.enumerated() {
                let key = id.split(separator: "_").prefix(2).joined(separator: "_")
                if position[key] == nil { position[key] = index }
            }
            tracks = fetched.enumerated().sorted { lhs, rhs in
                let left = position[lhs.element.vkKey ?? ""] ?? Int.max
                let right = position[rhs.element.vkKey ?? ""] ?? Int.max
                return left == right ? lhs.offset < rhs.offset : left < right
            }.map { $0.element }
        }

        if tracks.count > maxTracks {
            throw AppError(message: "Плейлист больше \(maxTracks) треков.")
        }
        guard !tracks.isEmpty else {
            throw AppError(message: "VK не вернул композиции. Проверь, что плейлист публичный.")
        }
        return (name?.isEmpty == false ? String(name!.prefix(120)) : "Плейлист VK · \(p.id)", Self.cover(from: playlistResponse ?? [:]), tracks)
    }

    private func postWebAudio(_ values: [String: String]) async throws -> [String: Any] {
        if !webAudioSessionReady {
            var boot = URLRequest(url: URL(string: "https://m.vk.ru/")!)
            boot.httpMethod = "GET"
            boot.setValue(Self.userAgent, forHTTPHeaderField: "User-Agent")
            boot.setValue("text/html", forHTTPHeaderField: "Accept")
            do {
                let (_, response) = try await webAudioSession.data(for: boot)
                guard let http = response as? HTTPURLResponse,
                      (200..<300).contains(http.statusCode),
                      http.url?.host?.lowercased() == "m.vk.ru" else {
                    throw AppError(message: "VK перенаправил инициализацию аудио. Возможно, для доступа требуется вход в аккаунт.")
                }
                webAudioSessionReady = true
            } catch let error as AppError {
                throw error
            } catch {
                throw AppError(message: "Не удалось инициализировать анонимную сессию VK: проверь соединение.")
            }
        }
        let url = URL(string: "https://m.vk.ru/audio")!
        var request = URLRequest(url: url)
        request.httpMethod = "POST"
        request.httpBody = Self.encode(values).data(using: .utf8)
        request.setValue(Self.userAgent, forHTTPHeaderField: "User-Agent")
        request.setValue("ru-RU,ru;q=0.9,en-US;q=0.8,en;q=0.7", forHTTPHeaderField: "Accept-Language")
        request.setValue("application/x-www-form-urlencoded", forHTTPHeaderField: "Content-Type")
        request.setValue("https://vk.ru", forHTTPHeaderField: "Origin")
        request.setValue("https://m.vk.ru/", forHTTPHeaderField: "Referer")
        request.setValue("XMLHttpRequest", forHTTPHeaderField: "X-Requested-With")
        request.setValue("application/json, text/javascript, */*; q=0.01", forHTTPHeaderField: "Accept")
        do {
            let (data, response) = try await webAudioSession.data(for: request)
            guard let http = response as? HTTPURLResponse else {
                throw AppError(message: "VK вернул ответ без HTTP-статуса при загрузке музыки.")
            }
            guard http.url?.host?.lowercased() == "m.vk.ru" else {
                throw AppError(message: "VK перенаправил запрос музыки на другой раздел. Возможно, требуется вход в аккаунт.")
            }
            if (300..<400).contains(http.statusCode) {
                throw AppError(message: "VK перенаправил запрос музыки на страницу авторизации. Анонимный доступ к этой аудиозаписи или плейлисту не подтверждён.")
            }
            guard (200..<300).contains(http.statusCode) else {
                throw AppError(message: "VK вернул HTTP \(http.statusCode) при загрузке списка музыки.")
            }
            guard let payload = try JSONSerialization.jsonObject(with: data) as? [String: Any] else {
                throw AppError(message: "VK вернул не JSON при загрузке музыки. Возможно, сервер требует авторизацию.")
            }
            return payload
        } catch let error as AppError {
            throw error
        } catch {
            throw AppError(message: "Не удалось загрузить список музыки VK: проверь соединение.")
        }
    }

    func fetchTrack(url: String) async throws -> Track {
        guard let r = VKURL.parseTrack(url) else {
            throw AppError(message: "Не похоже на ссылку на трек VK.")
        }
        referer = url.trimmingCharacters(in: .whitespacesAndNewlines)
        let audioId = "\(r.owner)_\(r.id)" + (r.key.map { "_\($0)" } ?? "")
        let payload = try await call("audio.getById", ["audios": audioId])
        guard let item = Self.items(payload).first, var track = Self.makeTrack(item, audioId: audioId) else {
            throw AppError(message: "VK не вернул аудиозапись. Возможно, она недоступна.")
        }
        track.addedManually = true
        return track
    }

    
    func streamInfo(audioId: String) async throws -> (url: URL, format: String) {
        guard audioId.range(of: #"^-?\d+_\d+(?:_[A-Za-z0-9]+){0,2}$"#, options: .regularExpression) != nil else {
            throw AppError(message: "Некорректный идентификатор аудиозаписи VK.")
        }
        let parts = audioId.split(separator: "_")
        if parts.count == 4 {
            let webPayload = try await postWebAudio(["act": "reload_audio", "ids": audioId])
            let data = webPayload["data"] as? [[Any]]
            let row = (data?.first as? [[Any]])?.first
            let candidate = row.flatMap { $0.count > 2 ? Self.string($0[2]) : nil }
            if let value = candidate, !value.contains("audio_api_unavailable"),
               let url = URL(string: value), url.scheme == "https" {
                return (url, value.contains(".m3u8") ? "hls_ts" : "mp3")
            }
        }
        let apiAudioIDs = [parts.prefix(3).joined(separator: "_"), parts.prefix(2).joined(separator: "_")]
        var item: [String: Any]?
        for candidate in apiAudioIDs where item == nil {
            item = try? Self.items(await call("audio.getById", ["audios": candidate])).first
        }
        guard let item else {
            throw AppError(message: "VK не вернул аудиозапись. Возможно, она недоступна.")
        }
        let streams = item["audio_streams"] as? [[String: Any]] ?? []
        for format in ["mp3", "hls_ts"] {
            var candidate = streams.first { ($0["type"] as? String) == format }?["url"] as? String
            if (candidate ?? "").isEmpty, format == "mp3" { candidate = item["url"] as? String }
            if let value = candidate?.trimmingCharacters(in: .whitespaces), !value.isEmpty,
               let url = URL(string: value), url.scheme == "https" {
                return (url, format)
            }
        }
        if item["content_restricted"] != nil {
            throw AppError(message: "VK не предоставил поток (ограничение доступа).")
        }
        throw AppError(message: "VK не предоставил аудиопоток для этой композиции.")
    }

    private static func string(_ value: Any) -> String {
        if let value = value as? String { return value }
        if let value = value as? NSNumber { return value.stringValue }
        return ""
    }

    private static func int(_ v: Any?) -> Int? {
        if let i = v as? Int { return i }
        if let n = v as? NSNumber { return n.intValue }
        if let s = v as? String { return Int(s) }
        return nil
    }

    private static func items(_ payload: [String: Any]) -> [[String: Any]] {
        if let arr = payload["response"] as? [[String: Any]] { return arr }
        if let dict = payload["response"] as? [String: Any] {
            if let arr = dict["items"] as? [[String: Any]] { return arr }
            if let arr = dict["audios"] as? [[String: Any]] { return arr }
        }
        return []
    }

    private static func makeTrack(_ item: [String: Any], audioId: String?) -> Track? {
        guard let owner = int(item["owner_id"]), let id = int(item["id"]) else { return nil }
        let artist = (item["artist"] as? String ?? "").trimmingCharacters(in: .whitespacesAndNewlines)
        let title = (item["title"] as? String ?? "").trimmingCharacters(in: .whitespacesAndNewlines)
        guard !artist.isEmpty, !title.isEmpty, artist.lowercased() != "null", title.lowercased() != "null" else { return nil }
        return Track(source: .vk, artist: artist, title: title,
                     duration: max(0, int(item["duration"]) ?? 0),
                     coverURL: cover(from: item),
                     vkAudioId: audioId ?? "\(owner)_\(id)")
    }

    private static let coverKeys = ["photo_1200", "photo_1000", "photo_800", "photo_600", "photo_540",
                                    "photo_500", "photo_400", "photo_300", "photo_270", "photo_200",
                                    "photo_135", "photo_68", "photo", "photo_url", "cover_url", "cover",
                                    "cover_uri", "image_url", "image", "thumb_src", "src", "url"]

    private static func cover(from item: Any) -> String? {
        var candidates: [String] = []
        func collect(_ value: Any, image: Bool) {
            if let s = value as? String {
                if image { candidates.append(s.trimmingCharacters(in: .whitespaces)) }
                return
            }
            if let arr = value as? [Any] { arr.forEach { collect($0, image: image) }; return }
            guard let dict = value as? [String: Any] else { return }
            for key in coverKeys {
                
                if !image && (key == "url" || key == "src") { continue }
                if let v = dict[key] { collect(v, image: true) }
            }
            for (key, nested) in dict where !coverKeys.contains(key) && key != "audio_streams"
                && (nested is [String: Any] || nested is [Any]) {
                let marker = ["cover", "thumb", "photo", "image", "artwork", "album"]
                    .contains { key.lowercased().contains($0) }
                collect(nested, image: image || marker)
            }
        }
        collect(item, image: false)
        let trusted = ["vk.com", "userapi.com", "vkuseraudio.net", "vkuserphoto.ru", "okcdn.ru"]
        for var value in candidates where value.count <= 2048 {
            if value.hasPrefix("//") { value = "https:" + value }
            guard let url = URL(string: value), url.scheme == "https",
                  let host = url.host?.lowercased(),
                  trusted.contains(where: { host == $0 || host.hasSuffix("." + $0) }) else { continue }
            return value
        }
        return nil
    }
}
