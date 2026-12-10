import Foundation
import AVFoundation
import UIKit

struct BusyState {
    var title: String
    var fraction: Double?
}

struct FolderGroup {
    let name: String
    let files: [URL]
}

enum FolderScanner {
    static let audioExtensions: Set<String> = ["mp3", "m4a", "aac", "wav", "aif", "aiff", "caf", "flac", "alac"]

    
    static func scan(_ root: URL) -> [FolderGroup] {
        let fm = FileManager.default
        guard let en = fm.enumerator(at: root, includingPropertiesForKeys: [.isRegularFileKey],
                                     options: [.skipsHiddenFiles, .skipsPackageDescendants]) else { return [] }
        var groups: [String: [URL]] = [:]
        for case let url as URL in en {
            guard audioExtensions.contains(url.pathExtension.lowercased()) else { continue }
            groups[url.deletingLastPathComponent().path, default: []].append(url)
        }
        return groups.keys.sorted().map { key in
            let files = groups[key]!.sorted {
                $0.lastPathComponent.localizedStandardCompare($1.lastPathComponent) == .orderedAscending
            }
            return FolderGroup(name: URL(fileURLWithPath: key).lastPathComponent, files: files)
        }
    }
}

enum TrackSort {
    case title, artist, duration, reverse
}

struct SearchHit: Identifiable {
    let id = UUID()
    let track: Track
    let playlistID: UUID
    let playlistTitle: String
}

@MainActor
final class LibraryStore: ObservableObject {
    static let favoritesID = UUID(uuidString: "00000000-0000-0000-0000-00000000FA70")!

    @Published private(set) var playlists: [Playlist] = []
    @Published private(set) var busy: BusyState?
    @Published private(set) var lastLocalImportError: String?
    private let fileURL = AudioPaths.baseDirectory.appendingPathComponent("library.json")

    init() {
        try? FileManager.default.createDirectory(at: AudioPaths.legacyDirectory, withIntermediateDirectories: true)
        if let data = try? Data(contentsOf: fileURL),
           let decoded = try? JSONDecoder().decode([Playlist].self, from: data) {
            playlists = decoded
            for playlistIndex in playlists.indices {
                for trackIndex in playlists[playlistIndex].tracks.indices {
                    let title = playlists[playlistIndex].tracks[trackIndex].title.trimmingCharacters(in: .whitespacesAndNewlines)
                    if title.isEmpty || title.lowercased() == "null" {
                        playlists[playlistIndex].tracks[trackIndex].title = "Без названия"
                    }
                }
            }
        }
    }

    
    var orderedPlaylists: [Playlist] {
        let regular = playlists.enumerated().filter { $0.element.id != Self.favoritesID }
        let sorted = regular.sorted { lhs, rhs in
            let left = lhs.element
            let right = rhs.element
            if (left.isPinned == true) != (right.isPinned == true) {
                return left.isPinned == true
            }
            let leftOrder = left.playlistOrder ?? lhs.offset
            let rightOrder = right.playlistOrder ?? rhs.offset
            return leftOrder == rightOrder ? lhs.offset < rhs.offset : leftOrder < rightOrder
        }.map(\.element)
        return playlists.filter { $0.id == Self.favoritesID } + sorted
    }

    func setPlaylistPinned(id: UUID, isPinned: Bool) {
        guard id != Self.favoritesID else { return }
        mutate(id) { $0.isPinned = isPinned }
        normalizePlaylistOrder()
    }

    func movePlaylist(id: UUID, offset: Int) {
        guard id != Self.favoritesID else { return }
        var ordered = orderedPlaylists.filter { $0.id != Self.favoritesID }
        guard let source = ordered.firstIndex(where: { $0.id == id }) else { return }
        let destination = source + offset
        guard destination >= 0, destination < ordered.count,
              (ordered[source].isPinned == true) == (ordered[destination].isPinned == true) else { return }
        let item = ordered.remove(at: source)
        ordered.insert(item, at: destination)
        for (index, playlist) in ordered.enumerated() {
            if let storageIndex = playlists.firstIndex(where: { $0.id == playlist.id }) {
                playlists[storageIndex].playlistOrder = index
            }
        }
        save()
    }

    func reorderPlaylists(from source: IndexSet, to destination: Int) {
        var ordered = orderedPlaylists.filter { $0.id != Self.favoritesID }
        guard !source.isEmpty, source.allSatisfy({ $0 >= 0 && $0 < ordered.count }) else { return }
        let moving = source.map { ordered[$0] }
        guard let first = moving.first,
              moving.allSatisfy({ ($0.isPinned == true) == (first.isPinned == true) }) else { return }
        let insertion = destination - source.filter { $0 < destination }.count
        let remaining = ordered.enumerated().filter { !source.contains($0.offset) }.map(\.element)
        let pinnedCount = remaining.prefix { $0.isPinned == true }.count
        let lowerBound = first.isPinned == true ? 0 : pinnedCount
        let upperBound = first.isPinned == true ? pinnedCount : remaining.count
        let target = min(max(insertion, lowerBound), upperBound)
        ordered = Array(remaining.prefix(target)) + moving + Array(remaining.dropFirst(target))
        for (index, playlist) in ordered.enumerated() {
            if let storageIndex = playlists.firstIndex(where: { $0.id == playlist.id }) {
                playlists[storageIndex].playlistOrder = index
            }
        }
        save()
    }

    private func normalizePlaylistOrder() {
        for (index, playlist) in orderedPlaylists.filter({ $0.id != Self.favoritesID }).enumerated() {
            if let storageIndex = playlists.firstIndex(where: { $0.id == playlist.id }) {
                playlists[storageIndex].playlistOrder = index
            }
        }
        save()
    }

    func playlist(id: UUID) -> Playlist? { playlists.first { $0.id == id } }

    func hasFile(_ track: Track) -> Bool {
        guard let url = AudioPaths.url(for: track) else { return false }
        return FileManager.default.fileExists(atPath: url.path)
    }

    private func save() {
        guard let data = try? JSONEncoder().encode(playlists) else { return }
        try? data.write(to: fileURL, options: .atomic)
    }

    private func mutate(_ id: UUID, _ change: (inout Playlist) -> Void) {
        guard let i = playlists.firstIndex(where: { $0.id == id }) else { return }
        change(&playlists[i])
        save()
    }

    private static func removeFiles(of track: Track) {
        let fm = FileManager.default
        if let url = AudioPaths.url(for: track) { try? fm.removeItem(at: url) }
        if let url = AudioPaths.coverURL(for: track) { try? fm.removeItem(at: url) }
        if let url = AudioPaths.trackArtworkURL(for: track) { try? fm.removeItem(at: url) }
    }

    

    @discardableResult
    func createLocalPlaylist(title: String) -> UUID {
        let name = title.trimmingCharacters(in: .whitespacesAndNewlines)
        let p = Playlist(title: name.isEmpty ? "Новый плейлист" : name)
        playlists.insert(p, at: 0)
        save()
        return p.id
    }

    func deletePlaylist(id: UUID) {
        guard let p = playlist(id: id) else { return }
        p.tracks.forEach { Self.removeFiles(of: $0) }
        try? FileManager.default.removeItem(at: AudioPaths.directory(for: id))   
        playlists.removeAll { $0.id == id }
        save()
    }

    
    func renamePlaylist(id: UUID, title: String) {
        let name = title.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !name.isEmpty else { return }
        mutate(id) { $0.title = name }
    }

    func setCover(id: UUID, data: Data) -> Bool {
        guard let image = UIImage(data: data), image.size.width > 0, image.size.height > 0 else { return false }
        let scale = min(1, 1024 / max(image.size.width, image.size.height))
        let size = CGSize(width: image.size.width * scale, height: image.size.height * scale)
        let format = UIGraphicsImageRendererFormat()
        format.scale = 1
        let resized = UIGraphicsImageRenderer(size: size, format: format).image { _ in
            image.draw(in: CGRect(origin: .zero, size: size))
        }
        guard let jpeg = resized.jpegData(compressionQuality: 0.85) else { return false }
        let dir = AudioPaths.ensureDirectory(for: id)
        let name = "cover-\(UUID().uuidString).jpg"   
        guard (try? jpeg.write(to: dir.appendingPathComponent(name))) != nil else { return false }
        mutate(id) { pl in
            if let old = pl.customCoverFilename { try? FileManager.default.removeItem(at: dir.appendingPathComponent(old)) }
            pl.customCoverFilename = name
        }
        return true
    }

    func removeCover(id: UUID) {
        let dir = AudioPaths.directory(for: id)
        mutate(id) { pl in
            if let old = pl.customCoverFilename { try? FileManager.default.removeItem(at: dir.appendingPathComponent(old)) }
            pl.customCoverFilename = nil
        }
    }

    

    func deleteTracks(at offsets: IndexSet, in id: UUID) {
        mutate(id) { p in
            for i in offsets { Self.removeFiles(of: p.tracks[i]) }
            p.tracks.remove(atOffsets: offsets)
        }
    }

    func deleteTracks(ids: Set<UUID>, in id: UUID) {
        mutate(id) { p in
            p.tracks.filter { ids.contains($0.id) }.forEach { Self.removeFiles(of: $0) }
            p.tracks.removeAll { ids.contains($0.id) }
        }
    }

    func moveTracks(in id: UUID, from source: IndexSet, to destination: Int) {
        mutate(id) { $0.tracks.move(fromOffsets: source, toOffset: destination) }
    }

    func sortTracks(in id: UUID, by key: TrackSort) {
        mutate(id) { pl in
            if key == .reverse { pl.tracks.reverse(); return }
            pl.tracks = pl.tracks.enumerated().sorted { a, b in
                let order: ComparisonResult
                switch key {
                case .title: order = a.element.title.localizedCaseInsensitiveCompare(b.element.title)
                case .artist: order = a.element.artist.localizedCaseInsensitiveCompare(b.element.artist)
                default:
                    order = a.element.duration == b.element.duration ? .orderedSame
                        : (a.element.duration < b.element.duration ? .orderedAscending : .orderedDescending)
                }
                return order == .orderedSame ? a.offset < b.offset : order == .orderedAscending
            }.map { $0.element }
        }
    }

    func updateTrack(_ trackID: UUID, in id: UUID, title: String, artist: String,
                     artworkData: Data? = nil, removeCustomArtwork: Bool = false) {
        let t = title.trimmingCharacters(in: .whitespacesAndNewlines)
        let a = artist.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !t.isEmpty else { return }

        var newArtworkFilename: String?
        if let artworkData {
            guard let image = UIImage(data: artworkData),
                  image.size.width > 0, image.size.height > 0 else { return }
            let scale = min(1, 1200 / max(image.size.width, image.size.height))
            let size = CGSize(width: image.size.width * scale, height: image.size.height * scale)
            let format = UIGraphicsImageRendererFormat()
            format.scale = 1
            let resized = UIGraphicsImageRenderer(size: size, format: format).image { _ in
                image.draw(in: CGRect(origin: .zero, size: size))
            }
            guard let jpeg = resized.jpegData(compressionQuality: 0.88) else { return }
            let directory = AudioPaths.trackArtworkDirectory
            do {
                try FileManager.default.createDirectory(at: directory, withIntermediateDirectories: true)
                let filename = "track-\(UUID().uuidString).jpg"
                try jpeg.write(to: directory.appendingPathComponent(filename), options: .atomic)
                newArtworkFilename = filename
            } catch {
                return
            }
        }

        mutate(id) { playlist in
            guard let index = playlist.tracks.firstIndex(where: { $0.id == trackID }) else { return }
            playlist.tracks[index].title = t
            playlist.tracks[index].artist = a.isEmpty ? "Неизвестный исполнитель" : a
            if let newArtworkFilename {
                if let oldURL = AudioPaths.trackArtworkURL(for: playlist.tracks[index]) {
                    try? FileManager.default.removeItem(at: oldURL)
                }
                playlist.tracks[index].customArtworkFilename = newArtworkFilename
            } else if removeCustomArtwork {
                if let oldURL = AudioPaths.trackArtworkURL(for: playlist.tracks[index]) {
                    try? FileManager.default.removeItem(at: oldURL)
                }
                playlist.tracks[index].customArtworkFilename = nil
            }
        }
    }

    
    @discardableResult
    func transferTracks(ids: Set<UUID>, from sourceID: UUID, to destID: UUID, move: Bool) -> Int {
        guard sourceID != destID, let src = playlist(id: sourceID), let dest = playlist(id: destID) else { return 0 }
        let destKeys = Set(dest.tracks.compactMap { $0.identityKey })
        var added: [Track] = []
        var removeIDs = Set<UUID>()
        for t in src.tracks where ids.contains(t.id) {
            if let k = t.identityKey, destKeys.contains(k) {
                if move { Self.removeFiles(of: t); removeIDs.insert(t.id) }   
                continue
            }
            added.append(clone(t, into: destID, move: move))
            if move { removeIDs.insert(t.id) }
        }
        mutate(destID) { $0.tracks.insert(contentsOf: added, at: 0) }
        if move { mutate(sourceID) { $0.tracks.removeAll { removeIDs.contains($0.id) } } }
        return added.count
    }

    @discardableResult
    func duplicatePlaylist(id: UUID) -> UUID? {
        guard let src = playlist(id: id) else { return nil }
        var copy = Playlist(title: "\(src.title) (копия)")   
        copy.tracks = src.tracks.map { clone($0, into: copy.id, move: false) }
        if src.customCoverFilename != nil, let from = AudioPaths.customCoverURL(for: src) {
            let dir = AudioPaths.ensureDirectory(for: copy.id)
            let newName = "cover-\(UUID().uuidString).jpg"
            if (try? FileManager.default.copyItem(at: from, to: dir.appendingPathComponent(newName))) != nil {
                copy.customCoverFilename = newName
            }
        }
        playlists.insert(copy, at: 0)
        save()
        return copy.id
    }

    
    private func clone(_ t: Track, into dest: UUID, move: Bool) -> Track {
        var c = t
        c.id = UUID()
        let fm = FileManager.default
        func transfer(_ from: URL?) -> String? {
            guard let from, fm.fileExists(atPath: from.path) else { return nil }
            let dir = AudioPaths.ensureDirectory(for: dest)
            let ext = from.pathExtension
            let name = ext.isEmpty ? UUID().uuidString : "\(UUID().uuidString).\(ext)"
            do {
                if move { try fm.moveItem(at: from, to: dir.appendingPathComponent(name)) }
                else { try fm.copyItem(at: from, to: dir.appendingPathComponent(name)) }
                return name
            } catch { return nil }
        }
        c.localFilename = transfer(AudioPaths.url(for: t))
        c.coverFilename = transfer(AudioPaths.coverURL(for: t))
        if let sourceArtwork = AudioPaths.trackArtworkURL(for: t),
           fm.fileExists(atPath: sourceArtwork.path) {
            do {
                try fm.createDirectory(at: AudioPaths.trackArtworkDirectory, withIntermediateDirectories: true)
                let filename = "track-\(UUID().uuidString).jpg"
                let destination = AudioPaths.trackArtworkDirectory.appendingPathComponent(filename)
                if move { try fm.moveItem(at: sourceArtwork, to: destination) }
                else { try fm.copyItem(at: sourceArtwork, to: destination) }
                c.customArtworkFilename = filename
            } catch {
                c.customArtworkFilename = nil
            }
        }
        c.folder = (c.localFilename != nil || c.coverFilename != nil) ? dest.uuidString : nil
        return c
    }

    

    func isFavorite(_ track: Track) -> Bool {
        playlist(id: Self.favoritesID)?.tracks.contains { $0.favoriteKey == track.favoriteKey } ?? false
    }

    func toggleFavorite(_ track: Track) {
        if playlist(id: Self.favoritesID) == nil {
            var fav = Playlist(title: "Избранное")
            fav.id = Self.favoritesID
            playlists.insert(fav, at: 0)
        }
        guard let fav = playlist(id: Self.favoritesID) else { return }
        if let existing = fav.tracks.first(where: { $0.favoriteKey == track.favoriteKey }) {
            Self.removeFiles(of: existing)
            mutate(Self.favoritesID) { $0.tracks.removeAll { $0.id == existing.id } }
        } else {
            var copy = clone(track, into: Self.favoritesID, move: false)
            copy.addedManually = true
            mutate(Self.favoritesID) { $0.tracks.insert(copy, at: 0) }
        }
    }

    

    func markDownloaded(trackID: UUID, in id: UUID, filename: String, coverFilename: String? = nil) {
        mutate(id) { p in
            guard let i = p.tracks.firstIndex(where: { $0.id == trackID }) else { return }
            p.tracks[i].localFilename = filename
            p.tracks[i].folder = id.uuidString
            if p.tracks[i].coverFilename == nil, let coverFilename { p.tracks[i].coverFilename = coverFilename }
            p.tracks[i].isOfflineDownload = true
        }
    }

    
    @discardableResult
    func removeDownload(trackID: UUID, in id: UUID) -> Bool {
        var removed = false
        mutate(id) { playlist in
            guard let index = playlist.tracks.firstIndex(where: { $0.id == trackID }),
                  Self.isOfflineTrack(playlist.tracks[index]) else { return }
            if let audioURL = AudioPaths.url(for: playlist.tracks[index]),
               FileManager.default.fileExists(atPath: audioURL.path) {
                do { try FileManager.default.removeItem(at: audioURL) }
                catch { return }
            }
            playlist.tracks[index].localFilename = nil
            playlist.tracks[index].folder = nil
            playlist.tracks[index].isOfflineDownload = nil
            removed = true
        }
        return removed
    }

    
    @discardableResult
    func removeDownloads(in id: UUID) -> Int {
        var removed = 0
        mutate(id) { playlist in
            for index in playlist.tracks.indices where Self.isOfflineTrack(playlist.tracks[index]) {
                if let audioURL = AudioPaths.url(for: playlist.tracks[index]),
                   FileManager.default.fileExists(atPath: audioURL.path) {
                    do { try FileManager.default.removeItem(at: audioURL) }
                    catch { continue }
                }
                playlist.tracks[index].localFilename = nil
                playlist.tracks[index].folder = nil
                playlist.tracks[index].isOfflineDownload = nil
                removed += 1
            }
        }
        return removed
    }

    private static func isOfflineTrack(_ track: Track) -> Bool {
        track.localFilename != nil
            && (track.isOfflineDownload == true || track.vkAudioId != nil || track.source == .yandex || track.source == .spotify)
    }

    

    struct SyncResult {
        var added: Int
        var removed: Int
    }

    
    @discardableResult
    func importLink(_ link: String) async throws -> UUID {
        if AppleMusicURL.isPlaylist(link) { return try await importAppleMusicPlaylist(url: link) }
        if AppleMusicURL.isSong(link) {
            let id = singlesPlaylistID()
            _ = try await addTrackByLink(link, to: id)
            return id
        }
        let expanded = await VKURL.expandShort(link)
        if YandexURL.isPlaylist(expanded) { return try await importYandexPlaylist(url: expanded) }
        if YandexURL.isTrack(expanded) {
            let id = singlesPlaylistID()
            _ = try await addTrackByLink(expanded, to: id)
            return id
        }
        if VKURL.parsePlaylist(expanded) != nil { return try await importVKPlaylist(url: expanded) }
        if VKURL.parseTrack(expanded) != nil {
            let id = singlesPlaylistID()
            _ = try await addTrackByLink(expanded, to: id)
            return id
        }
        throw AppError(message: "Не удалось распознать ссылку на трек или плейлист VK, Яндекс Музыки или Apple Music.")
    }

    private func singlesPlaylistID() -> UUID {
        if let p = playlists.first(where: { $0.isSinglesBucket == true }) { return p.id }
        let id = createLocalPlaylist(title: "Отдельные треки")
        mutate(id) { $0.isSinglesBucket = true }
        return id
    }

    
    func importLocalTracks(_ urls: [URL]) async -> Int {
        await addLocalFiles(urls, to: singlesPlaylistID())
    }

    
    func addTrackByLink(_ link: String, to id: UUID) async throws -> Bool {
        let track: Track
        if AppleMusicURL.isSong(link) {
            track = try await AppleMusicClient.shared.fetchSong(url: link)
        } else {
            let expanded = await VKURL.expandShort(link)
            if YandexURL.isTrack(expanded) {
                track = try await YandexClient.shared.fetchTrack(url: expanded)
            } else {
                track = try await VKClient.shared.fetchTrack(url: expanded)
            }
        }
        guard let p = playlist(id: id) else { throw AppError(message: "Плейлист не найден.") }
        if let key = track.identityKey, p.tracks.contains(where: { $0.identityKey == key }) { return false }
        mutate(id) { $0.tracks.insert(track, at: 0) }
        return true
    }

    @discardableResult
    func importVKPlaylist(url: String) async throws -> UUID {
        guard let ref = VKURL.parsePlaylist(url) else {
            throw AppError(message: "Не похоже на ссылку на плейлист VK.")
        }
        let canonical = VKURL.canonicalPlaylist(ref)
        
        if let existing = playlists.first(where: {
            guard let s = $0.sourceURL, let r = VKURL.parsePlaylist(s) else { return false }
            return r.owner == ref.owner && r.id == ref.id
        }) {
            _ = try await syncPlaylist(id: existing.id)
            return existing.id
        }
        let (title, coverURL, tracks) = try await VKClient.shared.fetchPlaylist(url: canonical)
        let playlist = Playlist(title: title, sourceURL: canonical, tracks: tracks, lastSyncedAt: Date(), coverURL: coverURL)
        playlists.insert(playlist, at: 0)
        save()
        return playlist.id
    }

    @discardableResult
    func importYandexPlaylist(url: String) async throws -> UUID {
        let key = YandexURL.playlistKey(url)
        if let key, let existing = playlists.first(where: { $0.sourceURL.flatMap(YandexURL.playlistKey) == key }) {
            _ = try await syncPlaylist(id: existing.id)
            return existing.id
        }
        let (title, tracks) = try await YandexClient.shared.fetchPlaylist(url: url)
        let playlist = Playlist(title: title, sourceURL: url.trimmingCharacters(in: .whitespacesAndNewlines),
                                tracks: tracks, lastSyncedAt: Date())
        playlists.insert(playlist, at: 0)
        save()
        autoMatchFromLibrary(id: playlist.id)
        return playlist.id
    }

    
    @discardableResult
    func importSpotifyPlaylist(_ remote: SpotifyAccountPlaylist) async throws -> UUID {
        let tracks = try await SpotifyClient.shared.fetchPlaylist(remote)
        if let existing = playlists.first(where: { $0.spotifyID == remote.id }) {
            mutate(existing.id) { playlist in
                let old = playlist.tracks.reduce(into: [String: Track]()) { result, track in
                    if let id = track.spotifyID { result[id] = track }
                }
                playlist.tracks = tracks.map { incoming in
                    guard let previous = old[incoming.spotifyID ?? ""] else { return incoming }
                    var merged = incoming
                    merged.localFilename = previous.localFilename
                    merged.folder = previous.folder
                    merged.coverFilename = previous.coverFilename
                    merged.customArtworkFilename = previous.customArtworkFilename
                    merged.isOfflineDownload = previous.isOfflineDownload
                    return merged
                }
                playlist.title = remote.title
                playlist.sourceURL = "https://open.spotify.com/playlist/\(remote.id)"
                playlist.lastSyncedAt = Date()
            }
            return existing.id
        }
        let playlist = Playlist(title: remote.title,
                                sourceURL: "https://open.spotify.com/playlist/\(remote.id)",
                                tracks: tracks, lastSyncedAt: Date(), spotifyID: remote.id)
        playlists.insert(playlist, at: 0)
        save()
        return playlist.id
    }

    
    @discardableResult
    func importSpotifySavedTracks() async throws -> UUID {
        let id = "spotify-saved-tracks"
        let tracks = try await SpotifyClient.shared.fetchSavedTracks()
        guard !tracks.isEmpty else { throw AppError(message: "В сохранённых треках Spotify ничего не найдено.") }
        if let existing = playlists.first(where: { $0.spotifyID == id }) {
            mutate(existing.id) { playlist in
                let old = playlist.tracks.reduce(into: [String: Track]()) { result, track in
                    if let id = track.spotifyID { result[id] = track }
                }
                playlist.tracks = tracks.map { incoming in
                    guard let previous = old[incoming.spotifyID ?? ""] else { return incoming }
                    var merged = incoming
                    merged.localFilename = previous.localFilename
                    merged.folder = previous.folder
                    merged.coverFilename = previous.coverFilename
                    merged.customArtworkFilename = previous.customArtworkFilename
                    merged.isOfflineDownload = previous.isOfflineDownload
                    return merged
                }
                playlist.lastSyncedAt = Date()
            }
            return existing.id
        }
        let playlist = Playlist(title: "Медиатека Spotify",
                                sourceURL: "https://open.spotify.com/collection/tracks",
                                tracks: tracks, lastSyncedAt: Date(), spotifyID: id)
        playlists.insert(playlist, at: 0)
        save()
        return playlist.id
    }


    private static let appleMusicLibrarySongsID = "library-songs"

    private func existingAppleMusicPlaylist(id: String, url: String?) -> Playlist? {
        if let exact = playlists.first(where: { $0.appleMusicID == id }) { return exact }
        guard let url,
              case .playlist(let catalogID) = AppleMusicURL.parse(url) else { return nil }
        return playlists.first { playlist in
            if playlist.appleMusicID == catalogID { return true }
            guard let source = playlist.sourceURL,
                  case .playlist(let sourceID) = AppleMusicURL.parse(source) else { return false }
            return sourceID == catalogID
        }
    }

    @discardableResult
    func importAppleMusicPlaylist(url: String) async throws -> UUID {
        let imported = try await AppleMusicClient.shared.fetchPlaylist(url: url)
        if let existing = existingAppleMusicPlaylist(id: imported.id, url: imported.url) {
            _ = try await syncPlaylist(id: existing.id)
            return existing.id
        }
        let playlist = Playlist(
            title: imported.title,
            sourceURL: imported.url,
            tracks: imported.tracks,
            lastSyncedAt: Date(),
            appleMusicID: imported.id
        )
        playlists.insert(playlist, at: 0)
        save()
        return playlist.id
    }

    @discardableResult
    func importAppleMusicLibraryPlaylist(id: String) async throws -> UUID {
        let imported = try await AppleMusicClient.shared.fetchLibraryPlaylist(id: id)
        if let existing = existingAppleMusicPlaylist(id: imported.id, url: imported.url) {
            _ = try await syncPlaylist(id: existing.id)
            return existing.id
        }
        let playlist = Playlist(
            title: imported.title,
            sourceURL: imported.url,
            tracks: imported.tracks,
            lastSyncedAt: Date(),
            appleMusicID: imported.id
        )
        playlists.insert(playlist, at: 0)
        save()
        return playlist.id
    }

    @discardableResult
    func importAppleMusicLibrarySongs() async throws -> UUID {
        if let existing = playlists.first(where: { $0.appleMusicID == Self.appleMusicLibrarySongsID }) {
            _ = try await syncPlaylist(id: existing.id)
            return existing.id
        }
        let tracks = try await AppleMusicClient.shared.fetchLibrarySongs()
        guard !tracks.isEmpty else {
            throw AppError(message: "В медиатеке Apple Music не найдено песен для импорта.")
        }
        let playlist = Playlist(
            title: "Медиатека Apple Music",
            tracks: tracks,
            lastSyncedAt: Date(),
            appleMusicID: Self.appleMusicLibrarySongsID
        )
        playlists.insert(playlist, at: 0)
        save()
        return playlist.id
    }

    func setRemoveMissing(_ value: Bool, id: UUID) {
        mutate(id) { $0.removeMissingOnSync = value }
    }

    
    
    
    func syncPlaylist(id: UUID, matchSourceOrder: Bool = false) async throws -> SyncResult {
        guard let p = playlist(id: id) else {
            throw AppError(message: "Плейлист не найден.")
        }
        let remote: [Track]
        if let spotifyID = p.spotifyID {
            if spotifyID == "spotify-saved-tracks" {
                remote = try await SpotifyClient.shared.fetchSavedTracks()
            } else {
                let source = SpotifyAccountPlaylist(id: spotifyID, title: p.title,
                                                    trackCount: p.tracks.count, coverURL: nil)
                remote = try await SpotifyClient.shared.fetchPlaylist(source)
            }
        } else if let appleMusicID = p.appleMusicID {
            if appleMusicID == Self.appleMusicLibrarySongsID {
                remote = try await AppleMusicClient.shared.fetchLibrarySongs()
            } else {
                remote = try await AppleMusicClient.shared.fetchLibraryPlaylist(id: appleMusicID).tracks
            }
        } else if let url = p.sourceURL, YandexURL.isPlaylist(url) {
            remote = try await YandexClient.shared.fetchPlaylist(url: url).tracks
        } else if let url = p.sourceURL {
            remote = try await VKClient.shared.fetchPlaylist(url: url).tracks
        } else {
            throw AppError(message: "У этого плейлиста нет источника для обновления.")
        }
        var result = SyncResult(added: 0, removed: 0)
        mutate(id) { pl in
            let remoteKeys = Set(remote.compactMap { $0.identityKey })

            
            if pl.removeMissingOnSync == true {
                let gone = pl.tracks.filter { t in
                    guard let k = t.identityKey, t.addedManually != true else { return false }
                    return !remoteKeys.contains(k)
                }
                gone.forEach { Self.removeFiles(of: $0) }
                let goneIDs = Set(gone.map { $0.id })
                pl.tracks.removeAll { goneIDs.contains($0.id) }
                result.removed = gone.count
            }

            
            let localKeys = Set(pl.tracks.compactMap { $0.identityKey })
            var pending: [String: [Track]] = [:]   
            var leading: [Track] = []              
            var lastKnown: String?
            for r in remote {
                guard let key = r.identityKey else { continue }
                if localKeys.contains(key) {
                    lastKnown = key
                } else if let anchor = lastKnown {
                    pending[anchor, default: []].append(r)
                    result.added += 1
                } else {
                    leading.append(r)
                    result.added += 1
                }
            }
            if !pending.isEmpty || !leading.isEmpty {
                var merged = leading
                for t in pl.tracks {
                    merged.append(t)
                    if let k = t.identityKey, let after = pending[k] {
                        merged.append(contentsOf: after)
                        pending[k] = nil   
                    }
                }
                pl.tracks = merged
            }

            
            if matchSourceOrder {
                var order: [String: Int] = [:]
                for (i, r) in remote.enumerated() { if let k = r.identityKey, order[k] == nil { order[k] = i } }
                let inSource = pl.tracks.enumerated().filter { $0.element.identityKey.flatMap { order[$0] } != nil }
                    .sorted { a, b in
                        let x = order[a.element.identityKey!]!, y = order[b.element.identityKey!]!
                        return x == y ? a.offset < b.offset : x < y
                    }.map { $0.element }
                let others = pl.tracks.filter { $0.identityKey.flatMap { order[$0] } == nil }
                pl.tracks = inSource + others
            }
            pl.lastSyncedAt = Date()
        }
        if p.appleMusicID == nil, let url = p.sourceURL, YandexURL.isPlaylist(url) { autoMatchFromLibrary(id: id) }
        return result
    }

    

    func linkVKTrack(trackID: UUID, in id: UUID, url: String) async throws {
        guard playlist(id: id)?.tracks.first(where: { $0.id == trackID })?.source != .appleMusic else {
            throw AppError(message: "Треки Apple Music нельзя связывать с аудио других источников.")
        }
        let expanded = await VKURL.expandShort(url)
        let vk = try await VKClient.shared.fetchTrack(url: expanded)
        mutate(id) { p in
            guard let i = p.tracks.firstIndex(where: { $0.id == trackID }) else { return }
            p.tracks[i].vkAudioId = vk.vkAudioId
            if p.tracks[i].duration == 0 { p.tracks[i].duration = vk.duration }
            if p.tracks[i].coverURL == nil { p.tracks[i].coverURL = vk.coverURL }
        }
    }

    func linkFile(trackID: UUID, in id: UUID, url: URL) async -> Bool {
        guard playlist(id: id)?.tracks.first(where: { $0.id == trackID })?.source != .appleMusic else {
            lastLocalImportError = "Треки Apple Music нельзя связывать с локальными аудиофайлами."
            return false
        }
        let file: ImportedFile
        do {
            file = try await importFile(url, into: id)
            lastLocalImportError = nil
        } catch {
            lastLocalImportError = "\(url.lastPathComponent): \(error.localizedDescription)"
            return false
        }
        mutate(id) { p in
            guard let i = p.tracks.firstIndex(where: { $0.id == trackID }) else { return }
            p.tracks[i].localFilename = file.filename
            p.tracks[i].folder = id.uuidString
            if p.tracks[i].duration == 0 { p.tracks[i].duration = Int(file.seconds) }
            if p.tracks[i].coverFilename == nil { p.tracks[i].coverFilename = file.cover }
        }
        return true
    }

    

    private struct ImportedFile {
        let filename: String
        let title: String?
        let artist: String?
        let seconds: Double
        let cover: String?
    }

    private func importFile(_ url: URL, into id: UUID) async throws -> ImportedFile {
        let dir = AudioPaths.ensureDirectory(for: id)
        let scoped = url.startAccessingSecurityScopedResource()
        defer { if scoped { url.stopAccessingSecurityScopedResource() } }

        let ext = url.pathExtension.isEmpty ? "mp3" : url.pathExtension
        let filename = "\(UUID().uuidString).\(ext)"
        let dest = dir.appendingPathComponent(filename)

        
        
        
        do {
            let coordinator = NSFileCoordinator(filePresenter: nil)
            var coordinationError: NSError?
            var copyError: Error?
            coordinator.coordinate(readingItemAt: url, options: [], error: &coordinationError) { readableURL in
                do {
                    try FileManager.default.copyItem(at: readableURL, to: dest)
                } catch {
                    copyError = error
                }
            }
            if let coordinationError { throw coordinationError }
            if let copyError { throw copyError }
        } catch {
            try? FileManager.default.removeItem(at: dest)
            throw error
        }

        let asset = AVURLAsset(url: dest)
        let meta = (try? await asset.load(.commonMetadata)) ?? []
        let title = await Self.string(.commonIdentifierTitle, in: meta)
        let artist = await Self.string(.commonIdentifierArtist, in: meta)
        let seconds = (try? await asset.load(.duration))?.seconds ?? 0

        var coverName: String?
        if let item = AVMetadataItem.metadataItems(from: meta, filteredByIdentifier: .commonIdentifierArtwork).first,
           let data = try? await item.load(.dataValue), UIImage(data: data) != nil {
            let name = "\(UUID().uuidString).cover"
            if (try? data.write(to: dir.appendingPathComponent(name))) != nil { coverName = name }
        }
        return ImportedFile(filename: filename, title: title, artist: artist,
                            seconds: seconds.isFinite ? seconds : 0, cover: coverName)
    }

    func addLocalFiles(_ urls: [URL], to id: UUID) async -> Int {
        var added: [Track] = []
        var failures: [String] = []
        for (i, url) in urls.enumerated() {
            busy = BusyState(title: "Импорт файлов: \(i + 1) из \(urls.count)",
                             fraction: Double(i) / Double(max(urls.count, 1)))
            do {
                let f = try await importFile(url, into: id)
                added.append(Track(
                    source: .local,
                    artist: f.artist ?? "Неизвестный исполнитель",
                    title: f.title ?? url.deletingPathExtension().lastPathComponent,
                    duration: Int(f.seconds),
                    localFilename: f.filename,
                    folder: id.uuidString,
                    coverFilename: f.cover))
            } catch {
                failures.append("\(url.lastPathComponent): \(error.localizedDescription)")
            }
        }
        busy = nil
        lastLocalImportError = failures.isEmpty ? nil : failures.prefix(3).joined(separator: "\n")
        if !added.isEmpty { mutate(id) { $0.tracks.insert(contentsOf: added, at: 0) } }
        return added.count
    }

    
    func importFolders(_ roots: [URL]) async -> (playlists: Int, tracks: Int) {
        var playlistCount = 0
        var trackCount = 0
        for root in roots {
            let scoped = root.startAccessingSecurityScopedResource()
            defer { if scoped { root.stopAccessingSecurityScopedResource() } }
            busy = BusyState(title: "Сканирую «\(root.lastPathComponent)»…", fraction: nil)
            let groups = await Task.detached { FolderScanner.scan(root) }.value
            for group in groups {
                let id = createLocalPlaylist(title: group.name)
                let n = await addLocalFiles(group.files, to: id)
                if n == 0 {
                    playlists.removeAll { $0.id == id }
                    try? FileManager.default.removeItem(at: AudioPaths.directory(for: id))
                    save()
                } else {
                    playlistCount += 1
                    trackCount += n
                }
            }
        }
        busy = nil
        return (playlistCount, trackCount)
    }

    private static func string(_ identifier: AVMetadataIdentifier, in items: [AVMetadataItem]) async -> String? {
        guard let item = AVMetadataItem.metadataItems(from: items, filteredByIdentifier: identifier).first,
              let value = try? await item.load(.stringValue) else { return nil }
        let trimmed = value.trimmingCharacters(in: .whitespacesAndNewlines)
        return trimmed.isEmpty ? nil : trimmed
    }

    

    
    
    @discardableResult
    func autoMatchFromLibrary(id: UUID) -> Int {
        guard let target = playlist(id: id) else { return 0 }
        let missing = target.tracks.filter { !$0.isPlayable && $0.source != .appleMusic }
        guard !missing.isEmpty else { return 0 }

        var strict: [String: Track] = [:]
        var relaxed: [String: [Track]] = [:]
        var strictLocal: [String: Track] = [:]
        var relaxedLocal: [String: [Track]] = [:]
        for p in playlists where p.id != id {
            for t in p.tracks where t.isPlayable {
                let sk = TrackMatcher.strictKey(artist: t.artist, title: t.title)
                if strict[sk] == nil || (strict[sk]?.localFilename == nil && t.localFilename != nil) { strict[sk] = t }
                relaxed[TrackMatcher.relaxedKey(artist: t.artist, title: t.title), default: []].append(t)
                if t.localFilename != nil {
                    if strictLocal[sk] == nil { strictLocal[sk] = t }
                    relaxedLocal[TrackMatcher.relaxedKey(artist: t.artist, title: t.title), default: []].append(t)
                }
            }
        }

        var found: [(UUID, Track)] = []
        for m in missing {
            let strictCandidates = m.source == .spotify ? strictLocal : strict
            let relaxedCandidates = m.source == .spotify ? relaxedLocal : relaxed
            var candidate = strictCandidates[TrackMatcher.strictKey(artist: m.artist, title: m.title)]
            if let c = candidate, !TrackMatcher.close(m.duration, Double(c.duration), tolerance: 6) { candidate = nil }
            if candidate == nil {
                candidate = relaxedCandidates[TrackMatcher.relaxedKey(artist: m.artist, title: m.title)]?
                    .first { TrackMatcher.close(m.duration, Double($0.duration), tolerance: 3) }
            }
            if let c = candidate { found.append((m.id, c)) }
        }
        guard !found.isEmpty else { return 0 }

        
        var prepared: [(UUID, Track)] = []
        for (trackID, c) in found {
            prepared.append((trackID, c.localFilename != nil ? clone(c, into: id, move: false) : c))
        }
        mutate(id) { p in
            for (trackID, c) in prepared {
                guard let i = p.tracks.firstIndex(where: { $0.id == trackID }) else { continue }
                if let vk = c.vkAudioId { p.tracks[i].vkAudioId = vk }
                if c.localFilename != nil {
                    p.tracks[i].localFilename = c.localFilename
                    p.tracks[i].folder = id.uuidString
                    if p.tracks[i].coverFilename == nil { p.tracks[i].coverFilename = c.coverFilename }
                }
                if p.tracks[i].duration == 0 { p.tracks[i].duration = c.duration }
                if p.tracks[i].coverURL == nil { p.tracks[i].coverURL = c.coverURL }
            }
        }
        return prepared.count
    }

    
    func matchFolder(_ roots: [URL], to id: UUID) async -> (matched: Int, total: Int) {
        guard let target = playlist(id: id) else { return (0, 0) }
        let missing = target.tracks.filter { !$0.isPlayable && $0.source != .appleMusic }
        guard !missing.isEmpty else { return (0, 0) }

        var scoped: [URL] = []
        for root in roots where root.startAccessingSecurityScopedResource() { scoped.append(root) }
        defer { scoped.forEach { $0.stopAccessingSecurityScopedResource() } }

        var files: [URL] = []
        for root in roots {
            busy = BusyState(title: "Сканирую «\(root.lastPathComponent)»…", fraction: nil)
            let groups = await Task.detached { FolderScanner.scan(root) }.value
            files += groups.flatMap { $0.files }
        }

        struct FileInfo { let url: URL; let seconds: Double }
        var strict: [String: [FileInfo]] = [:]
        var relaxed: [String: [FileInfo]] = [:]
        var byTitle: [String: [FileInfo]] = [:]
        for (i, url) in files.enumerated() {
            busy = BusyState(title: "Читаю теги: \(i + 1) из \(files.count)",
                             fraction: Double(i) / Double(max(files.count, 1)))
            let asset = AVURLAsset(url: url)
            let meta = (try? await asset.load(.commonMetadata)) ?? []
            var title = await Self.string(.commonIdentifierTitle, in: meta)
            var artist = await Self.string(.commonIdentifierArtist, in: meta)
            let seconds = (try? await asset.load(.duration))?.seconds ?? 0
            if title == nil || artist == nil {
                let guess = TrackMatcher.fromFilename(url)
                if title == nil { title = guess.title }
                if artist == nil, !guess.artist.isEmpty { artist = guess.artist }
            }
            let info = FileInfo(url: url, seconds: seconds.isFinite ? seconds : 0)
            let a = artist ?? "", tt = title ?? ""
            strict[TrackMatcher.strictKey(artist: a, title: tt), default: []].append(info)
            relaxed[TrackMatcher.relaxedKey(artist: a, title: tt), default: []].append(info)
            byTitle[TrackMatcher.relaxedTitle(tt), default: []].append(info)
        }

        var matched = 0
        for (i, m) in missing.enumerated() {
            busy = BusyState(title: "Сопоставляю: \(i + 1) из \(missing.count)",
                             fraction: Double(i) / Double(max(missing.count, 1)))
            var pick = strict[TrackMatcher.strictKey(artist: m.artist, title: m.title)]?
                .first { TrackMatcher.close(m.duration, $0.seconds, tolerance: 6) }
            if pick == nil {
                pick = relaxed[TrackMatcher.relaxedKey(artist: m.artist, title: m.title)]?
                    .first { TrackMatcher.close(m.duration, $0.seconds, tolerance: 3) }
            }
            if pick == nil, let list = byTitle[TrackMatcher.relaxedTitle(m.title)], list.count == 1,
               TrackMatcher.close(m.duration, list[0].seconds, tolerance: 3), m.duration > 0 {
                pick = list[0]   
            }
            if let pick, await linkFile(trackID: m.id, in: id, url: pick.url) { matched += 1 }
        }
        busy = nil
        return (matched, missing.count)
    }

    

    func search(_ query: String, limit: Int = 120) -> [SearchHit] {
        let q = query.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !q.isEmpty else { return [] }
        var hits: [SearchHit] = []
        for p in orderedPlaylists {
            for t in p.tracks where t.title.localizedCaseInsensitiveContains(q) || t.artist.localizedCaseInsensitiveContains(q) {
                hits.append(SearchHit(track: t, playlistID: p.id, playlistTitle: p.title))
                if hits.count >= limit { return hits }
            }
        }
        return hits
    }
}
