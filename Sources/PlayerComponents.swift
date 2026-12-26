import SwiftUI
import PhotosUI
import UniformTypeIdentifiers

struct DownloadPanel: View {
    let playlist: Playlist
    let onNotice: (Notice) -> Void
    @EnvironmentObject var library: LibraryStore
    @EnvironmentObject var downloads: DownloadManager
    @State private var confirmRemove = false

    private var cardShape: RoundedRectangle {
        RoundedRectangle(cornerRadius: 22, style: .continuous)
    }

    var body: some View {
        let total = playlist.downloadableTracks.count
        let done = playlist.downloadedCount
        if total > 0 {
            VStack(alignment: .leading, spacing: 15) {
                HStack(spacing: 12) {
                    ZStack {
                        RoundedRectangle(cornerRadius: 15, style: .continuous)
                            .fill(LinearGradient(
                                colors: [Theme.accentA.opacity(0.30), Theme.accentB.opacity(0.16)],
                                startPoint: .topLeading, endPoint: .bottomTrailing
                            ))
                        Image(systemName: "arrow.down.to.line.compact")
                            .font(.system(size: 19, weight: .bold))
                            .foregroundStyle(Theme.accentGradient)
                    }
                    .frame(width: 46, height: 46)
                    .overlay(RoundedRectangle(cornerRadius: 15).stroke(Theme.accentA.opacity(0.28), lineWidth: 1))

                    VStack(alignment: .leading, spacing: 3) {
                        Text("Офлайн-доступ")
                            .font(.system(.subheadline, design: .rounded, weight: .bold))
                        Text("\(done) из \(total) треков скачано")
                            .font(.caption)
                            .foregroundStyle(.secondary)
                    }
                    Spacer(minLength: 8)
                    if done == total {
                        Image(systemName: "checkmark.seal.fill")
                            .font(.system(size: 21, weight: .semibold))
                            .symbolRenderingMode(.palette)
                            .foregroundStyle(.green, .green.opacity(0.18))
                    } else {
                        Text("\(Int(Double(done) / Double(max(total, 1)) * 100))%")
                            .font(.caption.weight(.bold).monospacedDigit())
                            .foregroundStyle(Theme.accentA)
                            .padding(.horizontal, 10)
                            .padding(.vertical, 6)
                            .background(Theme.accentA.opacity(0.12), in: Capsule())
                    }
                }

                GeometryReader { geometry in
                    ZStack(alignment: .leading) {
                        Capsule().fill(Color.white.opacity(0.09))
                        Capsule()
                            .fill(LinearGradient(
                                colors: [Theme.accentA, Theme.accentB, Theme.accentA.opacity(0.8)],
                                startPoint: .leading, endPoint: .trailing
                            ))
                            .frame(width: geometry.size.width * min(1, Double(done) / Double(max(total, 1))))
                            .shadow(color: Theme.accentA.opacity(0.35), radius: 5, y: 1)
                    }
                }
                .frame(height: 6)

                if let job = downloads.jobs[playlist.id] {
                    VStack(alignment: .leading, spacing: 10) {
                        HStack(alignment: .center, spacing: 8) {
                            VStack(alignment: .leading, spacing: 3) {
                                Text("Скачивание \(job.done + job.failed) из \(job.total)")
                                    .font(.caption.weight(.bold).monospacedDigit())
                                    .foregroundStyle(.primary)
                                Text(job.current.isEmpty ? "Подготовка файлов…" : job.current)
                                    .font(.caption2)
                                    .foregroundStyle(.secondary)
                                    .lineLimit(1)
                            }
                            Spacer(minLength: 4)
                            Button { downloads.cancel(playlist.id) } label: {
                                Image(systemName: "xmark")
                                    .font(.system(size: 11, weight: .bold))
                                    .foregroundStyle(.primary.opacity(0.78))
                                    .frame(width: 32, height: 32)
                                    .background(Color.white.opacity(0.09), in: Circle())
                                    .overlay(Circle().stroke(Color.white.opacity(0.10), lineWidth: 1))
                            }
                            .buttonStyle(.plain)
                            .accessibilityLabel("Остановить скачивание")
                        }
                        if job.failed > 0 {
                            Label("Не удалось скачать: \(job.failed)", systemImage: "exclamationmark.triangle.fill")
                                .font(.caption2.weight(.medium))
                                .foregroundStyle(.orange)
                        }
                    }
                    .padding(12)
                    .background(Color.black.opacity(0.13), in: RoundedRectangle(cornerRadius: 15, style: .continuous))
                    .overlay(RoundedRectangle(cornerRadius: 15).stroke(Color.white.opacity(0.07), lineWidth: 1))
                } else {
                    HStack(spacing: 10) {
                        Button {
                            downloads.start(playlistID: playlist.id, library: library)
                        } label: {
                            HStack(spacing: 7) {
                                Image(systemName: done == total ? "checkmark.circle.fill" : "arrow.down.circle.fill")
                                    .foregroundStyle(Theme.accentGradient)
                                Text(done == total ? "Всё скачано" : (done == 0 ? "Скачать все" : "Докачать"))
                                    .foregroundStyle(Color.white)
                            }
                            .font(.system(size: 14, weight: .semibold, design: .rounded))
                            .lineLimit(1)
                            .minimumScaleFactor(0.82)
                            .fixedSize(horizontal: false, vertical: true)
                            .frame(maxWidth: .infinity, minHeight: 42)
                            .background(
                                LinearGradient(
                                    colors: [
                                        Theme.accentA.opacity(0.17),
                                        Theme.accentB.opacity(0.12)
                                    ],
                                    startPoint: .topLeading,
                                    endPoint: .bottomTrailing
                                ),
                                in: RoundedRectangle(cornerRadius: 14, style: .continuous)
                            )
                            .overlay(
                                RoundedRectangle(cornerRadius: 14, style: .continuous)
                                    .strokeBorder(
                                        Theme.accentGradient,
                                        style: StrokeStyle(lineWidth: 1.2, dash: [5, 3])
                                    )
                            )
                        }
                        .buttonStyle(.plain)
                        .layoutPriority(1)
                        .disabled(done == total)

                        if done > 0 {
                            Button(role: .destructive) {
                                confirmRemove = true
                            } label: {
                                Image(systemName: "trash")
                                    .font(.system(size: 15, weight: .semibold))
                                    .frame(width: 40, height: 40)
                                    .foregroundStyle(.red.opacity(0.9))
                                    .background(Color.red.opacity(0.10), in: RoundedRectangle(cornerRadius: 14, style: .continuous))
                                    .overlay(RoundedRectangle(cornerRadius: 14).stroke(Color.red.opacity(0.22), lineWidth: 1))
                            }
                            .buttonStyle(.plain)
                            .accessibilityLabel("Удалить скачанные файлы")
                        }
                    }
                    if let result = downloads.results[playlist.id] {
                        Text(result)
                            .font(.caption)
                            .foregroundStyle(.secondary)
                            .fixedSize(horizontal: false, vertical: true)
                            .padding(.horizontal, 2)
                    }
                }
            }
            .padding(16)
            .background {
                ZStack {
                    cardShape.fill(LinearGradient(
                        colors: [
                            Theme.surface,
                            Theme.accentA.opacity(0.17),
                            Theme.accentB.opacity(0.16),
                            Theme.bgBottom.opacity(0.88)
                        ],
                        startPoint: .topLeading, endPoint: .bottomTrailing
                    ))
                    cardShape.stroke(
                        LinearGradient(
                            colors: [Theme.accentA.opacity(0.34), Color.white.opacity(0.12), Theme.accentB.opacity(0.22)],
                            startPoint: .topLeading, endPoint: .bottomTrailing
                        ),
                        lineWidth: 1
                    )
                }
                .shadow(color: Theme.accentA.opacity(0.10), radius: 18, y: 8)
            }
            .padding(.horizontal, 18)
            .confirmationDialog("Удалить скачанные файлы?", isPresented: $confirmRemove, titleVisibility: .visible) {
                Button("Удалить \(done) файлов", role: .destructive) {
                    let count = library.removeDownloads(in: playlist.id)
                    onNotice(Notice(title: "Готово", text: "Удалено офлайн-файлов: \(count). Треки остались в плейлисте."))
                }
                Button("Отмена", role: .cancel) {}
            } message: {
                Text("Будут удалены только локальные аудиокопии. Сами треки останутся в плейлисте и смогут воспроизводиться онлайн.")
            }
        }
    }
}

private struct AnimatedTrackGradientText: View {
    @EnvironmentObject private var thermalPolicy: ThermalPerformancePolicy
    let value: String
    let font: Font

    var body: some View {
        TimelineView(.animation(minimumInterval: thermalPolicy.titleInterval)) { timeline in
            let time = timeline.date.timeIntervalSinceReferenceDate
            let shift = (sin(time * 0.9) + 1) / 2
            Text(value)
                .font(font)
                .lineLimit(1)
                .foregroundStyle(
                    LinearGradient(
                        colors: [
                            Theme.accentA, Theme.accentB, Theme.accentA, Theme.accentB, Theme.accentA
                        ],
                        startPoint: UnitPoint(x: shift - 0.65, y: 0),
                        endPoint: UnitPoint(x: shift + 0.65, y: 1)
                    )
                )
                .shadow(color: Theme.accentA.opacity(0.20), radius: 3, y: 0)
        }
        .accessibilityLabel(value)
    }
}



struct TrackRow: View {
    let track: Track
    let isCurrent: Bool
    let isPlaying: Bool
    @AppStorage("app.spectrum.playlist.enabled") private var spectrumEnabled = false

    private var offlineAvailable: Bool {
        track.localFilename != nil && (track.isOfflineDownload == true || track.vkAudioId != nil || track.source == .yandex)
    }

    var body: some View {
        HStack(spacing: 11) {
            Group {
                if isCurrent && isPlaying {
                    AnimatedTrackCover(track: track, size: 48)
                } else {
                    TrackCover(track: track, size: 48)
                }
            }
            .overlay(RoundedRectangle(cornerRadius: 8, style: .continuous)
                .stroke(Color.white.opacity(0.10), lineWidth: 0.7))
            VStack(alignment: .leading, spacing: 4) {
                if isCurrent && isPlaying {
                    AnimatedTrackGradientText(
                        value: track.title,
                        font: .subheadline.weight(.bold)
                    )
                } else {
                    Text(track.title)
                        .lineLimit(1)
                        .font(.subheadline.weight(isCurrent ? .bold : .semibold))
                        .foregroundStyle(isCurrent ? Color.white : Color.primary)
                        .shadow(color: .black.opacity(isCurrent ? 0.55 : 0), radius: 3, y: 1)
                }
                if isCurrent && isPlaying {
                    AnimatedTrackGradientText(value: track.artist, font: .caption)
                } else {
                    Text(track.artist)
                        .font(.caption)
                        .foregroundStyle(isCurrent ? Color.white.opacity(0.78) : Color.secondary)
                        .lineLimit(1)
                }
                if track.source == .appleMusic {
                    Label("Apple Music", systemImage: "apple.logo")
                        .font(.system(size: 9, weight: .semibold, design: .rounded))
                        .foregroundStyle(Theme.accentB)
                        .lineLimit(1)
                } else if !track.isPlayable {
                    Label("Нужен звук", systemImage: "link.badge.plus")
                        .font(.system(size: 9, weight: .semibold, design: .rounded))
                        .foregroundStyle(Color.orange)
                        .lineLimit(1)
                } else if track.source == .yandex && !offlineAvailable {
                    Label("Яндекс", systemImage: "music.note")
                        .font(.system(size: 9, weight: .semibold, design: .rounded))
                        .foregroundStyle(Theme.accentB)
                        .lineLimit(1)
                }
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            .layoutPriority(1)

            HStack(spacing: 6) {
                if isCurrent {
                    Image(systemName: isPlaying ? "waveform" : "play.fill")
                        .font(.system(size: 12, weight: .bold))
                        .foregroundStyle(Theme.accentA)
                        .symbolEffect(.variableColor.iterative, options: .repeating, isActive: isPlaying)
                        .accessibilityLabel(isPlaying ? "Сейчас играет" : "Воспроизведение приостановлено")
                }
                if offlineAvailable {
                    Image(systemName: "arrow.down.circle.fill")
                        .font(.system(size: 13, weight: .semibold))
                        .foregroundStyle(.green)
                        .accessibilityLabel("Трек загружен")
                }
                Text(formatTime(Double(track.duration)))
                    .font(.caption.monospacedDigit())
                    .foregroundStyle(isCurrent ? Color.white.opacity(0.86) : .secondary)
                    .padding(.horizontal, 7)
                    .padding(.vertical, 4)
                    .background(Color.white.opacity(isCurrent ? 0.12 : 0.075), in: Capsule())
            }
            .fixedSize()
        }
        .padding(.horizontal, 10)
        .padding(.vertical, 10)
        .background {
            ZStack {
                RoundedRectangle(cornerRadius: 14, style: .continuous)
                    .fill(isCurrent
                        ? LinearGradient(colors: [Theme.bgTop.opacity(0.94), Theme.bgBottom.opacity(0.88)],
                                         startPoint: .topLeading, endPoint: .bottomTrailing)
                        : LinearGradient(colors: [Color.white.opacity(0.075), Color.white.opacity(0.035)],
                                         startPoint: .topLeading, endPoint: .bottomTrailing))
                if isCurrent {
                    LinearGradient(colors: [
                        Theme.accentA.opacity(isPlaying ? 0.16 : 0.08),
                        Theme.accentB.opacity(isPlaying ? 0.19 : 0.09)
                    ], startPoint: .leading, endPoint: .trailing)
                    .blur(radius: 18)
                    if spectrumEnabled {
                        SpectrumAnalyzerBackground(isActive: isPlaying)
                            .opacity(isPlaying ? 0.58 : 0.24)
                    }
                    LinearGradient(colors: [
                        Theme.bgTop.opacity(0.58),
                        Theme.bgBottom.opacity(0.18)
                    ], startPoint: .leading, endPoint: .trailing)
                }
            }
            .clipShape(RoundedRectangle(cornerRadius: 14, style: .continuous))
            .padding(.horizontal, 3)
            .padding(.vertical, 1)
        }
        .overlay {
            RoundedRectangle(cornerRadius: 14, style: .continuous)
                .stroke(isCurrent && isPlaying
                    ? Theme.accentGradient
                    : (isCurrent
                        ? LinearGradient(colors: [Theme.accentA.opacity(0.62), Theme.accentB.opacity(0.50)],
                                         startPoint: .leading, endPoint: .trailing)
                        : LinearGradient(colors: [Color.white.opacity(0.16), Color.white.opacity(0.075)],
                                         startPoint: .topLeading, endPoint: .bottomTrailing)), lineWidth: isCurrent && isPlaying ? 1.5 : 0.9)
                .shadow(color: isCurrent && isPlaying ? Theme.accentA.opacity(0.42) : .clear,
                        radius: isCurrent && isPlaying ? 8 : 0)
                .padding(.horizontal, 3)
                .padding(.vertical, 1)
        }
        .contentShape(RoundedRectangle(cornerRadius: 16, style: .continuous))
        .opacity(track.isPlayable ? 1 : 0.78)
        .animation(.easeInOut(duration: 0.22), value: isCurrent)
    }
}


struct SpectrumAnalyzerBackground: View {
    @EnvironmentObject private var thermalPolicy: ThermalPerformancePolicy
    @AppStorage("app.spectrum.refreshRate") private var spectrumRefreshRate = 120
    let isActive: Bool

    private func fallbackLevel(index: Int, phase: Double) -> CGFloat {
        let x = Double(index)
        let envelope = 0.20 + 0.80 * abs(sin(x * 0.19 + phase * 0.82))
        let ripple = 0.25 + 0.75 * abs(sin(x * 0.43 - phase * 1.35))
        let lowBias = 0.38 + 0.62 * exp(-pow((x - 8.0) / 13.0, 2.0))
        return CGFloat(min(0.96, max(0.06, envelope * ripple * lowBias)))
    }

    var body: some View {
        TimelineView(.animation(minimumInterval: thermalPolicy.spectrumInterval(preferredFPS: spectrumRefreshRate), paused: !isActive)) { timeline in
            Canvas { context, size in
                guard size.width > 0, size.height > 0 else { return }
                let count = SpectrumModel.barCount
                let gap: CGFloat = 2.0
                let barWidth = max(1, (size.width - CGFloat(count - 1) * gap) / CGFloat(count))
                let phase = timeline.date.timeIntervalSinceReferenceDate
                
                let spectrum = SpectrumModel.shared
                let hasRealFrames = spectrum.hasRealFrames
                let interpolationProgress = hasRealFrames ? spectrum.interpolationProgress(at: phase) : 0
                var barsPath = Path()

                for index in 0..<count {
                    let measured = CGFloat(spectrum.interpolatedBar(at: phase, index: index, progress: interpolationProgress))
                    let level = hasRealFrames ? max(0.035, measured) : fallbackLevel(index: index, phase: phase)
                    let barHeight = max(3, size.height * min(0.96, level * 1.08))
                    let x = CGFloat(index) * (barWidth + gap)
                    let rect = CGRect(x: x, y: size.height - barHeight, width: barWidth, height: barHeight)
                    barsPath.addRoundedRect(in: rect, cornerSize: CGSize(width: min(barWidth * 0.48, 3.5), height: min(barWidth * 0.48, 3.5)))
                }
                let gradient = Gradient(colors: Theme.spectrumColors)
                context.fill(barsPath, with: .linearGradient(
                    gradient,
                    startPoint: CGPoint(x: 0, y: size.height),
                    endPoint: CGPoint(x: 0, y: 0)
                ))
            }
        }
        .accessibilityHidden(true)
    }
}



private struct MiniPlayerProgress: View {
    @EnvironmentObject private var clock: PlaybackClock
    @EnvironmentObject private var player: PlayerManager
    @EnvironmentObject private var thermalPolicy: ThermalPerformancePolicy
    @State private var playbackAnchorTime = 0.0
    @State private var playbackAnchorDate = Date()

    var body: some View {
        TimelineView(.animation(minimumInterval: thermalPolicy.seekBarInterval, paused: !player.isPlaying)) { timeline in
            GeometryReader { geometry in
                let elapsed = max(0, timeline.date.timeIntervalSince(playbackAnchorDate))
                let smoothTime = player.isPlaying
                    ? playbackAnchorTime + elapsed * Double(player.playbackRate)
                    : clock.currentTime
                let progress = clock.duration > 0 ? min(1, max(0, smoothTime / clock.duration)) : 0
                ZStack(alignment: .leading) {
                    Capsule().fill(Color.white.opacity(0.10))
                    Capsule().fill(Theme.accentGradient)
                        .frame(width: geometry.size.width * progress, height: 3)
                }
            }
        }
        .frame(height: 3)
        .padding(.horizontal, 14)
        .padding(.bottom, 8)
        .onAppear { syncPlaybackAnchor(to: clock.currentTime) }
        .onChange(of: clock.currentTime) { _, value in syncPlaybackAnchor(to: value) }
        .onChange(of: player.isPlaying) { _, _ in syncPlaybackAnchor(to: clock.currentTime) }
        .onChange(of: player.playbackRate) { _, _ in syncPlaybackAnchor(to: clock.currentTime) }
        .onChange(of: player.currentTrack?.id) { _, _ in syncPlaybackAnchor(to: clock.currentTime) }
    }

    private func syncPlaybackAnchor(to time: Double) {
        playbackAnchorTime = max(0, time)
        playbackAnchorDate = Date()
    }
}

struct MiniPlayer: View {
    @EnvironmentObject var player: PlayerManager
    @AppStorage("app.spectrum.mini.enabled") private var spectrumEnabled = false
    let onTap: () -> Void

    var body: some View {
        VStack(spacing: 0) {
            HStack(spacing: 12) {
                AnimatedTrackCover(track: player.currentTrack, size: 46)
                    .overlay(RoundedRectangle(cornerRadius: 10, style: .continuous)
                        .stroke((Theme.isLight ? Color.black : Color.white).opacity(Theme.isLight ? 0.12 : 0.14), lineWidth: 0.8))
                VStack(alignment: .leading, spacing: 3) {
                    Text(player.currentTrack?.title ?? "").font(.subheadline.weight(.semibold)).lineLimit(1)
                    if let error = player.errorMessage {
                        Text(error).font(.caption2).foregroundStyle(.red).lineLimit(2)
                    } else {
                        Text(player.currentTrack?.artist ?? "").font(.caption)
                            .foregroundStyle(.secondary).lineLimit(1)
                    }
                }
                Spacer(minLength: 4)
                Button {
                    Theme.haptic(.soft)
                    player.previous()
                } label: {
                    Image(systemName: "backward.fill").font(.title3).foregroundStyle(Theme.primaryText)
                        .frame(width: 34, height: 40)
                }
                .accessibilityLabel("Предыдущий трек")
                if player.isLoading {
                    ProgressView().frame(width: 40, height: 40)
                } else {
                    Button {
                        Theme.haptic()
                        player.togglePlay()
                    } label: {
                        Image(systemName: player.isPlaying ? "pause.fill" : "play.fill")
                            .font(.headline).foregroundStyle(Color.white)
                            .frame(width: 40, height: 40)
                            .background(Theme.accentGradient, in: Circle())
                            .shadow(color: Theme.accentA.opacity(0.36), radius: 9, y: 3)
                    }
                }
                Button { player.next() } label: {
                    Image(systemName: "forward.fill").font(.title3).foregroundStyle(Theme.primaryText)
                        .frame(width: 34, height: 40)
                }
                .accessibilityLabel("Следующий трек")
            }
            .padding(.horizontal, 12)
            .padding(.top, 10)
            .padding(.bottom, 5)

            if spectrumEnabled {
                SpectrumAnalyzerBackground(isActive: player.isPlaying)
                    .frame(height: 22)
                    .padding(.horizontal, 14)
                    .opacity(player.isPlaying ? 0.78 : 0.32)
                    .padding(.bottom, 5)
            }

            MiniPlayerProgress()
        }
        .background {
            let shape = RoundedRectangle(cornerRadius: 22, style: .continuous)
            ZStack {
                shape.fill(LinearGradient(
                    colors: [
                        Theme.bgTop.opacity(0.97),
                        Theme.surface.opacity(0.97),
                        Theme.bgBottom.opacity(0.98)
                    ],
                    startPoint: .topLeading,
                    endPoint: .bottomTrailing
                ))
                shape.fill(LinearGradient(
                    colors: [
                        Theme.accentA.opacity(player.isPlaying ? 0.25 : 0.13),
                        Theme.accentB.opacity(player.isPlaying ? 0.21 : 0.11),
                        Color.clear
                    ],
                    startPoint: .topLeading,
                    endPoint: .bottomTrailing
                ))
                shape.fill(RadialGradient(
                    colors: [
                        Theme.accentB.opacity(player.isPlaying ? 0.20 : 0.10),
                        Color.clear
                    ],
                    center: .topTrailing,
                    startRadius: 4,
                    endRadius: 230
                ))
                shape.stroke(
                    LinearGradient(
                        colors: [
                            Theme.accentA.opacity(player.isPlaying ? 0.62 : 0.34),
                            (Theme.isLight ? Color.black : Color.white).opacity(0.18),
                            Theme.accentB.opacity(player.isPlaying ? 0.42 : 0.22)
                        ],
                        startPoint: .topLeading,
                        endPoint: .bottomTrailing
                    ),
                    lineWidth: 1
                )
            }
            .clipShape(shape)
        }
        .shadow(color: Theme.accentA.opacity(player.isPlaying ? 0.20 : 0.09), radius: 20, y: 8)
        .shadow(color: Theme.accentB.opacity(player.isPlaying ? 0.16 : 0.07), radius: 12, y: 3)
        .contentShape(Rectangle())
        .onTapGesture(perform: onTap)
    }
}
