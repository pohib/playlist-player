import Foundation
import Security
import CryptoKit
import AuthenticationServices
import UIKit

struct SpotifyAccountPlaylist: Identifiable, Hashable {
    let id: String
    let title: String
    let trackCount: Int
    let coverURL: String?
}

enum SpotifyCredentials {
    private static let service = "com.pohib.playlistplayer.spotify"
    private static let clientIDKey = "spotify.oauth.client_id"
    private static func read(_ key: String) -> String? {
        let query: [String: Any] = [
            kSecClass as String: kSecClassGenericPassword,
            kSecAttrService as String: service,
            kSecAttrAccount as String: key,
            kSecReturnData as String: true,
            kSecMatchLimit as String: kSecMatchLimitOne
        ]
        var item: CFTypeRef?
        guard SecItemCopyMatching(query as CFDictionary, &item) == errSecSuccess,
              let data = item as? Data else { return nil }
        return String(data: data, encoding: .utf8)
    }
    private static func write(_ value: String?, key: String) {
        let query: [String: Any] = [
            kSecClass as String: kSecClassGenericPassword,
            kSecAttrService as String: service,
            kSecAttrAccount as String: key
        ]
        SecItemDelete(query as CFDictionary)
        guard let value, let data = value.data(using: .utf8) else { return }
        var item = query
        item[kSecValueData as String] = data
        item[kSecAttrAccessible as String] = kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly
        SecItemAdd(item as CFDictionary, nil)
    }

    static var clientID: String {
        get { UserDefaults.standard.string(forKey: clientIDKey) ?? "" }
        set { UserDefaults.standard.set(newValue.trimmingCharacters(in: .whitespacesAndNewlines), forKey: clientIDKey) }
    }
    static var accessToken: String? { get { read("access") } set { write(newValue, key: "access") } }
    static var refreshToken: String? { get { read("refresh") } set { write(newValue, key: "refresh") } }
    static var expiresAt: Date? {
        get { UserDefaults.standard.object(forKey: "spotify.oauth.expires_at") as? Date }
        set {
            if let newValue { UserDefaults.standard.set(newValue, forKey: "spotify.oauth.expires_at") }
            else { UserDefaults.standard.removeObject(forKey: "spotify.oauth.expires_at") }
        }
    }
    static var isConnected: Bool { accessToken != nil }
    static func save(access: String, refresh: String?, expiresIn: Double?) {
        accessToken = access
        if let refresh { refreshToken = refresh }
        if let expiresIn { expiresAt = Date().addingTimeInterval(expiresIn) }
    }
    static func clear() {
        accessToken = nil
        refreshToken = nil
        expiresAt = nil
    }
}

@MainActor
final class SpotifyOAuthLogin: NSObject, ASWebAuthenticationPresentationContextProviding {
    static let redirectURI = "com.example.playlistplayer://spotify-callback"
    private var session: ASWebAuthenticationSession?

    func presentationAnchor(for session: ASWebAuthenticationSession) -> ASPresentationAnchor {
        UIApplication.shared.connectedScenes
            .compactMap { $0 as? UIWindowScene }
            .flatMap(\.windows)
            .first(where: \.isKeyWindow) ?? ASPresentationAnchor()
    }

    func signIn() async throws {
        let clientID = SpotifyCredentials.clientID
        guard !clientID.isEmpty else {
            throw AppError(message: "Сначала укажи Spotify Client ID в настройках приложения.")
        }
        let verifier = Self.randomURLSafeString(count: 64)
        let challenge = Self.base64URL(SHA256.hash(data: Data(verifier.utf8)))
        let state = Self.randomURLSafeString(count: 24)
        var components = URLComponents(string: "https://accounts.spotify.com/authorize")!
        components.queryItems = [
            URLQueryItem(name: "client_id", value: clientID),
            URLQueryItem(name: "response_type", value: "code"),
            URLQueryItem(name: "redirect_uri", value: Self.redirectURI),
            URLQueryItem(name: "scope", value: "playlist-read-private playlist-read-collaborative user-library-read user-read-private"),
            URLQueryItem(name: "state", value: state),
            URLQueryItem(name: "code_challenge_method", value: "S256"),
            URLQueryItem(name: "code_challenge", value: challenge)
        ]
        guard let authURL = components.url else { throw AppError(message: "Не удалось сформировать ссылку Spotify OAuth.") }
        let callback = try await withCheckedThrowingContinuation { (continuation: CheckedContinuation<URL, Error>) in
            let auth = ASWebAuthenticationSession(url: authURL, callbackURLScheme: "com.example.playlistplayer") { url, error in
                if let error { continuation.resume(throwing: error); return }
                guard let url else {
                    continuation.resume(throwing: AppError(message: "Spotify не вернул callback авторизации."))
                    return
                }
                continuation.resume(returning: url)
            }
            auth.presentationContextProvider = self
            auth.prefersEphemeralWebBrowserSession = false
            self.session = auth
            if !auth.start() {
                continuation.resume(throwing: AppError(message: "Не удалось открыть окно входа Spotify."))
            }
        }
        session = nil
        let returned = URLComponents(url: callback, resolvingAgainstBaseURL: false)
        guard returned?.queryItems?.first(where: { $0.name == "state" })?.value == state else {
            throw AppError(message: "Проверка state не пройдена. Повтори вход в Spotify.")
        }
        if let error = returned?.queryItems?.first(where: { $0.name == "error" })?.value {
            throw AppError(message: "Spotify отклонил авторизацию: \(error)")
        }
        guard let code = returned?.queryItems?.first(where: { $0.name == "code" })?.value else {
            throw AppError(message: "Spotify не вернул authorization code.")
        }
        try await exchange(code: code, verifier: verifier, clientID: clientID)
    }

    private func exchange(code: String, verifier: String, clientID: String) async throws {
        var request = URLRequest(url: URL(string: "https://accounts.spotify.com/api/token")!)
        request.httpMethod = "POST"
        request.setValue("application/x-www-form-urlencoded", forHTTPHeaderField: "Content-Type")
        request.httpBody = Self.form([
            "client_id": clientID,
            "grant_type": "authorization_code",
            "code": code,
            "redirect_uri": Self.redirectURI,
            "code_verifier": verifier
        ])
        let (data, response) = try await URLSession.shared.data(for: request)
        guard let http = response as? HTTPURLResponse, (200..<300).contains(http.statusCode),
              let payload = try? JSONSerialization.jsonObject(with: data) as? [String: Any],
              let access = payload["access_token"] as? String else {
            throw AppError(message: Self.errorMessage(data, fallback: "Не удалось получить токен Spotify."))
        }
        SpotifyCredentials.save(access: access, refresh: payload["refresh_token"] as? String,
                                expiresIn: (payload["expires_in"] as? NSNumber)?.doubleValue)
    }

    nonisolated static func form(_ fields: [String: String]) -> Data {
        var components = URLComponents()
        components.queryItems = fields.map { URLQueryItem(name: $0.key, value: $0.value) }
        return Data((components.percentEncodedQuery ?? "").utf8)
    }
    nonisolated static func errorMessage(_ data: Data, fallback: String) -> String {
        let payload = (try? JSONSerialization.jsonObject(with: data)) as? [String: Any]
        return payload?["error_description"] as? String ?? payload?["error"] as? String ?? fallback
    }
    private static func randomURLSafeString(count: Int) -> String {
        var bytes = [UInt8](repeating: 0, count: count)
        _ = SecRandomCopyBytes(kSecRandomDefault, bytes.count, &bytes)
        return Data(bytes).base64EncodedString()
            .replacingOccurrences(of: "+", with: "-")
            .replacingOccurrences(of: "/", with: "_")
            .replacingOccurrences(of: "=", with: "")
    }
    private static func base64URL(_ digest: SHA256.Digest) -> String {
        Data(digest).base64EncodedString()
            .replacingOccurrences(of: "+", with: "-")
            .replacingOccurrences(of: "/", with: "_")
            .replacingOccurrences(of: "=", with: "")
    }
}

final class SpotifyClient {
    static let shared = SpotifyClient()
    private let session = URLSession(configuration: .ephemeral)

    private func refreshIfNeeded() async throws {
        guard let expiry = SpotifyCredentials.expiresAt, expiry.timeIntervalSinceNow < 60,
              let refresh = SpotifyCredentials.refreshToken else { return }
        var request = URLRequest(url: URL(string: "https://accounts.spotify.com/api/token")!)
        request.httpMethod = "POST"
        request.setValue("application/x-www-form-urlencoded", forHTTPHeaderField: "Content-Type")
        request.httpBody = SpotifyOAuthLogin.form([
            "client_id": SpotifyCredentials.clientID,
            "grant_type": "refresh_token",
            "refresh_token": refresh
        ])
        let (data, response) = try await session.data(for: request)
        guard let http = response as? HTTPURLResponse, (200..<300).contains(http.statusCode),
              let payload = try? JSONSerialization.jsonObject(with: data) as? [String: Any],
              let access = payload["access_token"] as? String else {
            SpotifyCredentials.clear()
            throw AppError(message: SpotifyOAuthLogin.errorMessage(data, fallback: "Сессия Spotify истекла. Подключи аккаунт заново."))
        }
        SpotifyCredentials.save(access: access, refresh: payload["refresh_token"] as? String ?? refresh,
                                expiresIn: (payload["expires_in"] as? NSNumber)?.doubleValue)
    }

    private func get(_ path: String) async throws -> [String: Any] {
        try await refreshIfNeeded()
        guard let token = SpotifyCredentials.accessToken,
              let url = URL(string: "https://api.spotify.com/v1" + path) else {
            throw AppError(message: "Сначала подключи Spotify в настройках.")
        }
        var request = URLRequest(url: url)
        request.setValue("Bearer \(token)", forHTTPHeaderField: "Authorization")
        let (data, response) = try await session.data(for: request)
        guard let http = response as? HTTPURLResponse else { throw AppError(message: "Spotify вернул некорректный ответ.") }
        guard (200..<300).contains(http.statusCode) else {
            if http.statusCode == 401 { SpotifyCredentials.clear() }
            if http.statusCode == 429 { throw AppError(message: "Spotify ограничил частоту запросов. Попробуй чуть позже.") }
            throw AppError(message: SpotifyOAuthLogin.errorMessage(data, fallback: "Spotify API вернул ошибку \(http.statusCode)."))
        }
        guard let object = try JSONSerialization.jsonObject(with: data) as? [String: Any] else {
            throw AppError(message: "Spotify вернул данные неизвестного формата.")
        }
        return object
    }

    func fetchAccountPlaylists() async throws -> [SpotifyAccountPlaylist] {
        var result: [SpotifyAccountPlaylist] = []
        var offset = 0
        while true {
            let payload = try await get("/me/playlists?limit=50&offset=\(offset)")
            let items = payload["items"] as? [[String: Any]] ?? []
            result += items.compactMap { item in
                guard let id = item["id"] as? String else { return nil }
                let images = item["images"] as? [[String: Any]]
                let cover = images?.first?["url"] as? String
                let items = item["items"] as? [String: Any]
                let tracks = item["tracks"] as? [String: Any]
                return SpotifyAccountPlaylist(
                    id: id,
                    title: item["name"] as? String ?? "Spotify playlist",
                    trackCount: (items?["total"] as? NSNumber)?.intValue ?? (tracks?["total"] as? NSNumber)?.intValue ?? 0,
                    coverURL: cover
                )
            }
            let total = (payload["total"] as? NSNumber)?.intValue ?? result.count
            offset += items.count
            if items.isEmpty || offset >= total { break }
        }
        return result
    }

    func fetchPlaylist(_ playlist: SpotifyAccountPlaylist) async throws -> [Track] {
        var result: [Track] = []
        var offset = 0
        var total = playlist.trackCount
        while offset < total {
            let payload = try await get("/playlists/\(playlist.id)/items?limit=50&offset=\(offset)")
            let items = payload["items"] as? [[String: Any]] ?? []
            total = (payload["total"] as? NSNumber)?.intValue ?? total
            for entry in items {
                let raw = entry["item"] as? [String: Any] ?? entry["track"] as? [String: Any]
                guard let raw, let track = Self.makeTrack(raw) else { continue }
                result.append(track)
            }
            offset += items.count
            if items.isEmpty { break }
        }
        return result
    }

    func fetchSavedTracks() async throws -> [Track] {
        var result: [Track] = []
        var offset = 0
        while true {
            let payload = try await get("/me/tracks?limit=50&offset=\(offset)")
            let items = payload["items"] as? [[String: Any]] ?? []
            result += items.compactMap { item in
                guard let raw = item["track"] as? [String: Any] else { return nil }
                return Self.makeTrack(raw)
            }
            offset += items.count
            let total = (payload["total"] as? NSNumber)?.intValue ?? offset
            if items.isEmpty || offset >= total { break }
        }
        return result
    }

    private static func makeTrack(_ raw: [String: Any]) -> Track? {
        guard let id = raw["id"] as? String,
              let title = raw["name"] as? String else { return nil }
        let artists = raw["artists"] as? [[String: Any]] ?? []
        let artist = artists.compactMap { $0["name"] as? String }.joined(separator: ", ")
        let duration = (raw["duration_ms"] as? NSNumber)?.intValue ?? 0
        let album = raw["album"] as? [String: Any]
        let cover = (album?["images"] as? [[String: Any]])?.first?["url"] as? String
        return Track(source: .spotify, artist: artist.isEmpty ? "Неизвестный исполнитель" : artist,
                     title: title, duration: duration / 1000, coverURL: cover,
                     spotifyID: id, spotifyURL: "https://open.spotify.com/track/\(id)")
    }
}
