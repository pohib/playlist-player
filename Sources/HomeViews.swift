import SwiftUI
import PhotosUI
import UniformTypeIdentifiers
import UIKit

struct Notice: Identifiable {
    let id = UUID()
    let title: String
    let text: String

    var isError: Bool {
        ["Ошибка", "Ошибка импорта аудио", "Импорт завершён частично", "Не удалось импортировать", "Нет звука", "Нет аудио", "Сначала войди в Яндекс"].contains(title)
            || title.localizedCaseInsensitiveContains("ошиб")
            || title.localizedCaseInsensitiveContains("не удалось")
    }

    var isWarning: Bool {
        !isError && (title.localizedCaseInsensitiveContains("не всё")
            || title.localizedCaseInsensitiveContains("частично")
            || title.localizedCaseInsensitiveContains("предупреж")
            || title.localizedCaseInsensitiveContains("сопостав")
            || title.localizedCaseInsensitiveContains("нет файлов")
            || title.localizedCaseInsensitiveContains("нет аудио"))
    }
}


struct NoticeToast: View {
    let notice: Notice
    let onDismiss: () -> Void

    private var tint: Color { notice.isError || notice.isWarning ? .orange : Color.green }
    private var accent: Color { notice.isWarning ? Color(red: 1.0, green: 0.68, blue: 0.28) : tint }

    var body: some View {
        HStack(alignment: .top, spacing: 12) {
            Image(systemName: notice.isError || notice.isWarning ? "exclamationmark.triangle.fill" : "checkmark.circle.fill")
                .font(.system(size: 21, weight: .semibold))
                .foregroundStyle(accent)
                .frame(width: 38, height: 38)
                .background(tint.opacity(0.18), in: RoundedRectangle(cornerRadius: 12, style: .continuous))

            VStack(alignment: .leading, spacing: 4) {
                Text(notice.title)
                    .font(.subheadline.weight(.bold))
                    .foregroundStyle(Theme.primaryText)
                Text(notice.text)
                    .font(.footnote)
                    .foregroundStyle(Theme.secondaryText)
                    .fixedSize(horizontal: false, vertical: true)
                    .lineLimit(4)
            }
            Spacer(minLength: 4)
            Button(action: onDismiss) {
                Image(systemName: "xmark")
                    .font(.system(size: 11, weight: .bold))
                    .foregroundStyle(Color.white.opacity(0.78))
                    .frame(width: 26, height: 26)
                    .background(Color.white.opacity(0.10), in: Circle())
            }
            .buttonStyle(.plain)
            .accessibilityLabel("Закрыть уведомление")
        }
        .padding(15)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background {
            RoundedRectangle(cornerRadius: 20, style: .continuous)
                .fill(Theme.surface)
                .overlay {
                    RoundedRectangle(cornerRadius: 20, style: .continuous)
                        .fill(LinearGradient(
                            colors: [
                                Theme.accentB.opacity(0.22),
                                accent.opacity(0.24),
                                Theme.bgBottom.opacity(0.82)
                            ],
                            startPoint: .topLeading, endPoint: .bottomTrailing
                        ))
                }
        }
        .overlay {
            RoundedRectangle(cornerRadius: 20, style: .continuous)
                .stroke(LinearGradient(
                    colors: [accent.opacity(0.72), Color.white.opacity(0.18), accent.opacity(0.34)],
                    startPoint: .topLeading, endPoint: .bottomTrailing
                ), lineWidth: 1.15)
        }
        .shadow(color: .black.opacity(0.48), radius: 22, y: 10)
        .shadow(color: accent.opacity(0.16), radius: 12, y: 3)
        .transition(.move(edge: .top).combined(with: .opacity))
    }
}

struct IDBox: Identifiable {
    let id: UUID
}

private enum MainLocalImportKind {
    case audio
    case folders
}


struct MiniPlayerInset: ViewModifier {
    @EnvironmentObject var player: PlayerManager

    func body(content: Content) -> some View {
        content.safeAreaInset(edge: .bottom, spacing: 0) {
            Color.clear.frame(height: player.currentTrack != nil ? 96 : 0)
        }
    }
}

extension View {
    func miniPlayerInset() -> some View { modifier(MiniPlayerInset()) }
}



struct CustomSearchField: View {
    @Binding var text: String
    let prompt: String
    @AppStorage("app.accentTheme") private var accentTheme = AccentTheme.systemDefault.rawValue

    var body: some View {
        HStack(spacing: 11) {
            Image(systemName: "magnifyingglass")
                .font(.system(size: 16, weight: .semibold))
                .foregroundStyle(Theme.accentA.opacity(0.95))
            TextField(prompt, text: $text)
                .font(.system(size: 16, weight: .regular))
                .textInputAutocapitalization(.never)
                .autocorrectionDisabled()
                .submitLabel(.search)
            if !text.isEmpty {
                Button { text = "" } label: {
                    Image(systemName: "xmark.circle.fill")
                        .font(.system(size: 15))
                        .foregroundStyle(.secondary)
                }
                .buttonStyle(.plain)
                .accessibilityLabel("Очистить поиск")
            }
        }
        .padding(.horizontal, 14)
        .frame(height: 46)
        .background {
            RoundedRectangle(cornerRadius: 12, style: .continuous)
                .fill(LinearGradient(
                    colors: [Theme.surface.opacity(0.96), Theme.bgBottom.opacity(0.78)],
                    startPoint: .topLeading, endPoint: .bottomTrailing
                ))
        }
        .overlay {
            RoundedRectangle(cornerRadius: 12, style: .continuous)
                .stroke(LinearGradient(
                    colors: [Theme.accentA.opacity(0.42), Theme.accentB.opacity(0.24)],
                    startPoint: .topLeading, endPoint: .bottomTrailing
                ), lineWidth: 1)
        }
    }
}

struct RootView: View {
    @EnvironmentObject var player: PlayerManager
    @EnvironmentObject var library: LibraryStore
    @AppStorage("app.keepScreenAwake") private var keepScreenAwake = false
    @AppStorage("app.accentTheme") private var accentTheme = AccentTheme.systemDefault.rawValue
    @AppStorage("app.appearanceTheme") private var appearanceTheme = AppearanceTheme.classic.rawValue
    @State private var showPlayer = false

    var body: some View {
        NavigationStack {
            PlaylistsView()
        }
        .tint(Theme.accentA)
        .fontDesign(.rounded)
         .animation(.easeInOut(duration: 0.24), value: accentTheme)
        .animation(.easeInOut(duration: 0.34), value: appearanceTheme)
        .preferredColorScheme(appearanceTheme == AppearanceTheme.softLight.rawValue ? .light : .dark)
        .overlay(alignment: .bottom) {
            if player.currentTrack != nil {
                MiniPlayer { showPlayer = true }
                    .padding(.horizontal, 12)
                    .padding(.bottom, 6)
            }
        }
        .overlay {
            if let busy = library.busy { BusyCard(state: busy) }
        }
        .sheet(isPresented: $showPlayer) { FullPlayerView() }
        .onAppear { updateIdleTimer() }
        .onChange(of: player.isPlaying) { _, _ in updateIdleTimer() }
        .onChange(of: keepScreenAwake) { _, _ in updateIdleTimer() }
        .preferredColorScheme(AppearanceTheme.selected.colorScheme)
    }

    private func updateIdleTimer() {
        UIApplication.shared.isIdleTimerDisabled = keepScreenAwake && player.isPlaying
    }
}

struct BusyCard: View {
    let state: BusyState

    var body: some View {
        VStack(spacing: 12) {
            if let f = state.fraction {
                ProgressView(value: f).tint(Theme.accentA)
            } else {
                ProgressView()
            }
            Text(state.title).font(.subheadline).multilineTextAlignment(.center)
        }
        .padding(20)
        .frame(width: 260)
        .background(.ultraThinMaterial, in: RoundedRectangle(cornerRadius: 20, style: .continuous))
        .shadow(radius: 20)
    }
}



private struct PlaylistGridReorderDelegate: DropDelegate {
    @Binding var draggingPlaylistID: UUID?
    @Binding var dragExitWorkItem: DispatchWorkItem?
    let targetPlaylistID: UUID
    let library: LibraryStore

    func dropEntered(info: DropInfo) {
        dragExitWorkItem?.cancel()
        dragExitWorkItem = nil

        guard let draggingPlaylistID,
              draggingPlaylistID != targetPlaylistID,
              draggingPlaylistID != LibraryStore.favoritesID,
              targetPlaylistID != LibraryStore.favoritesID else { return }

        let ordered = library.orderedPlaylists.filter { $0.id != LibraryStore.favoritesID }
        guard let source = ordered.firstIndex(where: { $0.id == draggingPlaylistID }),
              let target = ordered.firstIndex(where: { $0.id == targetPlaylistID }),
              (ordered[source].isPinned == true) == (ordered[target].isPinned == true) else { return }

        let destination = source < target ? target + 1 : target
        withAnimation(.interactiveSpring(response: 0.30, dampingFraction: 0.82)) {
            library.reorderPlaylists(from: IndexSet(integer: source), to: destination)
        }
    }

    func dropUpdated(info: DropInfo) -> DropProposal? {
        DropProposal(operation: .move)
    }

    func dropExited(info: DropInfo) {
        // SwiftUI doesn't expose a drag-cancel callback for onDrag. Delay cleanup
        // briefly so moving between cards doesn't terminate an active reorder.
        dragExitWorkItem?.cancel()
        let cleanup = DispatchWorkItem {
            draggingPlaylistID = nil
            dragExitWorkItem = nil
        }
        dragExitWorkItem = cleanup
        DispatchQueue.main.asyncAfter(deadline: .now() + 0.8, execute: cleanup)
    }

    func performDrop(info: DropInfo) -> Bool {
        dragExitWorkItem?.cancel()
        dragExitWorkItem = nil
        draggingPlaylistID = nil
        return true
    }
}

private enum LibrarySmartFilter: String, CaseIterable, Identifiable {
    case all
    case playable
    case offline
    case needsAudio

    var id: String { rawValue }
    var title: String {
        switch self {
        case .all: "Все"
        case .playable: "С аудио"
        case .offline: "Офлайн"
        case .needsAudio: "Без аудио"
        }
    }
    var symbol: String {
        switch self {
        case .all: "square.grid.2x2"
        case .playable: "waveform"
        case .offline: "arrow.down.circle"
        case .needsAudio: "link"
        }
    }
}

private struct ListeningMetric: View {
    let title: String
    let value: String
    let symbol: String

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            Label(title, systemImage: symbol)
                .font(.system(size: 9, weight: .bold, design: .rounded))
                .tracking(0.55)
                .foregroundStyle(Theme.secondaryText)
                .lineLimit(1)
                .minimumScaleFactor(0.75)
            Text(value)
                .font(.system(size: 18, weight: .bold, design: .rounded).monospacedDigit())
                .foregroundStyle(Theme.primaryText)
                .lineLimit(1)
                .minimumScaleFactor(0.75)
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .padding(.horizontal, 13)
        .padding(.vertical, 12)
        .background {
            RoundedRectangle(cornerRadius: 16, style: .continuous)
                .fill(LinearGradient(colors: [Color.white.opacity(0.085), Color.white.opacity(0.025)],
                                     startPoint: .topLeading, endPoint: .bottomTrailing))
                .overlay(RoundedRectangle(cornerRadius: 16, style: .continuous)
                    .stroke(Theme.accentA.opacity(0.18), lineWidth: 1))
        }
    }
}

private struct RecentTrackTile: View {
    let track: Track
    let action: () -> Void
    @State private var localImage: UIImage?

    private var localImageURL: URL? {
        AudioPaths.coverURL(for: track)
    }

    var body: some View {
        Button(action: action) {
            VStack(alignment: .leading, spacing: 6) {
                ZStack {
                    RoundedRectangle(cornerRadius: 13, style: .continuous)
                        .fill(Theme.gradient(for: track.favoriteKey))
                    if let localImage {
                        Image(uiImage: localImage).resizable().scaledToFill()
                    } else if let raw = track.coverURL, let url = URL(string: raw) {
                        AsyncImage(url: url) { phase in
                            if let image = phase.image { image.resizable().scaledToFill() }
                            else { Image(systemName: "music.note").font(.title2).foregroundStyle(.white.opacity(0.65)) }
                        }
                    } else {
                        Image(systemName: "music.note").font(.title2).foregroundStyle(.white.opacity(0.65))
                    }
                }
                .frame(width: 68, height: 68)
                .clipShape(RoundedRectangle(cornerRadius: 13, style: .continuous))
                .overlay(RoundedRectangle(cornerRadius: 13, style: .continuous)
                    .stroke(Color.white.opacity(0.13), lineWidth: 1))
                Text(track.title)
                    .font(.caption.weight(.semibold))
                    .foregroundStyle(Theme.primaryText)
                    .lineLimit(1)
                    .frame(width: 68, alignment: .leading)
                Text(track.artist)
                    .font(.caption2)
                    .foregroundStyle(Theme.secondaryText)
                    .lineLimit(1)
                    .frame(width: 68, alignment: .leading)
            }
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .accessibilityLabel("Воспроизвести \(track.artist) — \(track.title)")
        .task(id: localImageURL) {
            guard let url = localImageURL else {
                localImage = nil
                return
            }
            let imageData = await Task.detached(priority: .utility) {
                try? Data(contentsOf: url, options: [.mappedIfSafe])
            }.value
            guard !Task.isCancelled else { return }
            localImage = imageData.flatMap { UIImage(data: $0) }
        }
    }
}

struct PlaylistsView: View {
    @EnvironmentObject var library: LibraryStore
    @EnvironmentObject var player: PlayerManager
    @AppStorage("app.listening.recent.enabled") private var showRecentListening = false
    @AppStorage("app.listening.stats.enabled") private var showListeningStats = false
    @AppStorage("app.accentTheme") private var accentTheme = AccentTheme.systemDefault.rawValue
    @State private var showImport = false
    @State private var showNewLocal = false
    @State private var showLocalImporter = false
    @State private var localImporterKind: MainLocalImportKind = .audio
    @State private var showEQ = false
    @State private var showSettings = false
    @State private var showYandexPlaylists = false
    @State private var showAppleMusicPlaylists = false
    @State private var showSpotifyPlaylists = false
    @State private var linkText = ""
    @State private var newTitle = ""
    @State private var isImporting = false
    @State private var notice: Notice?
    @State private var query = ""
    @State private var showPlayableOnly = false
    @State private var smartFilter: LibrarySmartFilter = .all
    @State private var editing: IDBox?
    @State private var showPlaylistManager = false
    @State private var draggingPlaylistID: UUID?
    @State private var dragExitWorkItem: DispatchWorkItem?

    private let columns = [GridItem(.flexible(), spacing: 16), GridItem(.flexible(), spacing: 16)]

    var body: some View {
        ScrollView {
            VStack(spacing: 14) {
                CustomSearchField(text: $query, prompt: "Треки и плейлисты")
                    .padding(.horizontal, 16)
                    .padding(.top, 8)
                if !query.trimmingCharacters(in: .whitespaces).isEmpty {
                    HStack {
                        Button {
                            withAnimation(.snappy(duration: 0.22)) { showPlayableOnly.toggle() }
                        } label: {
                            Label(showPlayableOnly ? "Все треки" : "Только с аудио",
                                  systemImage: showPlayableOnly ? "line.3.horizontal.decrease.circle.fill" : "waveform")
                                .font(.caption.weight(.semibold))
                                .foregroundStyle(showPlayableOnly ? Color.white : Theme.accentA)
                                .padding(.horizontal, 12)
                                .padding(.vertical, 8)
                                .background {
                                    Capsule().fill(showPlayableOnly
                                        ? Theme.accentGradient
                                        : LinearGradient(colors: [Color.white.opacity(0.10), Color.white.opacity(0.045)],
                                                         startPoint: .topLeading, endPoint: .bottomTrailing))
                                }
                                .overlay(Capsule().stroke(Color.white.opacity(showPlayableOnly ? 0.22 : 0.10), lineWidth: 1))
                        }
                        .buttonStyle(.plain)
                        Spacer()
                    }
                    .padding(.horizontal, 18)
                    .transition(.move(edge: .top).combined(with: .opacity))
                }
                if !query.trimmingCharacters(in: .whitespaces).isEmpty {
                    searchContent
                } else if library.playlists.isEmpty && !isImporting {
                    emptyState
                } else {
                    grid
                }
            }
        }
        .miniPlayerInset()
        .background { AppBackground() }
        .animation(.easeInOut(duration: 0.24), value: accentTheme)
        .navigationTitle("Музыка")
        .toolbarBackground(.hidden, for: .navigationBar)
        .navigationDestination(for: UUID.self) { PlaylistDetailView(playlistID: $0) }
        .toolbar {
            ToolbarItemGroup(placement: .topBarLeading) {
                Button { showSettings = true } label: {
                    Image(systemName: "gearshape.fill")
                        .font(.system(size: 15, weight: .semibold))
                        .foregroundStyle(Theme.accentA)
                        .frame(width: 36, height: 36)
                        .background(.ultraThinMaterial, in: RoundedRectangle(cornerRadius: 12, style: .continuous))
                        .overlay(RoundedRectangle(cornerRadius: 12, style: .continuous)
                            .stroke(Theme.accentA.opacity(0.28), lineWidth: 1))
                }
                .buttonStyle(.plain)
                .accessibilityLabel("Настройки")

                Button { showEQ = true } label: {
                    Image(systemName: "slider.vertical.3")
                        .font(.system(size: 17, weight: .semibold))
                        .frame(width: 36, height: 36)
                }
                .buttonStyle(.plain)
                .accessibilityLabel("Эквалайзер")
            }
            ToolbarItemGroup(placement: .topBarTrailing) {
                if query.trimmingCharacters(in: .whitespaces).isEmpty {
                    Button { showPlaylistManager = true } label: {
                        Image(systemName: "pencil").font(.system(size: 16, weight: .semibold))
                    }
                    .accessibilityLabel("Редактировать плейлисты")

                    Menu {
                        Button("Слушать все плейлисты по порядку", systemImage: "text.line.first.and.arrowtriangle.forward") {
                            let tracks = library.orderedPlaylists.flatMap(\.playable)
                            guard !tracks.isEmpty else { return }
                            player.shuffle = false
                            player.play(tracks, startAt: 0)
                        }
                        .disabled(library.orderedPlaylists.allSatisfy { $0.playable.isEmpty })

                        Button("Слушать все плейлисты вперемешку", systemImage: "shuffle") {
                            let tracks = library.orderedPlaylists.flatMap(\.playable)
                            guard !tracks.isEmpty else { return }
                            player.shuffle = true
                            player.play(tracks, startAt: 0)
                        }
                        .disabled(library.orderedPlaylists.allSatisfy { $0.playable.isEmpty })
                    } label: {
                        Image(systemName: "play.circle.fill")
                            .font(.system(size: 18, weight: .semibold))
                    }
                    .accessibilityLabel("Дополнительные действия")
                }
                Menu {
                    Button("Добавить трек или плейлист по ссылке", systemImage: "link") { linkText = ""; showImport = true }
                    if YandexCredentials.token != nil {
                        Button("Плейлисты аккаунта Яндекс", systemImage: "music.note.list") { showYandexPlaylists = true }
                    }
                    Button("Плейлисты Apple Music", systemImage: "apple.logo") { showAppleMusicPlaylists = true }
                    Button("Плейлисты аккаунта Spotify", systemImage: "music.note.list") {
                        showSpotifyPlaylists = true
                    }
                    .disabled(!SpotifyCredentials.isConnected)
                    Button("Добавить аудиофайлы", systemImage: "doc.badge.plus") {
                        localImporterKind = .audio
                        showLocalImporter = true
                    }
                    Button("Импортировать папки", systemImage: "folder") {
                        localImporterKind = .folders
                        showLocalImporter = true
                    }
                    Button("Новый плейлист", systemImage: "plus.rectangle.on.folder") { newTitle = ""; showNewLocal = true }

                } label: {
                    Image(systemName: "plus.circle.fill").font(.title3)
                }
            }
        }
        .overlay {
            if isImporting {
                ProgressView("Импорт…")
                    .padding(20)
                    .background(.ultraThinMaterial, in: RoundedRectangle(cornerRadius: 16, style: .continuous))
            }
        }
        .sheet(isPresented: $showEQ) { EqualizerView() }
        .sheet(isPresented: $showSettings) { AppSettingsView() }
        .sheet(isPresented: $showYandexPlaylists) { YandexAccountPlaylistsSheet() }
        .sheet(isPresented: $showAppleMusicPlaylists) { AppleMusicAccountPlaylistsSheet() }
        .sheet(isPresented: $showSpotifyPlaylists) { SpotifyAccountPlaylistsSheet() }
        .sheet(item: $editing) { PlaylistEditSheet(playlistID: $0.id) }
        .sheet(isPresented: $showPlaylistManager) { PlaylistManagementSheet() }
        .fileImporter(
            isPresented: $showLocalImporter,
            allowedContentTypes: localImporterKind == .folders ? [.folder] : [.audio],
            allowsMultipleSelection: true
        ) { result in
            switch result {
            case .success(let urls):
                guard !urls.isEmpty else {
                    notice = Notice(title: "Нет файлов", text: "Ничего не выбрано. Выбери аудиофайлы или папки ещё раз.")
                    return
                }
                Task {
                    switch localImporterKind {
                    case .audio:
                        let count = await library.importLocalTracks(urls)
                        let failure = library.lastLocalImportError
                        let importTitle: String
                        if count == urls.count {
                            importTitle = "Готово"
                        } else if count > 0 {
                            importTitle = "Импорт завершён частично"
                        } else {
                            importTitle = "Ошибка импорта аудио"
                        }
                        var importMessage = "Добавлено треков: \\(count) из \\(urls.count)."
                        if let failure, !failure.isEmpty {
                            importMessage += "\\n\\nНе удалось импортировать:\\n\\(failure)"
                        }
                        notice = Notice(title: importTitle, text: importMessage)
                    case .folders:
                        let result = await library.importFolders(urls)
                        notice = result.tracks == 0
                            ? Notice(title: "Нет аудио", text: "В выбранных папках не найдено аудиофайлов.")
                            : Notice(title: "Готово", text: "Создано плейлистов: \\(result.playlists), треков: \\(result.tracks).")
                    }
                }
            case .failure(let error):
                notice = Notice(title: "Ошибка выбора файлов", text: error.localizedDescription)
            }
        }
        .sheet(isPresented: $showImport) {
            ImportLinkSheet { link in
                linkText = link
                startImport(link)
            }
        }
        .alert("Новый плейлист", isPresented: $showNewLocal) {
            TextField("Название", text: $newTitle)
            Button("Создать") {
                let name = newTitle.trimmingCharacters(in: .whitespacesAndNewlines)
                guard !name.isEmpty else { return }
                _ = library.createLocalPlaylist(title: name)
                notice = Notice(title: "Готово", text: "Плейлист «\(name)» создан.")
            }
            Button("Отмена", role: .cancel) {}
        }
        .overlay(alignment: .top) {
            if let notice {
                NoticeToast(notice: notice) {
                    withAnimation(.spring(response: 0.32, dampingFraction: 0.82)) { self.notice = nil }
                }
                .padding(.horizontal, 14)
                .padding(.top, 8)
                .zIndex(20)
            }
        }
        .task(id: notice?.id) {
            guard notice != nil else { return }
            try? await Task.sleep(nanoseconds: 4_500_000_000)
            guard !Task.isCancelled else { return }
            withAnimation(.spring(response: 0.32, dampingFraction: 0.82)) { notice = nil }
        }
    }

    private var libraryStats: String {
        let p = library.playlists.count
        let t = library.playlists.reduce(0) { $0 + $1.tracks.count }
        let s = library.playlists.reduce(0) { $0 + $1.totalSeconds }
        return "Плейлистов: \(p) · \(t) \(trackWord(t))" + (s > 0 ? " · \(formatDuration(s))" : "")
    }

    private var filteredPlaylists: [Playlist] {
        library.orderedPlaylists.filter { playlist in
            switch smartFilter {
            case .all: true
            case .playable: !playlist.playable.isEmpty
            case .offline: playlist.tracks.contains { $0.localFilename != nil }
            case .needsAudio: playlist.tracks.contains { !$0.isPlayable }
            }
        }
    }

    private var listeningOverview: some View {
        VStack(alignment: .leading, spacing: 12) {
            if showRecentListening && !player.recentlyPlayed.isEmpty {
                HStack {
                    Label("Недавно прослушанное", systemImage: "clock.arrow.circlepath")
                        .font(.system(.subheadline, design: .rounded, weight: .bold))
                        .foregroundStyle(Theme.primaryText)
                    Spacer()
                    Text("ПОСЛЕДНИЕ 8")
                        .font(.system(size: 9, weight: .bold, design: .rounded))
                        .tracking(1.0)
                        .foregroundStyle(Theme.accentA.opacity(0.9))
                }
                ScrollView(.horizontal, showsIndicators: false) {
                    HStack(alignment: .top, spacing: 12) {
                        ForEach(player.recentlyPlayed) { track in
                            RecentTrackTile(track: track) {
                                player.play([track], startAt: 0)
                            }
                        }
                    }
                    .padding(.vertical, 2)
                }
            }

            if showListeningStats {
                HStack(spacing: 10) {
                    ListeningMetric(
                    title: "ВРЕМЯ ЗА 7 ДНЕЙ",
                    value: player.weeklyListeningSeconds > 0 ? formatDuration(Int(player.weeklyListeningSeconds)) : "0 мин",
                    symbol: "headphones"
                )
                ListeningMetric(
                    title: "ЗАПУСКИ ТРЕКОВ",
                    value: "\(player.weeklyTrackCount)",
                    symbol: "music.note"
                    )
                }
            }
        }
        .padding(.horizontal, 16)
    }

    private var smartFilterBar: some View {
        HStack(spacing: 4) {
            ForEach(LibrarySmartFilter.allCases) { filter in
                Button {
                    withAnimation(.snappy(duration: 0.22)) { smartFilter = filter }
                } label: {
                    HStack(spacing: 4) {
                        Image(systemName: filter.symbol)
                            .font(.system(size: 10, weight: .semibold))
                            .fixedSize()
                        Text(filter.title)
                            .font(.system(size: 10.5, weight: .semibold, design: .rounded))
                            .lineLimit(1)
                            .minimumScaleFactor(0.6)
                            .allowsTightening(true)
                            .layoutPriority(1)
                    }
                    .foregroundStyle(smartFilter == filter ? Color.white : Color.white.opacity(0.78))
                    .frame(maxWidth: .infinity)
                    .padding(.horizontal, 4)
                    .padding(.vertical, 9)
                    .background {
                        Capsule().fill(smartFilter == filter
                            ? Theme.accentGradient
                            : LinearGradient(colors: [Color.white.opacity(0.085), Color.white.opacity(0.035)],
                                             startPoint: .topLeading, endPoint: .bottomTrailing))
                    }
                    .overlay(Capsule().stroke(Color.white.opacity(smartFilter == filter ? 0.25 : 0.09), lineWidth: 1))
                }
                .buttonStyle(.plain)
                .accessibilityAddTraits(smartFilter == filter ? .isSelected : [])
            }
        }
        .padding(.horizontal, 12)
    }

    private var grid: some View {
        VStack(alignment: .leading, spacing: 14) {
            if showRecentListening || showListeningStats {
                listeningOverview
            }
            smartFilterBar
            HStack(spacing: 8) {
            Image(systemName: "square.stack.3d.up.fill")
                .font(.caption.weight(.semibold))
                .foregroundStyle(Theme.accentA)
            Text(libraryStats)
                .font(.caption.weight(.medium))
                .foregroundStyle(.secondary)
                .lineLimit(1)
                .minimumScaleFactor(0.82)
            Spacer(minLength: 0)
        }
        .padding(.horizontal, 13)
        .padding(.vertical, 10)
        .background {
            RoundedRectangle(cornerRadius: 14, style: .continuous)
                .fill(LinearGradient(colors: [Color.white.opacity(0.085), Color.white.opacity(0.025)],
                                     startPoint: .topLeading, endPoint: .bottomTrailing))
                .overlay {
                    RoundedRectangle(cornerRadius: 14, style: .continuous)
                        .stroke(Color.white.opacity(0.09), lineWidth: 1)
                }
        }
        .padding(.horizontal, 2)
        LazyVGrid(columns: columns, spacing: 22) {
            ForEach(filteredPlaylists) { playlist in
                NavigationLink(value: playlist.id) {
                    PlaylistCard(playlist: playlist)
                }
                // A plain style avoids a stale pressed/highlight appearance when
                // the system context menu or drag interaction is dismissed.
                .buttonStyle(.plain)
                .onDrag {
                    draggingPlaylistID = playlist.id
                    return NSItemProvider(object: playlist.id.uuidString as NSString)
                }
                .onDrop(
                    of: [UTType.text],
                    delegate: PlaylistGridReorderDelegate(
                        draggingPlaylistID: $draggingPlaylistID,
                        dragExitWorkItem: $dragExitWorkItem,
                        targetPlaylistID: playlist.id,
                        library: library
                    )
                )
                .contextMenu {
                    if playlist.id != LibraryStore.favoritesID {
                        Button(playlist.isPinned == true ? "Открепить" : "Закрепить", systemImage: playlist.isPinned == true ? "pin.slash" : "pin") {
                            library.setPlaylistPinned(id: playlist.id, isPinned: playlist.isPinned != true)
                        }
                        Button("Переместить выше", systemImage: "arrow.up") {
                            library.movePlaylist(id: playlist.id, offset: -1)
                        }
                        Button("Переместить ниже", systemImage: "arrow.down") {
                            library.movePlaylist(id: playlist.id, offset: 1)
                        }
                    }
                    Button("Название и обложка", systemImage: "pencil") { editing = IDBox(id: playlist.id) }
                    Button("Дублировать", systemImage: "plus.square.on.square") {
                        if let copyID = library.duplicatePlaylist(id: playlist.id) {
                            let copyName = library.playlist(id: copyID)?.title ?? "Копия плейлиста"
                            notice = Notice(title: "Готово", text: "Создан «\(copyName)».")
                        } else {
                            notice = Notice(title: "Ошибка", text: "Не удалось создать копию плейлиста.")
                        }
                    }
                    Button("Удалить", systemImage: "trash", role: .destructive) {
                        library.deletePlaylist(id: playlist.id)
                    }
                }
            }
        }
            if filteredPlaylists.isEmpty {
                Text(smartFilter == .all ? "В библиотеке пока нет плейлистов" : "По этому фильтру ничего не найдено")
                    .font(.subheadline)
                    .foregroundStyle(.secondary)
                    .frame(maxWidth: .infinity)
                    .padding(.vertical, 30)
            }
        }
        .padding(16)
    }

    private var searchContent: some View {
        let allHits = library.search(query)
        let hits = showPlayableOnly ? allHits.filter { $0.track.isPlayable } : allHits
        let matching = library.orderedPlaylists.filter { $0.title.localizedCaseInsensitiveContains(query) }
        return VStack(alignment: .leading, spacing: 10) {
            if !matching.isEmpty {
                Text("Плейлисты").font(.headline).padding(.top, 4)
                ForEach(matching) { p in
                    NavigationLink(value: p.id) {
                        HStack(spacing: 12) {
                            PlaylistCover(playlist: p).frame(width: 52)
                            VStack(alignment: .leading, spacing: 2) {
                                Text(p.title).lineLimit(1)
                                Text(p.summary).font(.caption).foregroundStyle(.secondary)
                            }
                            Spacer()
                        }
                    }
                    .buttonStyle(.plain)
                }
            }
            if !hits.isEmpty {
                Text("Треки").font(.headline).padding(.top, 8)
                ForEach(hits) { hit in
                    VStack(alignment: .leading, spacing: 2) {
                        TrackRow(track: hit.track, isCurrent: false, isPlaying: false)
                        Text("в плейлисте «\(hit.playlistTitle)»")
                            .font(.caption2).foregroundStyle(.secondary).padding(.leading, 60)
                    }
                    .contentShape(Rectangle())
                    .onTapGesture { play(hit) }
                }
            }
            if matching.isEmpty && hits.isEmpty {
                Text("Ничего не найдено").foregroundStyle(.secondary)
                    .frame(maxWidth: .infinity).padding(.top, 40)
            }
        }
        .padding(16)
    }

    private func play(_ hit: SearchHit) {
        guard let p = library.playlist(id: hit.playlistID) else { return }
        let list = p.playable
        if let idx = list.firstIndex(where: { $0.id == hit.track.id }) {
            player.play(list, startAt: idx)
        } else {
            notice = Notice(title: "Нет звука", text: "Открой плейлист и привяжи к треку VK-ссылку или файл.")
        }
    }

    private var emptyState: some View {
        VStack(spacing: 22) {
            ZStack {
                Circle()
                    .fill(Theme.accentGradient)
                    .opacity(0.18)
                    .frame(width: 156, height: 156)
                    .blur(radius: 18)
                RoundedRectangle(cornerRadius: 38, style: .continuous)
                    .fill(LinearGradient(
                        colors: [Color.white.opacity(0.13), Color.white.opacity(0.035)],
                        startPoint: .topLeading, endPoint: .bottomTrailing
                    ))
                    .frame(width: 126, height: 126)
                    .overlay {
                        Image(systemName: "music.note.list")
                            .font(.system(size: 54, weight: .medium))
                            .foregroundStyle(Theme.accentGradient)
                    }
                    .overlay {
                        RoundedRectangle(cornerRadius: 38, style: .continuous)
                            .stroke(Theme.accentGradient.opacity(0.42), lineWidth: 1)
                    }
                    .shadow(color: Theme.accentA.opacity(0.20), radius: 24, y: 12)
            }
            VStack(spacing: 8) {
                Text("Твоя музыка начинается здесь")
                    .font(.title2.bold())
                    .multilineTextAlignment(.center)
                Text("Создай библиотеку: добавь аудиофайлы, импортируй публичный плейлист или отдельный трек VK, перенеси плейлист из Яндекс Музыки.")
                    .font(.subheadline)
                    .foregroundStyle(.secondary)
                    .multilineTextAlignment(.center)
                    .fixedSize(horizontal: false, vertical: true)
                    .lineSpacing(3)
            }
            VStack(spacing: 10) {
                Button {
                    linkText = ""
                    showImport = true
                } label: {
                    Label("Импортировать по ссылке", systemImage: "link")
                        .frame(maxWidth: .infinity)
                }
                .buttonStyle(GradientButtonStyle())
                Button {
                    localImporterKind = .audio
                    showLocalImporter = true
                } label: {
                    Label("Добавить аудиофайлы", systemImage: "music.note.badge.plus")
                        .frame(maxWidth: .infinity)
                }
                .buttonStyle(SoftButtonStyle())
                Button {
                    localImporterKind = .folders
                    showLocalImporter = true
                } label: {
                    Label("Импортировать папку с музыкой", systemImage: "folder.badge.plus")
                        .frame(maxWidth: .infinity)
                }
                .buttonStyle(SoftButtonStyle())
            }
            .padding(14)
            .background(.ultraThinMaterial, in: RoundedRectangle(cornerRadius: 24, style: .continuous))
            .overlay(RoundedRectangle(cornerRadius: 24, style: .continuous)
                .stroke(Color.white.opacity(0.10), lineWidth: 1))
            VStack(spacing: 4) {
                Text("Поддерживаются локальные аудиофайлы")
                    .font(.caption.weight(.medium))
                    .foregroundStyle(.secondary)
                Text("После импорта треки появятся в отдельном плейлисте.")
                    .font(.caption2)
                    .foregroundStyle(.tertiary)
            }
        }
        .padding(.horizontal, 24)
        .padding(.vertical, 30)
        .frame(maxWidth: .infinity)
        .padding(.top, 28)
    }

    private func startImport(_ rawLink: String? = nil) {
        let link = rawLink ?? linkText
        let isYandexLink = YandexURL.isPlaylist(link) || YandexURL.isTrack(link)
        guard !isYandexLink || YandexCredentials.token != nil else {
            notice = Notice(title: "Сначала войди в Яндекс", text: "Подключи аккаунт Яндекса в настройках, затем повтори импорт. Плейлисты VK по-прежнему импортируются без входа.")
            return
        }
        isImporting = true
        Task {
            do {
                let importedID = try await library.importLink(link)
                let imported = library.playlist(id: importedID)
                let title = imported?.title ?? "Импорт завершён"
                let count = imported?.tracks.count ?? 0
                notice = Notice(title: "Готово", text: "«\(title)»: добавлено треков — \(count).")
            } catch {
                notice = Notice(title: "Ошибка", text: error.localizedDescription)
            }
            isImporting = false
        }
    }
}
