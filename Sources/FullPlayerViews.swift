import SwiftUI
import PhotosUI
import UniformTypeIdentifiers

private struct FullPlayerSeekBar: View {
    @EnvironmentObject private var player: PlayerManager
    @EnvironmentObject private var clock: PlaybackClock
    @EnvironmentObject private var thermalPolicy: ThermalPerformancePolicy
    @State private var scrubbing = false
    @State private var scrubValue = 0.0
    @State private var playbackAnchorTime = 0.0
    @State private var playbackAnchorDate = Date()

    private var displayedTime: Double {
        scrubbing ? scrubValue : clock.currentTime
    }

    var body: some View {
        VStack(spacing: 0) {
            TimelineView(.animation(minimumInterval: thermalPolicy.seekBarInterval, paused: !player.isPlaying || scrubbing)) { timeline in
                GeometryReader { geometry in
                    let width = max(geometry.size.width, 1)
                    let duration = max(clock.duration, 1)
                    let elapsed = max(0, timeline.date.timeIntervalSince(playbackAnchorDate))
                    let smoothTime = player.isPlaying ? playbackAnchorTime + elapsed : clock.currentTime
                    let time = scrubbing ? scrubValue : min(clock.duration, max(0, smoothTime))
                    let progress = min(1, max(0, time / duration))
                    let knobX = width * progress
                    ZStack(alignment: .leading) {
                        Capsule().fill(Color.white.opacity(0.13))
                            .frame(height: 7)
                        Capsule().fill(Theme.accentGradient)
                            .frame(width: max(7, knobX), height: 7)
                        Circle()
                            .fill(Color.white)
                            .frame(width: 19, height: 19)
                            .shadow(color: Theme.accentA.opacity(0.72), radius: 9, y: 0)
                            .shadow(color: Theme.accentB.opacity(0.42), radius: 15, y: 2)
                            .position(x: min(width - 9.5, max(9.5, knobX)), y: geometry.size.height / 2)
                    }
                    .frame(maxHeight: .infinity)
                    .contentShape(Rectangle())
                    .gesture(
                        DragGesture(minimumDistance: 0)
                            .onChanged { value in
                                guard clock.duration > 0 else { return }
                                scrubbing = true
                                let fraction = min(1, max(0, value.location.x / width))
                                scrubValue = fraction * clock.duration
                            }
                            .onEnded { _ in
                                guard clock.duration > 0 else { scrubbing = false; return }
                                player.seek(to: scrubValue)
                                playbackAnchorTime = scrubValue
                                playbackAnchorDate = Date()
                                scrubbing = false
                            }
                    )
                }
            }
            .onAppear {
                playbackAnchorTime = clock.currentTime
                playbackAnchorDate = Date()
            }
            .onChange(of: clock.currentTime) { newValue in
                guard !scrubbing else { return }
                playbackAnchorTime = newValue
                playbackAnchorDate = Date()
            }
            .frame(height: 28)

            HStack {
                Text(formatTime(displayedTime))
                Spacer()
                Text(formatTime(clock.duration))
            }
            .font(.caption.monospacedDigit())
            .foregroundStyle(.secondary)
        }
    }
}

private struct FullPlayerStatusLine: View {
    @EnvironmentObject private var player: PlayerManager
    @EnvironmentObject private var clock: PlaybackClock

    var body: some View {
        Group {
            if let remaining = clock.sleepRemaining {
                Text("Таймер сна: \(formatTime(remaining))")
                    .font(.caption).foregroundStyle(.secondary)
            } else if player.sleepAfterTrack {
                Text("Остановится после этого трека")
                    .font(.caption).foregroundStyle(.secondary)
            }
            if player.playbackRate != 1 {
                Text("Скорость \(String(format: "%g×", player.playbackRate))")
                    .font(.caption).foregroundStyle(.secondary)
            }
        }
    }
}

struct FullPlayerView: View {
    @Environment(\.dismiss) private var dismiss
    @EnvironmentObject var player: PlayerManager
    @EnvironmentObject private var thermalPolicy: ThermalPerformancePolicy
    @AppStorage("app.spectrum.full.enabled") private var spectrumEnabled = true
    @EnvironmentObject var library: LibraryStore
    @State private var showQueue = false
    @State private var showSleepTimer = false
    @State private var coverDragOffset: CGFloat = 0
    @State private var showTrackTransfer = false
    @State private var transferMovesTrack = false
    @State private var editCurrentTrack: Track?
    @State private var linkCurrentTrack: Track?

    private var currentTrackPlaylist: Playlist? {
        guard let track = player.currentTrack else { return nil }
        return library.playlists.first { playlist in playlist.tracks.contains { $0.id == track.id } }
    }

    private var currentTrackHasOfflineCopy: Bool {
        guard let track = player.currentTrack, track.localFilename != nil else { return false }
        return track.isOfflineDownload == true || track.vkAudioId != nil
            || track.source == .yandex || track.source == .spotify
    }

    private func rateLabel(_ r: Float) -> String {
        r == 1 ? "Обычная (1×)" : String(format: "%g×", r)
    }

    var body: some View {
        VStack(spacing: 14) {
            Spacer(minLength: 2)
            ZStack {
                RoundedRectangle(cornerRadius: 28, style: .continuous)
                    .fill(LinearGradient(colors: [Color.white.opacity(0.10), Color.white.opacity(0.025)],
                                         startPoint: .topLeading, endPoint: .bottomTrailing))
                    .frame(width: 316, height: 316)
                    .overlay(RoundedRectangle(cornerRadius: 32, style: .continuous)
                        .stroke(LinearGradient(colors: [
                            Theme.accentA.opacity(0.38), Theme.accentB.opacity(0.34)
                        ], startPoint: .topLeading, endPoint: .bottomTrailing), lineWidth: 1))
                AnimatedTrackCover(track: player.currentTrack, size: 292)
                    .shadow(color: Theme.accentA.opacity(0.22), radius: 26, y: 14)
                    .offset(x: coverDragOffset)
                    .scaleEffect(player.isPlaying ? 1 : 0.985)
                    .animation(AppPreferences.coverAnimationEnabled ? .easeInOut(duration: 0.65) : .none,
                               value: player.isPlaying)
            }
            .frame(maxWidth: .infinity)
            .frame(height: 316)
            .overlay {
                HStack {
                    Button {
                        Theme.haptic(.soft)
                        player.previousTrack()
                    } label: {
                        Image(systemName: "chevron.left")
                            .font(.system(size: 25, weight: .semibold))
                            .foregroundStyle(Color.white.opacity(0.43))
                            .frame(width: 48, height: 72)
                            .contentShape(Rectangle())
                    }
                    .buttonStyle(.plain)
                    .accessibilityLabel("Предыдущий трек")
                    Spacer(minLength: 0)
                    Button {
                        Theme.haptic(.soft)
                        player.next()
                    } label: {
                        Image(systemName: "chevron.right")
                            .font(.system(size: 25, weight: .semibold))
                            .foregroundStyle(Color.white.opacity(0.43))
                            .frame(width: 48, height: 72)
                            .contentShape(Rectangle())
                    }
                    .buttonStyle(.plain)
                    .accessibilityLabel("Следующий трек")
                }
                
                
                .padding(.horizontal, -20)
                .padding(.horizontal, 4)
                .shadow(color: .black.opacity(0.16), radius: 7)
            }
            .contentShape(Rectangle())
            .gesture(
                DragGesture(minimumDistance: 12)
                    .onChanged { value in
                        let horizontal = value.translation.width
                        let vertical = value.translation.height
                        guard abs(horizontal) > abs(vertical) * 1.15 else { return }
                        coverDragOffset = horizontal
                    }
                    .onEnded { value in
                        let horizontal = value.translation.width
                        let vertical = value.translation.height
                        if vertical > 72 && vertical > abs(horizontal) * 1.15 {
                            Theme.haptic(.soft)
                            dismiss()
                            return
                        }
                        guard abs(horizontal) > 65, abs(horizontal) > abs(vertical) * 1.25 else {
                            withAnimation(.spring(response: 0.42, dampingFraction: 0.90)) {
                                coverDragOffset = 0
                            }
                            return
                        }
                        Theme.haptic(.soft)
                        let direction: CGFloat = horizontal < 0 ? -1 : 1
                        withAnimation(.easeOut(duration: 0.18), completionCriteria: .logicallyComplete) {
                            coverDragOffset = direction * UIScreen.main.bounds.width
                        } completion: {
                            if direction < 0 { player.next() } else { player.previousTrack() }
                            coverDragOffset = -direction * UIScreen.main.bounds.width
                            withAnimation(.spring(response: 0.46, dampingFraction: 0.90)) {
                                coverDragOffset = 0
                            }
                        }
                    }
            )
            .accessibilityHint("Проведи влево или вправо, чтобы переключить трек")

            if spectrumEnabled {
                SpectrumAnalyzerBackground(isActive: player.isPlaying)
                    .frame(height: 26)
                    .padding(.horizontal, 16)
            }

            HStack(alignment: .center, spacing: 12) {
                VStack(alignment: .leading, spacing: 4) {
                    Text(player.currentTrack?.title ?? "").font(.title3.bold()).lineLimit(2)
                    Text(player.currentTrack?.artist ?? "").font(.subheadline).foregroundStyle(.secondary).lineLimit(1)
                }
                Spacer(minLength: 0)
                if let t = player.currentTrack {
                    let fav = library.isFavorite(t)
                    Button {
                        Theme.haptic()
                        library.toggleFavorite(t)
                    } label: {
                        Image(systemName: fav ? "heart.fill" : "heart")
                            .font(.title2)
                            .foregroundStyle(fav ? Theme.accentA : Color.white)
                            .frame(width: 42, height: 42)
                            .background(Color.white.opacity(0.07), in: Circle())
                    }
                    Menu {
                        if t.isPlayable {
                            Button("Играть следующим", systemImage: "text.insert") { player.playNext(t) }
                            Button("Добавить в очередь", systemImage: "text.append") { player.enqueue(t) }
                        }
                        Button(library.isFavorite(t) ? "Убрать из избранного" : "В избранное",
                               systemImage: library.isFavorite(t) ? "heart.slash" : "heart") {
                            library.toggleFavorite(t)
                        }
                        Button("Изменить название и исполнителя", systemImage: "pencil") {
                            editCurrentTrack = t
                        }
                        if let source = currentTrackPlaylist {
                            if t.source == .yandex || !t.isPlayable {
                                Button("Привязать звук (VK или файл)", systemImage: "link.badge.plus") {
                                    linkCurrentTrack = t
                                }
                            }
                            if let value = t.ymURL, let url = URL(string: value) {
                                Button("Открыть в Яндекс Музыке", systemImage: "arrow.up.forward.app") {
                                    UIApplication.shared.open(url)
                                }
                            }
                            if let value = t.appleMusicURL, let url = URL(string: value) {
                                Button("Открыть в Apple Music", systemImage: "apple.logo") {
                                    UIApplication.shared.open(url)
                                }
                            }
                            if let value = t.spotifyURL, let url = URL(string: value) {
                                Button("Открыть в Spotify", systemImage: "music.note") {
                                    UIApplication.shared.open(url)
                                }
                            }
                            Divider()
                            Button("Переместить в плейлист", systemImage: "arrowshape.turn.up.right") {
                                transferMovesTrack = true
                                showTrackTransfer = true
                            }
                            Button("Скопировать в плейлист", systemImage: "doc.on.doc") {
                                transferMovesTrack = false
                                showTrackTransfer = true
                            }
                            Button("Удалить из плейлиста", systemImage: "trash", role: .destructive) {
                                library.deleteTracks(ids: [t.id], in: source.id)
                            }
                            if currentTrackHasOfflineCopy {
                                Button("Удалить скачанный файл", systemImage: "arrow.down.circle", role: .destructive) {
                                    _ = library.removeDownload(trackID: t.id, in: source.id)
                                }
                            }
                        }
                    } label: {
                        Image(systemName: "ellipsis")
                            .font(.title3.weight(.semibold))
                            .foregroundStyle(Color.white)
                            .frame(width: 42, height: 42)
                            .background(Color.white.opacity(0.07), in: Circle())
                    }
                    .accessibilityLabel("Настройки трека")
                }
            }

            VStack(spacing: 10) {
                FullPlayerSeekBar()

                HStack(spacing: 26) {
                    Button { player.shuffle.toggle() } label: {
                        Image(systemName: "shuffle")
                            .foregroundStyle(player.shuffle ? Theme.accentA : Color.secondary)
                    }
                    Button { player.previous() } label: { Image(systemName: "backward.fill").font(.title2) }
                    Button {
                        Theme.haptic(.medium)
                        player.togglePlay()
                    } label: {
                        ZStack {
                            Circle().fill(Theme.accentGradient).frame(width: 68, height: 68)
                                .shadow(color: Theme.accentA.opacity(0.45), radius: 14, y: 5)
                            if player.isLoading {
                                ProgressView().tint(.white)
                            } else {
                                Image(systemName: player.isPlaying ? "pause.fill" : "play.fill")
                                    .font(.system(size: 27)).foregroundStyle(Color.white)
                            }
                        }
                    }
                    Button { player.next() } label: { Image(systemName: "forward.fill").font(.title2) }
                    Button { player.cycleRepeat() } label: {
                        Image(systemName: player.repeatMode == .one ? "repeat.1" : "repeat")
                            .foregroundStyle(player.repeatMode == .off ? Color.secondary : Theme.accentA)
                    }
                }
                .font(.title2)
                .foregroundStyle(Theme.primaryText)

                HStack(spacing: 10) {
                    Image(systemName: player.volume > 0 ? "speaker.wave.2.fill" : "speaker.slash.fill")
                        .foregroundStyle(.secondary)
                        .frame(width: 22)
                    Slider(value: $player.volume, in: 0...1, step: 0.001)
                        .tint(Theme.accentA)
                        .disabled(!player.volumeAvailable)
                        .accessibilityLabel("Громкость")
                    Text("\(Int((player.volume * 100).rounded()))%")
                        .font(.caption.monospacedDigit())
                        .foregroundStyle(.secondary)
                        .frame(width: 38, alignment: .trailing)
                }
            }
            .padding(.horizontal, 16)
            .padding(.vertical, 12)
            .glassCard(corner: 22)

            HStack(spacing: 10) {
                Button { showQueue = true } label: { Label("Очередь", systemImage: "list.bullet") }
                    .buttonStyle(SoftButtonStyle())
                Button { showSleepTimer = true } label: { Label("Таймер", systemImage: "moon.zzz") }
                    .buttonStyle(SoftButtonStyle())
                Menu {
                    Picker("Скорость", selection: $player.playbackRate) {
                        ForEach([Float(0.5), 0.75, 1.0, 1.25, 1.5, 2.0], id: \.self) { r in
                            Text(rateLabel(r)).tag(r)
                        }
                    }
                } label: {
                    Image(systemName: "speedometer")
                        .font(.subheadline.weight(.semibold))
                        .foregroundStyle(Theme.primaryText)
                        .frame(width: 44, height: 40)
                        .background((Theme.isLight ? Color.black : Color.white).opacity(Theme.isLight ? 0.07 : 0.12), in: Capsule())
                }
                .accessibilityLabel("Скорость воспроизведения")
            }

            FullPlayerStatusLine()
            if let error = player.errorMessage {
                Text(error).font(.caption).foregroundStyle(.red).multilineTextAlignment(.center)
            }
            Spacer(minLength: 2)
        }
        .padding(.horizontal, 20)
        .padding(.vertical, 14)
        .background {
            ZStack(alignment: .bottom) {
                AppBackground()
                TrackCover(track: player.currentTrack, size: 520, corner: 0)
                    .blur(radius: thermalPolicy.isElevated ? 28 : 72)
                    .opacity(thermalPolicy.isElevated ? 0.22 : 0.32)
                VStack(spacing: 0) {
                    Spacer()
                    if spectrumEnabled {
                        SpectrumAnalyzerBackground(isActive: player.isPlaying)
                            .frame(height: 190)
                            .opacity(player.isPlaying ? 0.30 : 0.08)
                            .mask(LinearGradient(colors: [.clear, .white, .white.opacity(0.15)],
                                                 startPoint: .top, endPoint: .bottom))
                            .padding(.horizontal, 12)
                            .padding(.bottom, 24)
                    }
                }
                .allowsHitTesting(false)
                RadialGradient(colors: [Theme.accentA.opacity(player.isPlaying ? 0.13 : 0.04), .clear],
                               center: .bottom, startRadius: 12, endRadius: 360)
            }
            .clipped()
            .ignoresSafeArea()
        }
        .preferredColorScheme(AppearanceTheme.selected.colorScheme)
        .presentationDragIndicator(.visible)
        .sheet(isPresented: $showQueue) { QueueView() }
        .sheet(isPresented: $showSleepTimer) { SleepTimerSheet() }
        .sheet(item: $editCurrentTrack) { track in
            if let source = currentTrackPlaylist {
                TrackEditSheet(playlistID: source.id, track: track)
            }
        }
        .sheet(item: $linkCurrentTrack) { track in
            if let source = currentTrackPlaylist {
                TrackLinkSheet(playlistID: source.id, track: track)
            }
        }
        .sheet(isPresented: $showTrackTransfer) {
            NavigationStack {
                List {
                    let destinations = library.orderedPlaylists.filter { $0.id != currentTrackPlaylist?.id }
                    if destinations.isEmpty {
                        Text("Нет других плейлистов").foregroundStyle(.secondary)
                    } else {
                        ForEach(destinations) { destination in
                            Button {
                                guard let track = player.currentTrack,
                                      let source = currentTrackPlaylist else { return }
                                _ = library.transferTracks(
                                    ids: [track.id],
                                    from: source.id,
                                    to: destination.id,
                                    move: transferMovesTrack
                                )
                                showTrackTransfer = false
                            } label: {
                                HStack(spacing: 12) {
                                    PlaylistCover(playlist: destination).frame(width: 42)
                                    Text(destination.title).foregroundStyle(.primary)
                                    Spacer()
                                    Image(systemName: "chevron.right").font(.caption.weight(.semibold)).foregroundStyle(.tertiary)
                                }
                            }
                            .buttonStyle(.plain)
                        }
                    }
                }
                .scrollContentBackground(.hidden)
                .background { AppBackground() }
                .navigationTitle(transferMovesTrack ? "Переместить трек" : "Скопировать трек")
                .navigationBarTitleDisplayMode(.inline)
                .toolbar {
                    ToolbarItem(placement: .topBarTrailing) {
                        Button("Готово") { showTrackTransfer = false }
                    }
                }
            }
            .presentationDetents([.medium, .large])
        }
    }
}



struct SleepTimerSheet: View {
    @EnvironmentObject var player: PlayerManager
    @EnvironmentObject var clock: PlaybackClock
    @Environment(\.dismiss) private var dismiss
    @State private var customHours = "0"
    @State private var customMinutes = "20"
    @FocusState private var focusedTimeField: TimeField?

    private enum TimeField {
        case hours
        case minutes
    }

    private var customDurationMinutes: Int? {
        guard let hours = Int(customHours), let minutes = Int(customMinutes),
              (0...99).contains(hours), (0...59).contains(minutes) else { return nil }
        let total = hours * 60 + minutes
        return (1...5999).contains(total) ? total : nil
    }

    private func normalizedDigits(_ value: String, limit: Int) -> String {
        String(value.filter(\.isNumber).prefix(limit))
    }

    private var remainingText: String {
        let seconds = max(0, Int(ceil(clock.sleepRemaining ?? 0)))
        return String(format: "%d:%02d", seconds / 60, seconds % 60)
    }

    var body: some View {
        NavigationStack {
            List {
                Section("Остановить воспроизведение") {
                    ForEach([15, 30, 45, 60], id: \.self) { minutes in
                        Button {
                            player.setSleepTimer(minutes: minutes)
                            dismiss()
                        } label: {
                            HStack {
                                Text("\(minutes) минут")
                                Spacer()
                                if player.sleepTimerMinutes == minutes {
                                    Image(systemName: "checkmark").foregroundStyle(Theme.accentA)
                                }
                            }
                        }
                    }
                    Button("После этого трека") {
                        player.sleepAfterCurrentTrack()
                        dismiss()
                    }
                }
                Section("Произвольное время") {
                    HStack(spacing: 12) {
                        VStack(alignment: .leading, spacing: 6) {
                            Text("Часы").font(.caption).foregroundStyle(.secondary)
                            TextField("0", text: $customHours)
                                .keyboardType(.numberPad)
                                .focused($focusedTimeField, equals: .hours)
                                .multilineTextAlignment(.center)
                                .font(.title2.monospacedDigit().weight(.semibold))
                                .padding(.vertical, 11)
                                .frame(maxWidth: .infinity)
                                .background(.white.opacity(0.07), in: RoundedRectangle(cornerRadius: 12))
                                .overlay(RoundedRectangle(cornerRadius: 12).stroke(Theme.accentA.opacity(0.35), lineWidth: 1))
                                .onChange(of: customHours) { customHours = normalizedDigits($0, limit: 2) }
                        }
                        Text(":").font(.title2.weight(.semibold)).foregroundStyle(.secondary).padding(.top, 20)
                        VStack(alignment: .leading, spacing: 6) {
                            Text("Минуты").font(.caption).foregroundStyle(.secondary)
                            TextField("20", text: $customMinutes)
                                .keyboardType(.numberPad)
                                .focused($focusedTimeField, equals: .minutes)
                                .multilineTextAlignment(.center)
                                .font(.title2.monospacedDigit().weight(.semibold))
                                .padding(.vertical, 11)
                                .frame(maxWidth: .infinity)
                                .background(.white.opacity(0.07), in: RoundedRectangle(cornerRadius: 12))
                                .overlay(RoundedRectangle(cornerRadius: 12).stroke(Theme.accentA.opacity(0.35), lineWidth: 1))
                                .onChange(of: customMinutes) { customMinutes = normalizedDigits($0, limit: 2) }
                        }
                    }
                    Text("Введите длительность от 00:01 до 99:59.")
                        .font(.caption)
                        .foregroundStyle(.secondary)
                    Button {
                        guard let duration = customDurationMinutes else { return }
                        focusedTimeField = nil
                        player.setSleepTimer(minutes: duration)
                        dismiss()
                    } label: {
                        Label(customDurationMinutes.map { "Запустить на \($0 / 60 > 0 ? "\($0 / 60) ч " : "")\($0 % 60) мин" } ?? "Укажите корректное время",
                              systemImage: "moon.zzz.fill")
                            .frame(maxWidth: .infinity)
                    }
                    .fontWeight(.semibold)
                    .disabled(customDurationMinutes == nil)
                }
                if let _ = clock.sleepRemaining {
                    Section("Активный таймер") {
                        LabeledContent("До остановки", value: remainingText)
                    }
                }
                if clock.sleepRemaining != nil || player.sleepAfterTrack {
                    Section {
                        Button("Выключить таймер", role: .destructive) {
                            player.setSleepTimer(minutes: nil)
                            dismiss()
                        }
                    }
                }
            }
            .scrollContentBackground(.hidden)
            .background { AppBackground() }
            .navigationTitle("Таймер сна")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .topBarTrailing) {
                    Button("Готово") { dismiss() }
                }
                ToolbarItemGroup(placement: .keyboard) {
                    Spacer()
                    Button("Скрыть клавиатуру") { focusedTimeField = nil }
                }
            }
        }
        .presentationDetents([.medium])
        .preferredColorScheme(AppearanceTheme.selected.colorScheme)
    }
}



struct QueueView: View {
    @EnvironmentObject var player: PlayerManager
    @Environment(\.dismiss) private var dismiss
    @State private var isEditing = false

    var body: some View {
        NavigationStack {
            ScrollViewReader { proxy in
                List {
                    ForEach(Array(player.queue.enumerated()), id: \.element.id) { index, track in
                        let isCurrent = index == player.position
                        TrackRow(track: track, isCurrent: isCurrent, isPlaying: isCurrent && player.isPlaying)
                            .id(track.id)
                            .contentShape(Rectangle())
                            .onTapGesture { player.jump(to: index) }
                            .listRowInsets(EdgeInsets(top: 2, leading: 12, bottom: 2, trailing: 12))
                            .listRowBackground(Color.clear)
                            .listRowSeparator(.hidden)
                            .swipeActions(edge: .trailing, allowsFullSwipe: true) {
                                if !isEditing {
                                    Button(role: .destructive) {
                                        player.removeFromQueue(at: IndexSet(integer: index))
                                    } label: {
                                        Label("Удалить", systemImage: "trash")
                                    }
                                }
                            }
                    }
                    .onMove { player.moveInQueue(from: $0, to: $1) }
                }
                .onAppear {
                    guard player.position >= 0, player.position < player.queue.count else { return }
                    let currentTrackID = player.queue[player.position].id
                    DispatchQueue.main.async {
                        proxy.scrollTo(currentTrackID, anchor: .center)
                    }
                }
                .listStyle(.plain)
                .scrollContentBackground(.hidden)
                .environment(\.editMode, .constant(isEditing ? .active : .inactive))
                .background { AppBackground() }
                .navigationTitle("Очередь")
                .navigationBarTitleDisplayMode(.inline)
                .toolbar {
                    ToolbarItem(placement: .topBarLeading) {
                        Button(isEditing ? "Готово" : "Изменить") { isEditing.toggle() }
                    }
                    ToolbarItemGroup(placement: .topBarTrailing) {
                        Menu {
                            Button("Очистить очередь", systemImage: "trash", role: .destructive) {
                                player.clearUpcoming()
                            }
                        } label: {
                            Image(systemName: "ellipsis.circle")
                        }
                        Button("Готово") { dismiss() }
                    }
                }
            }
        }
        .preferredColorScheme(AppearanceTheme.selected.colorScheme)
    }
}



struct LinkWizardSheet: View {
    let playlistID: UUID
    @EnvironmentObject var library: LibraryStore
    @Environment(\.dismiss) private var dismiss
    @State private var skipped = Set<UUID>()
    @State private var manual = ""
    @State private var isBusy = false
    @State private var message: String?

    private var queue: [Track] {
        (library.playlist(id: playlistID)?.tracks ?? []).filter { !$0.isPlayable && !skipped.contains($0.id) }
    }

    var body: some View {
        NavigationStack {
            ScrollView {
                VStack(spacing: 16) {
                    if let track = queue.first {
                        stepView(track)
                    } else {
                        VStack(spacing: 12) {
                            Image(systemName: "checkmark.seal.fill")
                                .font(.system(size: 56)).foregroundStyle(Theme.accentGradient)
                            Text("Готово").font(.title3.bold())
                            Text(skipped.isEmpty
                                 ? "У всех треков есть звук. Теперь плейлист можно скачать для офлайн."
                                 : "Пропущено треков: \(skipped.count). Их можно привязать позже.")
                                .font(.subheadline).foregroundStyle(.secondary).multilineTextAlignment(.center)
                            Button("Закрыть") { dismiss() }.buttonStyle(GradientButtonStyle())
                        }
                        .padding(.top, 40)
                    }
                }
                .padding(24)
            }
            .background { AppBackground() }
            .navigationTitle("Привязка звука")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .topBarLeading) { Button("Закрыть") { dismiss() } }
            }
        }
        .preferredColorScheme(AppearanceTheme.selected.colorScheme)
    }

    private func stepView(_ track: Track) -> some View {
        VStack(spacing: 16) {
            Text("Осталось: \(queue.count)").font(.footnote).foregroundStyle(.secondary)
            TrackCover(track: track, size: 140)
                .shadow(color: .black.opacity(0.4), radius: 16, y: 8)
            VStack(spacing: 4) {
                Text(track.title).font(.headline).multilineTextAlignment(.center)
                Text(track.artist).foregroundStyle(.secondary)
            }
            Text("1. Нажми «Найти в VK» и скопируй ссылку на нужный трек.\n2. Вернись сюда и нажми «Вставить». Следующий трек откроется сам.")
                .font(.footnote).foregroundStyle(.secondary).multilineTextAlignment(.center)

            Button { openSearch(track) } label: { Label("Найти в VK", systemImage: "magnifyingglass") }
                .buttonStyle(GradientButtonStyle())

            PasteButton(payloadType: String.self) { strings in
                if let s = strings.first { attach(s, to: track) }
            }
            .buttonBorderShape(.capsule)
            .tint(Theme.accentA)
            .disabled(isBusy)

            HStack(spacing: 8) {
                TextField("или вставь ссылку сюда", text: $manual)
                    .textFieldStyle(GlassTextFieldStyle())
                    .textInputAutocapitalization(.never)
                    .autocorrectionDisabled()
                Button("Привязать") { attach(manual, to: track) }
                    .buttonStyle(SoftButtonStyle())
                    .disabled(manual.trimmingCharacters(in: .whitespaces).isEmpty || isBusy)
            }

            Button("Пропустить трек") { skipped.insert(track.id); message = nil }
                .font(.subheadline).foregroundStyle(.secondary)

            if isBusy { ProgressView() }
            if let message { Text(message).font(.footnote).foregroundStyle(.red).multilineTextAlignment(.center) }
        }
    }

    private func openSearch(_ track: Track) {
        let query = "\(track.artist) \(track.title)"
        var allowed = CharacterSet.urlQueryAllowed
        allowed.remove(charactersIn: "&+=#")
        let encoded = query.addingPercentEncoding(withAllowedCharacters: allowed) ?? query
        if let url = URL(string: "https://vk.ru/audio?q=\(encoded)") { UIApplication.shared.open(url) }
    }

    private func attach(_ link: String, to track: Track) {
        isBusy = true
        message = nil
        Task {
            do {
                try await library.linkVKTrack(trackID: track.id, in: playlistID, url: link)
                manual = ""
            } catch {
                message = error.localizedDescription
            }
            isBusy = false
        }
    }
}

struct SpotifyAccountPlaylistsSheet: View {
    @EnvironmentObject private var library: LibraryStore
    @Environment(\.dismiss) private var dismiss
    @State private var playlists: [SpotifyAccountPlaylist] = []
    @State private var selected = Set<String>()
    @State private var isLoading = true
    @State private var isImporting = false
    @State private var includeSavedTracks = true
    @State private var errorMessage: String?
    @State private var resultMessage: String?

    var body: some View {
        NavigationStack {
            Group {
                if isLoading {
                    ProgressView("Загружаем плейлисты Spotify…").frame(maxWidth: .infinity, maxHeight: .infinity)
                } else if let errorMessage {
                    ContentUnavailableView {
                        Label("Не удалось загрузить Spotify", systemImage: "exclamationmark.triangle")
                    } description: { Text(errorMessage) } actions: {
                        Button("Повторить") { load() }.buttonStyle(GradientButtonStyle())
                    }
                } else {
                    VStack(spacing: 0) {
                        HStack {
                            VStack(alignment: .leading, spacing: 4) {
                                Text("Медиатека Spotify").font(.headline)
                                Text("\(playlists.count) плейлистов · выбрано \(selected.count)")
                                    .font(.caption).foregroundStyle(.secondary)
                            }
                            Spacer()
                            Button(selected.count == playlists.count ? "Снять всё" : "Выбрать все") {
                                selected = selected.count == playlists.count ? [] : Set(playlists.map(\.id))
                            }
                            .font(.subheadline.weight(.semibold)).foregroundStyle(Theme.accentA)
                        }.padding(16)
                        Toggle("Импортировать сохранённые треки", isOn: $includeSavedTracks)
                            .padding(.horizontal, 18).padding(.bottom, 8)
                        List(playlists) { item in
                            Button {
                                if selected.contains(item.id) { selected.remove(item.id) }
                                else { selected.insert(item.id) }
                            } label: {
                                HStack(spacing: 12) {
                                    AsyncImage(url: item.coverURL.flatMap(URL.init(string:))) { phase in
                                        if let image = phase.image { image.resizable().scaledToFill() }
                                        else { RoundedRectangle(cornerRadius: 9).fill(Theme.accentA.opacity(0.16)).overlay(Image(systemName: "music.note")) }
                                    }
                                    .frame(width: 48, height: 48).clipShape(RoundedRectangle(cornerRadius: 9))
                                    VStack(alignment: .leading, spacing: 4) {
                                        Text(item.title).foregroundStyle(.primary).lineLimit(2)
                                        Text("\(item.trackCount) треков").font(.caption).foregroundStyle(.secondary)
                                    }
                                    Spacer()
                                    Image(systemName: selected.contains(item.id) ? "checkmark.circle.fill" : "circle")
                                        .foregroundStyle(selected.contains(item.id) ? Theme.accentA : .secondary)
                                }
                            }
                            .listRowBackground(Color.white.opacity(0.045))
                            .listRowSeparator(.hidden)
                        }
                        .listStyle(.plain).scrollContentBackground(.hidden)
                        if let resultMessage {
                            Text(resultMessage).font(.footnote).foregroundStyle(.secondary)
                                .multilineTextAlignment(.center).padding(.horizontal, 16)
                        }
                        Button { importSelected() } label: {
                            if isImporting { ProgressView().tint(.white).frame(maxWidth: .infinity) }
                            else { Label("Импортировать выбранное · \(selected.count)", systemImage: "arrow.down.to.line").frame(maxWidth: .infinity) }
                        }
                        .buttonStyle(GradientButtonStyle())
                        .disabled(isImporting || (selected.isEmpty && !includeSavedTracks))
                        .padding(16)
                    }
                }
            }
            .background { AppBackground() }
            .navigationTitle("Плейлисты Spotify")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .topBarLeading) { Button("Закрыть") { dismiss() } }
                ToolbarItem(placement: .topBarTrailing) {
                    Button { load() } label: { Image(systemName: "arrow.clockwise") }
                        .disabled(isLoading || isImporting)
                }
            }
        }
        .task { load() }
        .preferredColorScheme(AppearanceTheme.selected.colorScheme)
    }

    private func load() {
        guard !isLoading || playlists.isEmpty else { return }
        isLoading = true
        errorMessage = nil
        Task {
            do {
                playlists = try await SpotifyClient.shared.fetchAccountPlaylists()
                selected = Set(playlists.map(\.id))
            } catch { errorMessage = error.localizedDescription }
            isLoading = false
        }
    }

    private func importSelected() {
        isImporting = true
        resultMessage = nil
        Task {
            var imported = 0
            var failed: [String] = []
            for item in playlists where selected.contains(item.id) {
                do { _ = try await library.importSpotifyPlaylist(item); imported += 1 }
                catch { failed.append("\(item.title): \(error.localizedDescription)") }
            }
            if includeSavedTracks {
                do { _ = try await library.importSpotifySavedTracks() }
                catch { failed.append("Сохранённые треки: \(error.localizedDescription)") }
            }
            resultMessage = "Импортировано плейлистов: \(imported). Ошибок: \(failed.count)." +
                (failed.isEmpty ? "" : "\n" + failed.joined(separator: "\n"))
            isImporting = false
        }
    }
}

