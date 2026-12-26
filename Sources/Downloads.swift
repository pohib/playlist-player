import Foundation
@preconcurrency import AVFoundation

enum FileDownloader {
    static func download(_ url: URL, to dest: URL) async throws {
        var req = URLRequest(url: url)
        req.setValue(VKClient.userAgent, forHTTPHeaderField: "User-Agent")
        req.setValue("https://vk.ru/", forHTTPHeaderField: "Referer")
        let (tmp, response) = try await URLSession.shared.download(for: req)
        let fm = FileManager.default
        guard let http = response as? HTTPURLResponse, (200..<300).contains(http.statusCode) else {
            try? fm.removeItem(at: tmp)
            throw AppError(message: "Не удалось скачать трек (ошибка HTTP).")
        }
        try fm.createDirectory(at: dest.deletingLastPathComponent(), withIntermediateDirectories: true)
        try? fm.removeItem(at: dest)
        try fm.moveItem(at: tmp, to: dest)
    }

    
    
    static func downloadAudio(_ url: URL, to dest: URL) async throws {
        if url.absoluteString.lowercased().contains(".m3u8") {
            try FileManager.default.createDirectory(at: dest.deletingLastPathComponent(), withIntermediateDirectories: true)
            try? FileManager.default.removeItem(at: dest)
            let asset = AVURLAsset(url: url, options: [
                "AVURLAssetHTTPHeaderFieldsKey": ["User-Agent": "Yandex-Music-API"]
            ])
            guard let exporter = AVAssetExportSession(asset: asset, presetName: AVAssetExportPresetAppleM4A) else {
                throw AppError(message: "iOS не может экспортировать этот поток для офлайн.")
            }
            exporter.outputURL = dest
            exporter.outputFileType = .m4a
            exporter.shouldOptimizeForNetworkUse = true
            try await withCheckedThrowingContinuation { (continuation: CheckedContinuation<Void, Error>) in
                exporter.exportAsynchronously {
                    switch exporter.status {
                    case .completed: continuation.resume()
                    case .failed, .cancelled:
                        continuation.resume(throwing: exporter.error ?? AppError(message: "Не удалось сохранить аудиопоток."))
                    default:
                        continuation.resume(throwing: AppError(message: "Экспорт аудио завершился без результата."))
                    }
                }
            }
        } else {
            try await download(url, to: dest)
        }
        guard isReadableAudio(dest) else {
            try? FileManager.default.removeItem(at: dest)
            throw AppError(message: "Источник не отдал совместимый аудиофайл: офлайн недоступно.")
        }
    }

    
    static func isReadableAudio(_ url: URL) -> Bool {
        (try? AVAudioFile(forReading: url)) != nil
    }
}


actor StreamCache {
    static let shared = StreamCache()
    private var inflight: [String: Task<URL, Error>] = [:]
    private let maxFiles = 30

    static func fileURL(for audioId: String) -> URL {
        let key = audioId.split(separator: "_").prefix(2).joined(separator: "_")
        return AudioPaths.cacheDirectory.appendingPathComponent("\(key).mp3")
    }

    func fetch(audioId: String, from url: URL) async throws -> URL {
        let dest = Self.fileURL(for: audioId)
        if FileManager.default.fileExists(atPath: dest.path), FileDownloader.isReadableAudio(dest) {
            return dest
        }
        if let running = inflight[audioId] { return try await running.value }
        let task = Task<URL, Error> {
            try await FileDownloader.download(url, to: dest)
            guard FileDownloader.isReadableAudio(dest) else {
                try? FileManager.default.removeItem(at: dest)
                throw AppError(message: "Этот поток нельзя сохранить как файл.")
            }
            return dest
        }
        inflight[audioId] = task
        defer { inflight[audioId] = nil }
        let result = try await task.value
        trim()
        return result
    }

    private func trim() {
        let fm = FileManager.default
        guard let files = try? fm.contentsOfDirectory(at: AudioPaths.cacheDirectory,
                                                      includingPropertiesForKeys: [.contentModificationDateKey])
        else { return }
        func date(_ u: URL) -> Date {
            (try? u.resourceValues(forKeys: [.contentModificationDateKey]).contentModificationDate) ?? .distantPast
        }
        for old in files.sorted(by: { date($0) > date($1) }).dropFirst(maxFiles) {
            try? fm.removeItem(at: old)
        }
    }
}


@MainActor
final class DownloadManager: ObservableObject {
    struct Job {
        var done = 0
        var failed = 0
        var total = 0
        var current = ""
    }

    @Published private(set) var jobs: [UUID: Job] = [:]
    @Published private(set) var results: [UUID: String] = [:]
    private var tasks: [UUID: Task<Void, Never>] = [:]

    func isRunning(_ id: UUID) -> Bool { tasks[id] != nil }

    func start(playlistID id: UUID, library: LibraryStore) {
        guard tasks[id] == nil, let playlist = library.playlist(id: id) else { return }
        let pending = playlist.downloadableTracks.filter { !library.hasFile($0) }
        guard !pending.isEmpty else { return }
        results[id] = nil
        jobs[id] = Job(total: pending.count)

        tasks[id] = Task { [weak self, weak library] in
            var lastError: String?
            for track in pending {
                if Task.isCancelled { break }
                self?.jobs[id]?.current = track.title
                do {
                    let audioURL: URL
                    if let audioId = track.vkAudioId {
                        let info = try await VKClient.shared.streamInfo(audioId: audioId)
                        guard info.format == "mp3" else {
                            throw AppError(message: "VK отдаёт этот трек только потоком HLS: офлайн недоступно.")
                        }
                        audioURL = info.url
                    } else if track.source == .yandex {
                        audioURL = try await YandexClient.shared.audioURL(for: track)
                    } else {
                        throw AppError(message: "Для трека нет доступного источника аудио.")
                    }
                    let isHLS = audioURL.absoluteString.lowercased().contains(".m3u8")
                    let name = "\(track.id.uuidString).\(isHLS && track.source == .yandex && track.vkAudioId == nil ? "m4a" : "mp3")"
                    let dest = AudioPaths.ensureDirectory(for: id).appendingPathComponent(name)
                    try await FileDownloader.downloadAudio(audioURL, to: dest)
                    var coverFilename: String?
                    if track.coverFilename == nil, let raw = track.coverURL, let coverURL = URL(string: raw), coverURL.scheme == "https" {
                        let ext = ["jpg", "jpeg", "png", "webp"].contains(coverURL.pathExtension.lowercased()) ? coverURL.pathExtension.lowercased() : "jpg"
                        let coverName = "\(track.id.uuidString)-cover.\(ext)"
                        let coverDest = AudioPaths.ensureDirectory(for: id).appendingPathComponent(coverName)
                        if (try? await FileDownloader.download(coverURL, to: coverDest)) != nil { coverFilename = coverName }
                    }
                    library?.markDownloaded(trackID: track.id, in: id, filename: name, coverFilename: coverFilename)
                    self?.jobs[id]?.done += 1
                } catch {
                    if Task.isCancelled { break }
                    lastError = error.localizedDescription
                    self?.jobs[id]?.failed += 1
                }
            }
            self?.finish(id, lastError: lastError)
        }
    }

    func cancel(_ id: UUID) {
        tasks[id]?.cancel()
    }

    private func finish(_ id: UUID, lastError: String?) {
        let job = jobs[id]
        jobs[id] = nil
        tasks[id] = nil
        guard let job else { return }
        var text = "Скачано \(job.done) из \(job.total)"
        if job.failed > 0 { text += " · не удалось: \(job.failed)" }
        if let lastError, job.failed > 0 { text += "\n\(lastError)" }
        results[id] = text
    }
}
