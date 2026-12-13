import Foundation
import MusicKit

enum AppleMusicURL {
    enum Kind {
        case playlist(id: String)
        case song(id: String)
    }

    static func parse(_ raw: String) -> Kind? {
        var value = raw.trimmingCharacters(in: .whitespacesAndNewlines)
        if let match = value.range(of: #"https?://music\.apple\.com/\S+"#, options: .regularExpression) {
            value = String(value[match])
        }
        value = value.trimmingCharacters(in: CharacterSet(charactersIn: ".,;)>\"'"))
        if !value.lowercased().hasPrefix("http") { value = "https://" + value }
        guard let components = URLComponents(string: value),
              let host = components.host?.lowercased(),
              host == "music.apple.com" || host.hasSuffix(".music.apple.com") else { return nil }

        let parts = components.path.split(separator: "/").map(String.init)
        if let index = parts.firstIndex(of: "playlist"), parts.count > index + 1 {
            let id = parts.last ?? ""
            return id.isEmpty ? nil : .playlist(id: id)
        }
        if let queryID = components.queryItems?.first(where: { $0.name == "i" })?.value,
           !queryID.isEmpty {
            return .song(id: queryID)
        }
        if let index = parts.firstIndex(of: "song"), parts.count > index + 1 {
            let id = parts.last ?? ""
            return id.isEmpty ? nil : .song(id: id)
        }
        return nil
    }

    static func isPlaylist(_ raw: String) -> Bool {
        if case .playlist = parse(raw) { return true }
        return false
    }

    static func isSong(_ raw: String) -> Bool {
        if case .song = parse(raw) { return true }
        return false
    }
}

struct AppleMusicLibraryPlaylist: Identifiable, Hashable {
    let id: String
    let title: String
    let url: String?
}

struct AppleMusicImportedPlaylist {
    let id: String
    let title: String
    let url: String?
    let tracks: [Track]
}



@MainActor
final class AppleMusicClient {
    static let shared = AppleMusicClient()

    private init() {}

    func requestAuthorization() async throws {
        let status: MusicAuthorization.Status
        if MusicAuthorization.currentStatus == .authorized {
            status = .authorized
        } else {
            status = await MusicAuthorization.request()
        }
        guard status == .authorized else {
            throw AppError(message: "Нет доступа к Apple Music. Разреши доступ в настройках iPhone и повтори импорт.")
        }
    }

    func fetchLibraryPlaylists() async throws -> [AppleMusicLibraryPlaylist] {
        try await requestAuthorization()
        var request = MusicLibraryRequest<MusicKit.Playlist>()
        request.limit = 100
        var page = try await request.response().items
        var all = Array(page)
        while page.hasNextBatch {
            guard let next = try await page.nextBatch() else { break }
            page = next
            all.append(contentsOf: page)
        }
        return all.map {
            AppleMusicLibraryPlaylist(
                id: $0.id.rawValue,
                title: $0.name,
                url: $0.url?.absoluteString
            )
        }
    }

    func fetchLibrarySongs() async throws -> [Track] {
        try await requestAuthorization()
        var request = MusicLibraryRequest<MusicKit.Song>()
        request.limit = 100
        var page = try await request.response().items
        var songs = Array(page)
        while page.hasNextBatch {
            guard let next = try await page.nextBatch() else { break }
            page = next
            songs.append(contentsOf: page)
        }
        return songs.map { makeTrack($0) }
    }

    func fetchPlaylist(url rawURL: String) async throws -> AppleMusicImportedPlaylist {
        guard case .playlist(let id) = AppleMusicURL.parse(rawURL) else {
            throw AppError(message: "Не удалось распознать ссылку на плейлист Apple Music.")
        }
        return try await fetchCatalogPlaylist(id: id, fallbackURL: rawURL)
    }

    func fetchLibraryPlaylist(id: String) async throws -> AppleMusicImportedPlaylist {
        try await requestAuthorization()
        var request = MusicLibraryRequest<MusicKit.Playlist>()
        request.filter(matching: \.id, equalTo: MusicItemID(rawValue: id))
        request.limit = 1
        if let item = try await request.response().items.first {
            let playlist = try await item.with([.tracks])
            let tracks = try await collectTracks(playlist.tracks)
            return AppleMusicImportedPlaylist(
                id: id,
                title: playlist.name,
                url: playlist.url?.absoluteString,
                tracks: tracks
            )
        }
        return try await fetchCatalogPlaylist(id: id, fallbackURL: nil)
    }

    func fetchPlayableSong(id: String) async throws -> MusicKit.Song {
        try await requestAuthorization()
        let musicID = MusicItemID(rawValue: id)

        var libraryRequest = MusicLibraryRequest<MusicKit.Song>()
        libraryRequest.filter(matching: \.id, equalTo: musicID)
        libraryRequest.limit = 1
        if let song = try await libraryRequest.response().items.first {
            return song
        }

        var catalogRequest = MusicCatalogResourceRequest<MusicKit.Song>(
            matching: \.id,
            equalTo: musicID
        )
        catalogRequest.limit = 1
        guard let song = try await catalogRequest.response().items.first else {
            throw AppError(message: "Apple Music не нашёл трек или он недоступен в регионе аккаунта.")
        }
        return song
    }

    func fetchSong(url rawURL: String) async throws -> Track {
        guard case .song(let id) = AppleMusicURL.parse(rawURL) else {
            throw AppError(message: "Не удалось распознать ссылку на трек Apple Music.")
        }
        try await requestAuthorization()
        var request = MusicCatalogResourceRequest<MusicKit.Song>(
            matching: \.id,
            equalTo: MusicItemID(rawValue: id)
        )
        request.limit = 1
        guard let song = try await request.response().items.first else {
            throw AppError(message: "Apple Music не вернул этот трек. Проверь ссылку и доступность в регионе аккаунта.")
        }
        return makeTrack(song, fallbackURL: rawURL)
    }

    private func fetchCatalogPlaylist(id: String, fallbackURL: String?) async throws -> AppleMusicImportedPlaylist {
        try await requestAuthorization()
        var request = MusicCatalogResourceRequest<MusicKit.Playlist>(
            matching: \.id,
            equalTo: MusicItemID(rawValue: id)
        )
        request.limit = 1
        guard let item = try await request.response().items.first else {
            throw AppError(message: "Apple Music не нашёл плейлист. Возможно, он закрыт или недоступен в регионе аккаунта.")
        }
        let playlist = try await item.with([.tracks])
        let tracks = try await collectTracks(playlist.tracks)
        return AppleMusicImportedPlaylist(
            id: playlist.id.rawValue,
            title: playlist.name,
            url: playlist.url?.absoluteString ?? fallbackURL,
            tracks: tracks
        )
    }

    private func collectTracks(_ initial: MusicItemCollection<MusicKit.Track>?) async throws -> [Track] {
        guard var page = initial else { return [] }
        var result = page.compactMap(makeTrack)
        while page.hasNextBatch {
            guard let next = try await page.nextBatch() else { break }
            page = next
            result.append(contentsOf: page.compactMap(makeTrack))
        }
        return result
    }

    private func makeTrack(_ item: MusicKit.Track) -> Track? {
        guard case .song(let song) = item else { return nil }
        return makeTrack(song)
    }

    private func makeTrack(_ song: MusicKit.Song, fallbackURL: String? = nil) -> Track {
        Track(
            source: .appleMusic,
            artist: song.artistName,
            title: song.title,
            duration: max(0, Int(song.duration ?? 0)),
            coverURL: song.artwork?.url(width: 600, height: 600)?.absoluteString,
            appleMusicID: song.id.rawValue,
            appleMusicURL: song.url?.absoluteString ?? fallbackURL
        )
    }
}
