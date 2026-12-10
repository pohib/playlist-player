import Foundation

enum TrackSource: String, Codable {
    case vk
    case local
    
    case yandex
    
    case appleMusic
    
    case spotify
}

struct Track: Identifiable, Codable {
    var id = UUID()
    var source: TrackSource
    var artist: String
    var title: String
    var duration: Int
    var coverURL: String?
    
    var vkAudioId: String?
    
    var localFilename: String?
    
    var folder: String?
    
    var coverFilename: String?
    var customArtworkFilename: String?
    
    var isOfflineDownload: Bool?
    
    var addedManually: Bool?
    
    var ymId: String?
    
    var ymURL: String?
    
    var appleMusicID: String?
    var appleMusicURL: String?
    
    var spotifyID: String?
    var spotifyURL: String?

    
    var vkKey: String? {
        guard let id = vkAudioId else { return nil }
        return id.split(separator: "_").prefix(2).joined(separator: "_")
    }

    
    
    var identityKey: String? {
        if let ym = ymId { return "ym:\(ym)" }
        if let apple = appleMusicID { return "apple:\(apple)" }
        if let spotify = spotifyID { return "spotify:\(spotify)" }
        if let vk = vkKey { return "vk:\(vk)" }
        return nil
    }

    
    var isPlayable: Bool { localFilename != nil || vkAudioId != nil || (source == .yandex && ymId != nil) || (source == .appleMusic && appleMusicID != nil) }

    
    var favoriteKey: String {
        if let vk = vkKey { return "vk:\(vk)" }
        if let ym = ymId { return "ym:\(ym)" }
        if let apple = appleMusicID { return "apple:\(apple)" }
        if let spotify = spotifyID { return "spotify:\(spotify)" }
        return "meta:\(artist.lowercased())|\(title.lowercased())|\(duration)"
    }
}

struct Playlist: Identifiable, Codable {
    var id = UUID()
    var title: String
    var sourceURL: String?
    var tracks: [Track] = []
    var lastSyncedAt: Date?
    
    var removeMissingOnSync: Bool?
    
    var customCoverFilename: String?
    var coverURL: String?
    
    var isSinglesBucket: Bool?
    
    var appleMusicID: String?
    
    var spotifyID: String?
    var isPinned: Bool?
    var playlistOrder: Int?
}

extension Playlist {
    
    var vkTracks: [Track] { tracks.filter { $0.vkAudioId != nil } }
    var downloadableTracks: [Track] { tracks.filter { $0.vkAudioId != nil || $0.source == .yandex } }
    var playable: [Track] { tracks.filter { $0.isPlayable } }
    var downloadedVKCount: Int { vkTracks.filter { $0.localFilename != nil }.count }
    var downloadedCount: Int { downloadableTracks.filter { $0.localFilename != nil }.count }
    var totalSeconds: Int { tracks.reduce(0) { $0 + $1.duration } }

    var summary: String {
        let n = tracks.count
        var text = "\(n) \(trackWord(n))"
        if totalSeconds > 0 { text += " · \(formatDuration(totalSeconds))" }
        return text
    }
}

struct AppError: LocalizedError {
    let message: String
    var errorDescription: String? { message }
}



enum AudioPaths {
    static var baseDirectory: URL {
        (try? FileManager.default.url(for: .applicationSupportDirectory, in: .userDomainMask,
                                      appropriateFor: nil, create: true))
            ?? FileManager.default.temporaryDirectory
    }
    
    static var legacyDirectory: URL { baseDirectory.appendingPathComponent("LocalAudio", isDirectory: true) }
    
    static var playlistsRoot: URL { baseDirectory.appendingPathComponent("Playlists", isDirectory: true) }
    
    static var cacheDirectory: URL {
        FileManager.default.urls(for: .cachesDirectory, in: .userDomainMask)[0]
            .appendingPathComponent("StreamCache", isDirectory: true)
    }

    static func directory(for playlistID: UUID) -> URL {
        playlistsRoot.appendingPathComponent(playlistID.uuidString, isDirectory: true)
    }

    @discardableResult
    static func ensureDirectory(for playlistID: UUID) -> URL {
        let fm = FileManager.default
        var root = playlistsRoot
        if !fm.fileExists(atPath: root.path) {
            try? fm.createDirectory(at: root, withIntermediateDirectories: true)
            var values = URLResourceValues()
            values.isExcludedFromBackup = true   
            try? root.setResourceValues(values)
        }
        let dir = directory(for: playlistID)
        try? fm.createDirectory(at: dir, withIntermediateDirectories: true)
        return dir
    }

    private static func resolve(_ name: String?, folder: String?) -> URL? {
        guard let name else { return nil }
        if let folder {
            return playlistsRoot.appendingPathComponent(folder, isDirectory: true).appendingPathComponent(name)
        }
        return legacyDirectory.appendingPathComponent(name)
    }

    static func url(for track: Track) -> URL? { resolve(track.localFilename, folder: track.folder) }
    static func customCoverURL(for playlist: Playlist) -> URL? {
        playlist.customCoverFilename.map { directory(for: playlist.id).appendingPathComponent($0) }
    }
    static func coverURL(for track: Track) -> URL? { resolve(track.coverFilename, folder: track.folder) }
    static var trackArtworkDirectory: URL {
        baseDirectory.appendingPathComponent("TrackArtwork", isDirectory: true)
    }
    static func trackArtworkURL(for track: Track) -> URL? {
        track.customArtworkFilename.map { trackArtworkDirectory.appendingPathComponent($0) }
    }
}



func formatTime(_ seconds: Double) -> String {
    guard seconds.isFinite, seconds >= 0 else { return "0:00" }
    let total = Int(seconds)
    return String(format: "%d:%02d", total / 60, total % 60)
}

func formatDuration(_ seconds: Int) -> String {
    let h = seconds / 3600
    let m = (seconds % 3600) / 60
    return h > 0 ? "\(h) ч \(m) мин" : "\(max(m, 1)) мин"
}

func trackWord(_ n: Int) -> String {
    let a = n % 10, b = n % 100
    if a == 1 && b != 11 { return "трек" }
    if (2...4).contains(a) && !(12...14).contains(b) { return "трека" }
    return "треков"
}
