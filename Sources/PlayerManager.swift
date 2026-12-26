import Foundation
import AVFoundation
import MediaPlayer
import UIKit
import MusicKit

enum RepeatMode {
    case off, all, one
}


final class PlaybackClock: ObservableObject {
    @Published var currentTime: Double = 0
    @Published var duration: Double = 0
    
    @Published var sleepRemaining: Double?
}

@MainActor
final class PlayerManager: ObservableObject {
    
    @Published private(set) var queue: [Track] = []
    @Published private(set) var position = 0
    @Published private(set) var currentTrack: Track?
    @Published private(set) var isPlaying = false {
        didSet {
            if oldValue != isPlaying { rescheduleTickTimer() }
        }
    }
    @Published private(set) var isLoading = false
    
    @Published private(set) var fxAvailable = true
    @Published var errorMessage: String?
    
    @Published var playbackRate: Float = 1.0 {
        didSet { if !isAppleMusicActive { active.rate = playbackRate } }
    }
    @Published var volume: Double = UserDefaults.standard.object(forKey: "player.volume") as? Double ?? 1.0 {
        didSet {
            let normalized = min(1, max(0, volume))
            if normalized != volume { volume = normalized }
            scheduleVolumeSave()
            if !isAppleMusicActive { active.volume = Float(normalized) }
        }
    }
    @Published private(set) var volumeAvailable = true
    
    @Published private(set) var sleepAfterTrack = false
    @Published private(set) var sleepTimerMinutes: Int?
    @Published private(set) var recentlyPlayed: [Track] = []
    @Published private(set) var weeklyListeningSeconds: Double = 0
    @Published private(set) var weeklyTrackCount = 0
    @Published var repeatMode: RepeatMode = .off
    @Published var shuffle = false {
        didSet { if oldValue != shuffle { applyShuffle() } }
    }

    let clock = PlaybackClock()

    private enum Playable {
        case file(URL)
        case hls(URL)
    }

    private let engineBackend: EngineBackend
    private let streamBackend = StreamBackend()
    private let appleMusicPlayer = ApplicationMusicPlayer.shared
    private var isAppleMusicActive = false
    // Command intent is authoritative while AVFoundation/MusicKit catches up.
    private var playbackIntent = false
    private var lastApplePlaybackStatus: MusicKit.MusicPlayer.PlaybackStatus = .stopped
    private var active: PlaybackBackend
    private var originalQueue: [Track] = []
    private var loadTask: Task<Void, Never>?
    private var prefetchTask: Task<Void, Never>?
    private var timer: Timer?
    private var artwork: MPMediaItemArtwork?
    private var lastNowPlayingUpdate = Date.distantPast
    private var failureStreak = 0
    private var loaded = false
    private var sleepDeadline: Date?
    private struct ListeningRecord: Codable {
        var track: Track
        var playedAt: Date
        var listenedSeconds: Double
    }
    private var listeningHistory: [ListeningRecord] = []
    private var recordedTrackID: UUID?
    private var lastHistoryTick = Date()
    private var lastHistorySave = Date.distantPast
    private let listeningHistoryKey = "player.listeningHistory.v1"
    private var pendingVolumeSave: DispatchWorkItem?
    private var volumeSaveObserver: NSObjectProtocol?

    init() {
        let engine = EngineBackend(eq: EqualizerModel.shared, spectrum: SpectrumModel.shared)
        engineBackend = engine
        active = engine
        engine.volume = Float(volume)

        let session = AVAudioSession.sharedInstance()
        try? session.setCategory(.playback, mode: .default)
        try? session.setActive(true)

        for backend in [engine as PlaybackBackend, streamBackend] {
            backend.onEnded = { [weak self] in Task { @MainActor in self?.trackEnded() } }
            backend.onFailed = { [weak self] message in Task { @MainActor in self?.playbackFailed(message) } }
        }

        rescheduleTickTimer()

        NotificationCenter.default.addObserver(forName: AVAudioSession.interruptionNotification,
                                               object: nil, queue: .main) { [weak self] note in
            guard let raw = note.userInfo?[AVAudioSessionInterruptionTypeKey] as? UInt,
                  AVAudioSession.InterruptionType(rawValue: raw) == .ended,
                  let optRaw = note.userInfo?[AVAudioSessionInterruptionOptionKey] as? UInt,
                  AVAudioSession.InterruptionOptions(rawValue: optRaw).contains(.shouldResume) else { return }
            Task { @MainActor in self?.resume() }
        }
        NotificationCenter.default.addObserver(forName: AVAudioSession.routeChangeNotification,
                                               object: nil, queue: .main) { [weak self] note in
            guard let raw = note.userInfo?[AVAudioSessionRouteChangeReasonKey] as? UInt,
                  AVAudioSession.RouteChangeReason(rawValue: raw) == .oldDeviceUnavailable else { return }
            Task { @MainActor in self?.pauseNow() }
        }
        volumeSaveObserver = NotificationCenter.default.addObserver(
            forName: UIApplication.willResignActiveNotification,
            object: nil,
            queue: .main
        ) { [weak self] _ in
            Task { @MainActor in
                self?.flushPendingVolumeSave()
            }
        }
        loadListeningHistory()
        setupRemoteCommands()
    }

    deinit {
        pendingVolumeSave?.cancel()
        if let volumeSaveObserver {
            NotificationCenter.default.removeObserver(volumeSaveObserver)
        }
    }

    /// Keep the audio mixer responsive during slider drags while coalescing
    /// synchronous preference writes until the user settles on a volume.
    private func scheduleVolumeSave() {
        pendingVolumeSave?.cancel()
        let work = DispatchWorkItem { [weak self] in
            guard let self else { return }
            self.pendingVolumeSave = nil
            UserDefaults.standard.set(self.volume, forKey: "player.volume")
        }
        pendingVolumeSave = work
        DispatchQueue.main.asyncAfter(deadline: .now() + 0.2, execute: work)
    }

    private func flushPendingVolumeSave() {
        guard pendingVolumeSave != nil else { return }
        pendingVolumeSave?.cancel()
        pendingVolumeSave = nil
        UserDefaults.standard.set(volume, forKey: "player.volume")
    }

    

    func play(_ tracks: [Track], startAt index: Int) {
        guard tracks.indices.contains(index) else { return }
        failureStreak = 0
        originalQueue = tracks
        if shuffle {
            var rest = tracks
            let first = rest.remove(at: index)
            rest.shuffle()
            queue = [first] + rest
            position = 0
        } else {
            queue = tracks
            position = index
        }
        startCurrent()
    }

    func togglePlay() {
        guard currentTrack != nil else { return }
        // The system may show Play while an old command intent is still being
        // reconciled. The published player state is updated synchronously by
        // pauseNow()/resume(), so use it to choose the next user action.
        if isPlaying {
            pauseNow()
        } else {
            resume()
        }
    }

    private func resume() {
        guard currentTrack != nil else { return }
        playbackIntent = true
        if !loaded && !isLoading { startCurrent(); return }
        if isAppleMusicActive {
            Task {
                do {
                    try await appleMusicPlayer.play()
                    isPlaying = appleMusicPlayer.state.playbackStatus == .playing
                    updateNowPlaying()
                } catch { playbackFailed(error.localizedDescription) }
            }
            return
        }
        active.play()
        isPlaying = active.isPlaying
        updateNowPlaying()
    }

    private func pauseNow() {
        playbackIntent = false
        persistListeningHistory()
        refreshListeningSummary()
        if isAppleMusicActive {
            appleMusicPlayer.pause()
            isPlaying = false
            updateNowPlaying()
            return
        }
        active.pause()
        isPlaying = false
        updateNowPlaying()
    }

    func next() { advance(auto: false) }

    func previous() {
        guard !queue.isEmpty else { return }
        if clock.currentTime > 3 || (position == 0 && repeatMode != .all) {
            seek(to: 0)
        } else {
            position = position > 0 ? position - 1 : queue.count - 1
            startCurrent()
        }
    }

    
    func previousTrack() {
        guard !queue.isEmpty else { return }
        if position > 0 {
            position -= 1
            startCurrent()
        } else if repeatMode == .all {
            position = queue.count - 1
            startCurrent()
        } else {
            seek(to: 0)
        }
    }

    func seek(to seconds: Double) {
        if isAppleMusicActive {
            appleMusicPlayer.playbackTime = max(0, seconds)
            clock.currentTime = max(0, seconds)
            updateNowPlaying()
            return
        }
        active.seek(to: seconds)
        clock.currentTime = seconds
        updateNowPlaying()
    }

    
    func setSleepTimer(minutes: Int?) {
        sleepAfterTrack = false
        sleepTimerMinutes = minutes
        if let m = minutes {
            sleepDeadline = Date().addingTimeInterval(Double(m) * 60)
            clock.sleepRemaining = Double(m) * 60
        } else {
            sleepDeadline = nil
            clock.sleepRemaining = nil
        }
    }

    func sleepAfterCurrentTrack() {
        sleepTimerMinutes = nil
        sleepDeadline = nil
        clock.sleepRemaining = nil
        sleepAfterTrack = true
    }

    func cycleRepeat() {
        switch repeatMode {
        case .off: repeatMode = .all
        case .all: repeatMode = .one
        case .one: repeatMode = .off
        }
    }

    

    func jump(to index: Int) {
        guard queue.indices.contains(index) else { return }
        failureStreak = 0
        position = index
        startCurrent()
    }

    func playNext(_ track: Track) { insertIntoQueue(track, next: true) }
    func enqueue(_ track: Track) { insertIntoQueue(track, next: false) }

    func moveInQueue(from source: IndexSet, to destination: Int) {
        queue.move(fromOffsets: source, toOffset: destination)
        if !shuffle { originalQueue = queue }
        syncPosition()
    }

    
    func removeFromQueue(at offsets: IndexSet) {
        let ids = Set(offsets.map { queue[$0].id }.filter { $0 != currentTrack?.id })
        queue.removeAll { ids.contains($0.id) }
        originalQueue.removeAll { ids.contains($0.id) }
        syncPosition()
    }

    func clearUpcoming() {
        guard let cur = currentTrack else { return }
        queue = [cur]
        originalQueue = [cur]
        position = 0
    }

    private func insertIntoQueue(_ track: Track, next: Bool) {
        guard currentTrack != nil, !queue.isEmpty else {
            play([track], startAt: 0)
            return
        }
        var copy = track
        copy.id = UUID()
        queue.insert(copy, at: next ? min(position + 1, queue.count) : queue.count)
        if shuffle {
            if next, let cur = currentTrack,
               let i = originalQueue.firstIndex(where: { $0.id == cur.id }) {
                originalQueue.insert(copy, at: i + 1)
            } else {
                originalQueue.append(copy)
            }
        } else {
            originalQueue = queue
        }
    }

    private func syncPosition() {
        if let cur = currentTrack, let i = queue.firstIndex(where: { $0.id == cur.id }) {
            position = i
        }
    }

    private func applyShuffle() {
        guard let cur = currentTrack, !queue.isEmpty else { return }
        if shuffle {
            var rest = queue.filter { $0.id != cur.id }
            rest.shuffle()
            queue = [cur] + rest
        } else {
            queue = originalQueue
        }
        syncPosition()
    }

    private func advance(auto: Bool) {
        guard !queue.isEmpty else { return }
        if position + 1 < queue.count {
            position += 1
            startCurrent()
        } else if repeatMode == .all || !auto {
            if shuffle { queue.shuffle() }
            position = 0
            startCurrent()
        } else {
            pauseNow()
            seek(to: 0)
        }
    }

    private func trackEnded() {
        if sleepAfterTrack {
            sleepAfterTrack = false
            pauseNow()
            seek(to: 0)
            return
        }
        if repeatMode == .one {
            seek(to: 0)
            resume()
        } else {
            advance(auto: true)
        }
    }

    private func playbackFailed(_ message: String) {
        isLoading = false
        loaded = false
        if let t = currentTrack { errorMessage = "\(t.artist) — \(t.title): \(message)" }
        failureStreak += 1
        guard failureStreak <= 5 else { return }
        advance(auto: true)
    }

    

    private func startCurrent() {
        guard queue.indices.contains(position) else { return }
        playbackIntent = true
        SpectrumModel.shared.reset()
        let track = queue[position]
        recordedTrackID = nil
        lastHistoryTick = Date()
        loadTask?.cancel()
        currentTrack = track
        isLoading = true
        loaded = false
        clock.currentTime = 0
        clock.duration = Double(track.duration)
        artwork = nil
        loadArtwork(for: track)
        updateNowPlaying()

        loadTask = Task { [weak self] in
            guard let self else { return }
            let bg = UIApplication.shared.beginBackgroundTask(withName: "load-track")
            defer { UIApplication.shared.endBackgroundTask(bg) }
            do {
                if track.source == .appleMusic {
                    guard let id = track.appleMusicID else {
                        throw AppError(message: "У трека Apple Music отсутствует идентификатор каталога.")
                    }
                    let song = try await AppleMusicClient.shared.fetchPlayableSong(id: id)
                    if Task.isCancelled { return }
                    active.stop()
                    isAppleMusicActive = true
                    volumeAvailable = false
                    appleMusicPlayer.queue = ApplicationMusicPlayer.Queue(for: [song])
                    try await appleMusicPlayer.prepareToPlay()
                    try await appleMusicPlayer.play()
                    loaded = true
                    isLoading = false
                    isPlaying = appleMusicPlayer.state.playbackStatus == .playing
                    lastApplePlaybackStatus = appleMusicPlayer.state.playbackStatus
                    failureStreak = 0
                    errorMessage = nil
                    updateNowPlaying()
                    return
                }
                if isAppleMusicActive {
                    appleMusicPlayer.stop()
                    isAppleMusicActive = false
                }
                let playable = try await self.resolve(track)
                if Task.isCancelled { return }
                try self.start(playable)
            } catch {
                if Task.isCancelled { return }
                self.playbackFailed(error.localizedDescription)
            }
        }
    }

    private func resolve(_ track: Track) async throws -> Playable {
        
        if let url = AudioPaths.url(for: track), FileManager.default.fileExists(atPath: url.path) {
            return .file(url)
        }
        if let id = track.vkAudioId {
            
            let info = try await VKClient.shared.streamInfo(audioId: id)
            if info.format == "mp3", let cached = try? await StreamCache.shared.fetch(audioId: id, from: info.url) {
                return .file(cached)
            }
            return .hls(info.url)
        }
        if track.source == .yandex {
            return .hls(try await YandexClient.shared.audioURL(for: track))
        }
        throw AppError(message: "Файл не найден на устройстве.")
    }

    private func start(_ playable: Playable) throws {
        playbackIntent = true
        isAppleMusicActive = false
        volumeAvailable = true
        switch playable {
        case .file(let url):
            if active !== engineBackend { active.stop(); active = engineBackend }
            try engineBackend.load(url: url)
            fxAvailable = true
        case .hls(let url):
            if active !== streamBackend { active.stop(); active = streamBackend }
            streamBackend.load(url: url, headers: ["User-Agent": VKClient.userAgent, "Referer": "https://vk.ru/"])
            fxAvailable = false
        }
        active.rate = playbackRate
        active.volume = Float(volume)
        active.play()
        loaded = true
        isLoading = false
        isPlaying = true
        failureStreak = 0
        errorMessage = nil
        if active.duration > 0 { clock.duration = active.duration }
        updateNowPlaying()
        prefetchNext()
    }

    
    private func prefetchNext() {
        prefetchTask?.cancel()
        let index = position + 1
        guard queue.indices.contains(index) else { return }
        let t = queue[index]
        guard t.source == .vk, let id = t.vkAudioId else { return }
        if let url = AudioPaths.url(for: t), FileManager.default.fileExists(atPath: url.path) { return }
        prefetchTask = Task.detached(priority: .utility) {
            guard let info = try? await VKClient.shared.streamInfo(audioId: id), info.format == "mp3" else { return }
            _ = try? await StreamCache.shared.fetch(audioId: id, from: info.url)
        }
    }

    private func loadListeningHistory() {
        if let data = UserDefaults.standard.data(forKey: listeningHistoryKey),
           let records = try? JSONDecoder().decode([ListeningRecord].self, from: data) {
            listeningHistory = records
        }
        refreshListeningSummary()
    }

    private func updateListeningHistory(for track: Track) {
        let now = Date()
        if isPlaying {
            if recordedTrackID != track.id {
                listeningHistory.append(ListeningRecord(track: track, playedAt: now, listenedSeconds: 0))
                recordedTrackID = track.id
                listeningHistory = Array(listeningHistory.suffix(200))
                refreshListeningSummary()
                persistListeningHistory()
                lastHistorySave = now
            }
            let elapsed = min(max(now.timeIntervalSince(lastHistoryTick), 0), 1)
            if elapsed > 0, let index = listeningHistory.indices.last,
               listeningHistory[index].track.id == track.id {
                listeningHistory[index].listenedSeconds += elapsed
            }
            if now.timeIntervalSince(lastHistorySave) >= 5 {
                persistListeningHistory()
                refreshListeningSummary()
                lastHistorySave = now
            }
        }
        lastHistoryTick = now
    }

    private func persistListeningHistory() {
        guard let data = try? JSONEncoder().encode(listeningHistory) else { return }
        UserDefaults.standard.set(data, forKey: listeningHistoryKey)
    }

    private func refreshListeningSummary() {
        let cutoff = Date().addingTimeInterval(-7 * 24 * 60 * 60)
        let recent = listeningHistory.filter { $0.playedAt >= cutoff }
        weeklyListeningSeconds = recent.reduce(0) { $0 + $1.listenedSeconds }
        weeklyTrackCount = recent.count
        var seen = Set<String>()
        recentlyPlayed = listeningHistory.reversed().compactMap { record in
            let key = record.track.favoriteKey
            guard seen.insert(key).inserted else { return nil }
            return record.track
        }.prefix(8).map { $0 }
    }

    /// Publish coarse playback-clock samples; both seek bars interpolate between
    /// them on their own display timelines, so audio timing does not need 4 Hz UI ticks.
    private func rescheduleTickTimer() {
        timer?.invalidate()
        let interval: TimeInterval = isPlaying ? 0.5 : 1.0
        let nextTimer = Timer.scheduledTimer(withTimeInterval: interval, repeats: true) { [weak self] _ in
            Task { @MainActor in self?.tick() }
        }
        nextTimer.tolerance = interval * 0.15
        timer = nextTimer
    }

    private func tick() {
        if let deadline = sleepDeadline {
            let remaining = deadline.timeIntervalSinceNow
            if remaining <= 0 {
                sleepDeadline = nil
                clock.sleepRemaining = nil
                sleepTimerMinutes = nil
                pauseNow()
            } else {
                clock.sleepRemaining = remaining
            }
        }
        guard let playingTrack = currentTrack else { return }
        updateListeningHistory(for: playingTrack)
        if isAppleMusicActive {
            let status = appleMusicPlayer.state.playbackStatus
            let playing = status == .playing
            if playing == playbackIntent && playing != isPlaying && loaded {
                isPlaying = playing
                updateNowPlaying()
            }
            let time = appleMusicPlayer.playbackTime
            if time.isFinite { clock.currentTime = max(0, time) }
            if lastApplePlaybackStatus == .playing && status == .stopped && loaded {
                loaded = false
                lastApplePlaybackStatus = status
                trackEnded()
                return
            }
            lastApplePlaybackStatus = status
            refreshNowPlayingProgressIfNeeded()
            SpectrumModel.shared.decay()
            return
        }
        let playing = active.isPlaying
        if playing == playbackIntent && playing != isPlaying && loaded {
            isPlaying = playing
            updateNowPlaying()
        }
        if loaded {
            clock.currentTime = active.currentTime
            if active.duration > 0, abs(active.duration - clock.duration) > 0.5 {
                clock.duration = active.duration
                updateNowPlaying()
            }
        }
        refreshNowPlayingProgressIfNeeded()
        if !(active === engineBackend && playing) { SpectrumModel.shared.decay() }
    }

    

    private func setupRemoteCommands() {
        let c = MPRemoteCommandCenter.shared()
        c.playCommand.addTarget { [weak self] _ in
            Task { @MainActor in self?.resume() }
            return .success
        }
        c.pauseCommand.addTarget { [weak self] _ in
            Task { @MainActor in self?.pauseNow() }
            return .success
        }
        c.togglePlayPauseCommand.addTarget { [weak self] _ in
            Task { @MainActor in self?.togglePlay() }
            return .success
        }
        c.nextTrackCommand.addTarget { [weak self] _ in
            Task { @MainActor in self?.next() }
            return .success
        }
        c.previousTrackCommand.addTarget { [weak self] _ in
            Task { @MainActor in self?.previous() }
            return .success
        }
        c.changePlaybackPositionCommand.addTarget { [weak self] event in
            guard let e = event as? MPChangePlaybackPositionCommandEvent else { return .commandFailed }
            let position = e.positionTime
            Task { @MainActor in self?.seek(to: position) }
            return .success
        }
        c.playCommand.isEnabled = currentTrack != nil
        c.pauseCommand.isEnabled = currentTrack != nil
        c.togglePlayPauseCommand.isEnabled = currentTrack != nil
        c.nextTrackCommand.isEnabled = !queue.isEmpty && (position + 1 < queue.count || repeatMode == .all)
        c.previousTrackCommand.isEnabled = !queue.isEmpty
        c.changePlaybackPositionCommand.isEnabled = currentTrack != nil && clock.duration.isFinite && clock.duration > 0
        c.skipForwardCommand.isEnabled = false
        c.skipBackwardCommand.isEnabled = false
    }

    private func refreshNowPlayingProgressIfNeeded() {
        guard currentTrack != nil else { return }
        let now = Date()
        guard now.timeIntervalSince(lastNowPlayingUpdate) >= 1 else { return }

        let nowPlayingCenter = MPNowPlayingInfoCenter.default()
        guard var info = nowPlayingCenter.nowPlayingInfo else {
            updateNowPlaying()
            return
        }

        // Metadata, artwork and remote-command availability only change on
        // track/state transitions. Refresh the time fields without rebuilding
        // the complete dictionary or touching MPRemoteCommandCenter each tick.
        let duration = clock.duration.isFinite ? max(0, clock.duration) : 0
        let elapsed = clock.currentTime.isFinite
            ? min(max(0, clock.currentTime), duration > 0 ? duration : .greatestFiniteMagnitude)
            : 0
        let effectiveRate = isAppleMusicActive ? 1.0 : Double(playbackRate)
        info[MPNowPlayingInfoPropertyElapsedPlaybackTime] = elapsed
        info[MPNowPlayingInfoPropertyPlaybackRate] = isPlaying ? effectiveRate : 0.0
        info[MPNowPlayingInfoPropertyDefaultPlaybackRate] = effectiveRate
        nowPlayingCenter.nowPlayingInfo = info
        nowPlayingCenter.playbackState = isPlaying ? .playing : .paused
        lastNowPlayingUpdate = now
    }

    private func updateNowPlaying() {
        let nowPlayingCenter = MPNowPlayingInfoCenter.default()
        guard let t = currentTrack else {
            nowPlayingCenter.nowPlayingInfo = nil
            nowPlayingCenter.playbackState = .stopped
            return
        }
        let duration = clock.duration.isFinite ? max(0, clock.duration) : 0
        let elapsed = clock.currentTime.isFinite ? min(max(0, clock.currentTime), duration > 0 ? duration : .greatestFiniteMagnitude) : 0
        let effectiveRate = isAppleMusicActive ? 1.0 : Double(playbackRate)
        var info: [String: Any] = [
            MPMediaItemPropertyTitle: t.title,
            MPMediaItemPropertyArtist: t.artist,
            MPMediaItemPropertyPlaybackDuration: duration,
            MPNowPlayingInfoPropertyElapsedPlaybackTime: elapsed,
            MPNowPlayingInfoPropertyPlaybackRate: isPlaying ? effectiveRate : 0.0,
            MPNowPlayingInfoPropertyDefaultPlaybackRate: effectiveRate
        ]
        if let a = artwork { info[MPMediaItemPropertyArtwork] = a }
        nowPlayingCenter.nowPlayingInfo = info
        nowPlayingCenter.playbackState = isPlaying ? .playing : .paused
        lastNowPlayingUpdate = Date()
        let commands = MPRemoteCommandCenter.shared()
        commands.playCommand.isEnabled = true
        commands.pauseCommand.isEnabled = true
        commands.togglePlayPauseCommand.isEnabled = true
        commands.nextTrackCommand.isEnabled = !queue.isEmpty && (position + 1 < queue.count || repeatMode == .all)
        commands.previousTrackCommand.isEnabled = !queue.isEmpty
        commands.changePlaybackPositionCommand.isEnabled = duration > 0
    }

    private func loadArtwork(for track: Track) {
        Task { [weak self] in
            var image: UIImage?
            if let customURL = AudioPaths.trackArtworkURL(for: track) {
                image = await LocalImageCache.loadImage(at: customURL, targetSize: 600)
            }
            if image == nil, let localURL = AudioPaths.coverURL(for: track) {
                image = await LocalImageCache.loadImage(at: localURL, targetSize: 600)
            }
            if image == nil, let value = track.coverURL, let url = URL(string: value) {
                // Reuse the shared downsampling/cache path used by TrackCover.
                // This avoids decoding full-resolution remote artwork just to
                // publish a bounded-size Now Playing thumbnail.
                image = await LocalImageCache.loadRemoteImage(at: url, targetSize: 600)
            }

            guard let self, self.currentTrack?.id == track.id, let image else { return }
            self.artwork = MPMediaItemArtwork(boundsSize: image.size) { _ in image }
            self.updateNowPlaying()
        }
    }
}
