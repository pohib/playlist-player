import SwiftUI
import PhotosUI
import UniformTypeIdentifiers

private enum ImporterKind {
    case files, matchFolder
}

private enum PickerMode: Int, Identifiable {
    case move, copy
    var id: Int { rawValue }
}

struct PlaylistDetailView: View {
    let playlistID: UUID
    @EnvironmentObject var library: LibraryStore
    @EnvironmentObject var player: PlayerManager
    @EnvironmentObject var downloads: DownloadManager
    @State private var isBusy = false
    @State private var notice: Notice?
    @State private var showImporter = false
    @State private var importerKind: ImporterKind = .files
    @State private var showTrackAlert = false
    @State private var showWizard = false
    @State private var trackLink = ""
    @State private var isEditing = false
    @State private var selection = Set<UUID>()
    @State private var filter = ""
    @State private var showEditSheet = false
    @State private var editTrack: Track?
    @State private var linkTrack: Track?
    @State private var pickerMode: PickerMode?
    @State private var confirmDelete = false

    var body: some View {
        if let playlist = library.playlist(id: playlistID) {
            content(playlist)
        } else {
            Text("Плейлист удалён").foregroundStyle(.secondary)
        }
    }

    private func content(_ playlist: Playlist) -> some View {
        dialogs(chrome(listView(playlist), playlist))
    }

    private func listView(_ playlist: Playlist) -> some View {
        let query = filter.trimmingCharacters(in: .whitespaces)
        let visible = query.isEmpty ? playlist.tracks : playlist.tracks.filter {
            $0.title.localizedCaseInsensitiveContains(query) || $0.artist.localizedCaseInsensitiveContains(query)
        }
        let moveAction: ((IndexSet, Int) -> Void)? = (isEditing && query.isEmpty)
            ? { library.moveTracks(in: playlistID, from: $0, to: $1) } : nil
        return List {
            CustomSearchField(text: $filter, prompt: "Поиск в плейлисте")
                .padding(.vertical, 2)
                .listRowInsets(EdgeInsets(top: 8, leading: 14, bottom: 10, trailing: 14))
                .listRowBackground(Color.clear)
                .listRowSeparator(.hidden)

            header(playlist)
                .listRowBackground(Color.clear)
                .listRowSeparator(.hidden)

            ForEach(visible) { track in
                row(track, playlist: playlist)
            }
            .onMove(perform: moveAction)
        }
        .listStyle(.plain)
        .scrollContentBackground(.hidden)
        .environment(\.editMode, .constant(isEditing ? .active : .inactive))
        .safeAreaInset(edge: .bottom, spacing: 0) {
            if isEditing {
                editBar(playlist)
                    .padding(.horizontal, 12)
                    .padding(.bottom, 6)
            }
        }
        .miniPlayerInset()
        .background {
            ZStack(alignment: .top) {
                AppBackground()
                PlaylistCover(playlist: playlist)
                    .frame(width: 230, height: 230)
                    .scaleEffect(2)
                    .frame(width: 460, height: 460)
                    .blur(radius: 70)
                    .opacity(0.38)
                    .mask(LinearGradient(colors: [.black, .clear], startPoint: .top, endPoint: .bottom))
                    .ignoresSafeArea()
            }
        }
    }

    private func chrome<C: View>(_ view: C, _ playlist: Playlist) -> some View {
        view
        .navigationTitle(playlist.title)
        .navigationBarTitleDisplayMode(.inline)
        .toolbarBackground(.hidden, for: .navigationBar)
        .toolbar {
            ToolbarItemGroup(placement: .topBarTrailing) {
                if isBusy { ProgressView() }
                if (playlist.sourceURL != nil || playlist.appleMusicID != nil) && !isEditing {
                    Button { sync() } label: {
                        Image(systemName: "arrow.clockwise")
                    }
                    .disabled(isBusy)
                    .accessibilityLabel("Обновить плейлист из источника")
                }
                editToolsMenu(playlist)
                if isEditing {
                    Button("Готово") { isEditing = false; selection = [] }.fontWeight(.semibold)
                } else {
                    Button { isEditing = true; selection = []; filter = "" } label: {
                        Image(systemName: "pencil")
                    }
                    .accessibilityLabel("Редактировать плейлист")
                }
            }
        }
    }

    private func dialogs<C: View>(_ view: C) -> some View {
        view
        .fileImporter(isPresented: $showImporter,
                      allowedContentTypes: importerKind == .matchFolder ? [.folder] : [.audio],
                      allowsMultipleSelection: true) { result in
            switch result {
            case .success(let urls):
                let kind = importerKind
                Task {
                    if kind == .matchFolder {
                        let r = await library.matchFolder(urls, to: playlistID)
                        notice = Notice(title: "Сопоставление",
                                        text: "Найдено файлов для треков: \(r.matched) из \(r.total)")
                    } else {
                        let n = await library.addLocalFiles(urls, to: playlistID)
                        notice = Notice(title: n > 0 ? "Готово" : "Не удалось импортировать",
                                        text: n > 0 ? "Добавлено файлов: \(n)"
                                            : "Не удалось скопировать аудиофайлы. Проверь их доступность и повтори попытку.")
                    }
                }
            case .failure(let error):
                notice = Notice(title: "Ошибка выбора файлов", text: error.localizedDescription)
            }
        }
        .alert("Трек по ссылке", isPresented: $showTrackAlert) {
            TextField("Ссылка на трек", text: $trackLink)
                .textInputAutocapitalization(.never)
                .autocorrectionDisabled()
            Button("Добавить") { addTrack() }
            Button("Отмена", role: .cancel) {}
        } message: {
            Text("VK: vk.com/audio-123_456_abc · Яндекс: music.yandex.ru/album/…/track/…")
        }
        .confirmationDialog("Удалить выбранные треки (\(selection.count))?", isPresented: $confirmDelete,
                            titleVisibility: .visible) {
            Button("Удалить", role: .destructive) {
                library.deleteTracks(ids: selection, in: playlistID)
                selection = []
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
        .sheet(isPresented: $showEditSheet) { PlaylistEditSheet(playlistID: playlistID) }
        .sheet(isPresented: $showWizard) { LinkWizardSheet(playlistID: playlistID) }
        .sheet(item: $editTrack) { TrackEditSheet(playlistID: playlistID, track: $0) }
        .sheet(item: $linkTrack) { TrackLinkSheet(playlistID: playlistID, track: $0) }
        .sheet(item: $pickerMode) { mode in
            PlaylistPickerSheet(excluding: playlistID,
                                title: mode == .move ? "Переместить в…" : "Копировать в…") { dest in
                let n = library.transferTracks(ids: selection, from: playlistID, to: dest, move: mode == .move)
                notice = Notice(title: "Готово", text: (mode == .move ? "Перенесено треков: " : "Скопировано треков: ") + "\(n)")
                selection = []
            }
        }
    }

    

    private func editToolsMenu(_ playlist: Playlist) -> some View {
        Menu {
            Button("Название и обложка", systemImage: "photo") { showEditSheet = true }
            Menu("Сортировка", systemImage: "arrow.up.arrow.down") {
                Button("По названию") { sortTracks(by: .title, label: "по названию") }
                Button("По исполнителю") { sortTracks(by: .artist, label: "по исполнителю") }
                Button("По длительности") { sortTracks(by: .duration, label: "по длительности") }
                Button("В обратном порядке") { sortTracks(by: .reverse, label: "в обратном порядке") }
            }
            Divider()
            Button("Добавить трек по ссылке", systemImage: "link") {
                trackLink = ""
                showTrackAlert = true
            }
            Button("Добавить локальные файлы", systemImage: "doc.badge.plus") { openImporter(.files) }
            Button("Сопоставить треки с папкой", systemImage: "folder.badge.questionmark") { openImporter(.matchFolder) }
            Button("Подобрать звук из библиотеки", systemImage: "wand.and.stars") { autoMatch() }
            Button("Привязать звук по ссылкам VK", systemImage: "link.badge.plus") { showWizard = true }
            if !playlist.downloadableTracks.isEmpty {
                Divider()
                Button("Скачать для офлайн", systemImage: "arrow.down.circle") {
                    downloads.start(playlistID: playlistID, library: library)
                }
            }
            if playlist.sourceURL != nil {
                Divider()
                Button("Привести порядок к исходному", systemImage: "list.number") { sync(matchOrder: true) }
                    .disabled(isBusy)
                Toggle(isOn: Binding(
                    get: { playlist.removeMissingOnSync ?? false },
                    set: { library.setRemoveMissing($0, id: playlistID) }
                )) {
                    Label("Удалять пропавшие при обновлении", systemImage: "trash")
                }
            }
            Divider()
            ShareLink(item: exportText(playlist)) {
                Label("Поделиться списком треков", systemImage: "square.and.arrow.up")
            }
            Button("Дублировать плейлист", systemImage: "plus.square.on.square") {
                if let copyID = library.duplicatePlaylist(id: playlistID) {
                    let copyName = library.playlist(id: copyID)?.title ?? "Копия плейлиста"
                    notice = Notice(title: "Готово", text: "Создан «\(copyName)».")
                } else {
                    notice = Notice(title: "Ошибка", text: "Не удалось создать копию плейлиста.")
                }
            }
            Button("Удалить плейлист", systemImage: "trash", role: .destructive) {
                library.deletePlaylist(id: playlistID)
            }
        } label: {
            Image(systemName: "ellipsis.circle")
        }
        .accessibilityLabel("Действия с плейлистом")
    }

    private func exportText(_ p: Playlist) -> String {
        p.title + "\n" + p.tracks.enumerated()
            .map { "\($0.offset + 1). \($0.element.artist) — \($0.element.title)" }
            .joined(separator: "\n")
    }

    

    @ViewBuilder
    private func row(_ track: Track, playlist: Playlist) -> some View {
        let isCurrent = player.currentTrack?.id == track.id
        HStack(spacing: 10) {
            if isEditing {
                Image(systemName: selection.contains(track.id) ? "checkmark.circle.fill" : "circle")
                    .font(.title3)
                    .foregroundStyle(selection.contains(track.id) ? Theme.accentA : Color.secondary)
            }
            TrackRow(track: track, isCurrent: isCurrent, isPlaying: isCurrent && player.isPlaying)
        }
        .contentShape(Rectangle())
        .onTapGesture { tap(track, playlist) }
        .contextMenu {
            if track.isPlayable {
                Button("Играть следующим", systemImage: "text.insert") { player.playNext(track) }
                Button("Добавить в очередь", systemImage: "text.append") { player.enqueue(track) }
                Button(library.isFavorite(track) ? "Убрать из избранного" : "В избранное",
                       systemImage: library.isFavorite(track) ? "heart.slash" : "heart") {
                    library.toggleFavorite(track)
                }
            }
            Button("Изменить название и исполнителя", systemImage: "pencil") { editTrack = track }
            if track.source == .yandex || (!track.isPlayable && track.source != .appleMusic && track.source != .spotify) {
                Button("Привязать звук (VK или файл)", systemImage: "link.badge.plus") { linkTrack = track }
            }
            if let s = track.ymURL, let url = URL(string: s) {
                Button("Открыть в Яндекс Музыке", systemImage: "arrow.up.forward.app") { UIApplication.shared.open(url) }
            }
            if let s = track.appleMusicURL, let url = URL(string: s) {
                Button("Открыть в Apple Music", systemImage: "apple.logo") { UIApplication.shared.open(url) }
            }
            if let s = track.spotifyURL, let url = URL(string: s) {
                Button("Открыть в Spotify", systemImage: "music.note") { UIApplication.shared.open(url) }
            }
            if track.localFilename != nil && (track.isOfflineDownload == true || track.vkAudioId != nil || track.source == .yandex || track.source == .spotify) {
                Button("Удалить скачанный файл", systemImage: "arrow.down.circle", role: .destructive) {
                    if library.removeDownload(trackID: track.id, in: playlistID) {
                        notice = Notice(title: "Готово", text: "Офлайн-файл «\(track.title)» удалён. Трек остался в плейлисте.")
                    } else {
                        notice = Notice(title: "Ошибка", text: "Не удалось удалить офлайн-файл.")
                    }
                }
            }
            Button("Удалить из плейлиста", systemImage: "trash", role: .destructive) {
                library.deleteTracks(ids: [track.id], in: playlistID)
                notice = Notice(title: "Готово", text: "«\(track.title)» удалён из плейлиста.")
            }
        }
.listRowInsets(EdgeInsets(top: 2, leading: 12, bottom: 2, trailing: 12))
        .listRowBackground(Color.clear)
        .listRowSeparator(.hidden)
        .swipeActions(edge: .trailing, allowsFullSwipe: true) {
            if !isEditing {
                Button(role: .destructive) {
                    library.deleteTracks(ids: [track.id], in: playlistID)
                    notice = Notice(title: "Готово", text: "«\(track.title)» удалён из плейлиста.")
                } label: {
                    Label("Удалить", systemImage: "trash")
                }
            }
        }
    }

    private func tap(_ track: Track, _ playlist: Playlist) {
        if isEditing {
            if selection.contains(track.id) { selection.remove(track.id) } else { selection.insert(track.id) }
            return
        }
        if track.isPlayable {
            let list = playlist.playable
            if let idx = list.firstIndex(where: { $0.id == track.id }) { player.play(list, startAt: idx) }
        } else if track.source == .appleMusic {
            if let value = track.appleMusicURL, let url = URL(string: value) {
                UIApplication.shared.open(url)
            } else {
                notice = Notice(title: "Apple Music", text: "Для этой песни Apple Music не предоставил ссылку на оригинал.")
            }
        } else if track.source == .spotify {
            if let value = track.spotifyURL, let url = URL(string: value) {
                UIApplication.shared.open(url)
            }
        } else {
            linkTrack = track
        }
    }

    

    private func header(_ playlist: Playlist) -> some View {
        let missing = playlist.tracks.count - playlist.playable.count
        return VStack(spacing: 14) {
            PlaylistCover(playlist: playlist)
                .frame(width: 210)
                .shadow(color: .black.opacity(0.45), radius: 18, y: 10)
            VStack(spacing: 4) {
                Text(playlist.title).font(.title2.bold()).multilineTextAlignment(.center)
                Text(playlist.summary).font(.subheadline).foregroundStyle(.secondary)
                if let date = playlist.lastSyncedAt {
                    Text("Последнее обновление: \(date.formatted(Date.FormatStyle(date: .abbreviated, time: .shortened, locale: Locale(identifier: "ru_RU"))))")
                        .font(.caption).foregroundStyle(.secondary)
                }
            }
            if isEditing {
                Label("Режим редактирования", systemImage: "pencil")
                    .font(.subheadline.weight(.semibold))
                    .foregroundStyle(Theme.accentA)
                Button {
                    showEditSheet = true
                } label: {
                    Label("Название и обложка", systemImage: "photo")
                        .frame(maxWidth: .infinity)
                }
                .buttonStyle(SoftButtonStyle())
                .accessibilityHint("Изменить название или изображение плейлиста")
                Text("Выбирай треки нажатием, перетаскивай их за маркер слева. Другие действия со списком находятся в меню ⋯.")
                    .font(.caption).foregroundStyle(.secondary).multilineTextAlignment(.center)
            } else {
                HStack(spacing: 12) {
                    Button {
                        player.shuffle = false
                        player.play(playlist.playable, startAt: 0)
                    } label: {
                        Label("Играть", systemImage: "play.fill")
                    }
                    .buttonStyle(GradientButtonStyle())

                    Button {
                        let list = playlist.playable
                        player.shuffle = true
                        player.play(list, startAt: Int.random(in: 0..<max(list.count, 1)))
                    } label: {
                        Image(systemName: "shuffle")
                    }
                    .buttonStyle(SoftButtonStyle())
                }
                .disabled(playlist.playable.isEmpty)
            }

            if missing > 0 && !isEditing {
                VStack(spacing: 10) {
                    Label("Без звука: \(missing)", systemImage: "speaker.slash")
                        .font(.subheadline.weight(.semibold)).foregroundStyle(.orange)
                    HStack(spacing: 8) {
                        Button { autoMatch() } label: { Label("Из библиотеки", systemImage: "wand.and.stars") }
                            .buttonStyle(SoftButtonStyle())
                        Button { openImporter(.matchFolder) } label: { Label("Из папки", systemImage: "folder") }
                            .buttonStyle(SoftButtonStyle())
                    }
                    Button { showWizard = true } label: { Label("Привязать по ссылкам VK", systemImage: "link") }
                        .buttonStyle(SoftButtonStyle())
                    Text("Для полного доступа войди через Яндекс ID в настройках приложения. Альтернатива — привязать звук VK или локальный файл.")
                        .font(.caption2).foregroundStyle(.secondary).multilineTextAlignment(.center)
                }
                .padding(14)
                .glassCard(corner: 18)
            }
            if !isEditing { DownloadPanel(playlist: playlist) { notice = $0 } }
        }
        .frame(maxWidth: .infinity)
        .padding(.vertical, 8)
    }

    private func editBar(_ playlist: Playlist) -> some View {
        let allSelected = !playlist.tracks.isEmpty && selection.count == playlist.tracks.count
        let selectedTracks = playlist.tracks.filter { selection.contains($0.id) }
        let offlineCount = selectedTracks.filter {
            $0.localFilename != nil && ($0.isOfflineDownload == true || $0.vkAudioId != nil || $0.source == .yandex)
        }.count

        return HStack(spacing: 9) {
            Button {
                withAnimation(.snappy(duration: 0.2)) {
                    selection = allSelected ? [] : Set(playlist.tracks.map { $0.id })
                }
                Theme.haptic()
            } label: {
                Text(allSelected ? "Снять" : "Все")
                    .font(.caption.weight(.bold))
                    .foregroundStyle(.white)
                    .padding(.horizontal, 12)
                    .frame(height: 38)
                    .background(Theme.accentA.opacity(0.20), in: Capsule())
                    .overlay(Capsule().stroke(Theme.accentA.opacity(0.35), lineWidth: 1))
            }
            .buttonStyle(.plain)
            .accessibilityLabel(allSelected ? "Снять выделение" : "Выбрать все треки")

            VStack(alignment: .leading, spacing: 1) {
                Text("\(selection.count)")
                    .font(.subheadline.weight(.bold).monospacedDigit())
                    .foregroundStyle(.primary)
                Text("выбрано")
                    .font(.system(size: 9, weight: .medium, design: .rounded))
                    .foregroundStyle(.secondary)
            }
            .fixedSize()

            Spacer(minLength: 2)

            if selection.count == 1, let id = selection.first,
               let track = playlist.tracks.first(where: { $0.id == id }) {
                editActionButton("pencil", label: "Изменить выбранный трек") { editTrack = track }
                if track.source == .yandex || !track.isPlayable {
                    editActionButton("link", label: "Привязать звук к выбранному треку") { linkTrack = track }
                }
            }
            if offlineCount > 0 {
                editActionButton("arrow.down.circle", label: "Удалить офлайн-копии выбранных треков", tint: .orange) {
                    let removed = selectedTracks.reduce(0) { count, track in
                        count + (library.removeDownload(trackID: track.id, in: playlistID) ? 1 : 0)
                    }
                    notice = Notice(title: removed == offlineCount ? "Готово" : "Не всё удалено",
                                    text: "Удалено офлайн-файлов: \(removed) из \(offlineCount).")
                }
            }
            editActionButton("folder", label: "Переместить выбранные треки") { pickerMode = .move }
                .disabled(selection.isEmpty)
            editActionButton("doc.on.doc", label: "Копировать выбранные треки") { pickerMode = .copy }
                .disabled(selection.isEmpty)
            editActionButton("trash", label: "Удалить выбранные треки", tint: .red) { confirmDelete = true }
                .disabled(selection.isEmpty)
        }
        .padding(.horizontal, 11)
        .padding(.vertical, 9)
        .background(.regularMaterial, in: RoundedRectangle(cornerRadius: 20, style: .continuous))
        .overlay(RoundedRectangle(cornerRadius: 20, style: .continuous)
            .stroke(Color.white.opacity(0.12), lineWidth: 0.8))
        .shadow(color: .black.opacity(0.22), radius: 14, y: 6)
    }

    private func editActionButton(_ symbol: String, label: String, tint: Color = .white,
                                  action: @escaping () -> Void) -> some View {
        Button(action: action) {
            Image(systemName: symbol)
                .font(.system(size: 14, weight: .semibold))
                .foregroundStyle(tint)
                .frame(width: 34, height: 36)
                .background(Color.white.opacity(0.075), in: RoundedRectangle(cornerRadius: 11, style: .continuous))
                .overlay(RoundedRectangle(cornerRadius: 11, style: .continuous)
                    .stroke(Color.white.opacity(0.09), lineWidth: 0.7))
        }
        .buttonStyle(.plain)
        .accessibilityLabel(label)
    }

    

    private func openImporter(_ kind: ImporterKind) {
        importerKind = kind
        showImporter = true
    }

    private func sortTracks(by sort: TrackSort, label: String) {
        library.sortTracks(in: playlistID, by: sort)
        notice = Notice(title: "Готово", text: "Треки отсортированы \(label).")
    }

    private func autoMatch() {
        let n = library.autoMatchFromLibrary(id: playlistID)
        notice = Notice(title: "Подбор из библиотеки",
                        text: n > 0 ? "Найден звук для треков: \(n)" : "Совпадений в других плейлистах не найдено.")
    }

    private func sync(matchOrder: Bool = false) {
        isBusy = true
        Task {
            do {
                let r = try await library.syncPlaylist(id: playlistID, matchSourceOrder: matchOrder)
                var parts: [String] = []
                if r.added > 0 { parts.append("Добавлено: \(r.added)") }
                if r.removed > 0 { parts.append("Удалено: \(r.removed)") }
                if matchOrder { parts.append("Порядок приведён к исходному") }
                notice = Notice(title: "Обновление",
                                text: parts.isEmpty ? "Изменений нет, плейлист актуален" : parts.joined(separator: "\n"))
            } catch {
                notice = Notice(title: "Ошибка", text: error.localizedDescription)
            }
            isBusy = false
        }
    }

    private func addTrack() {
        let link = trackLink
        isBusy = true
        Task {
            do {
                let added = try await library.addTrackByLink(link, to: playlistID)
                notice = Notice(title: "Готово", text: added ? "Трек добавлен" : "Этот трек уже есть в плейлисте")
            } catch {
                notice = Notice(title: "Ошибка", text: error.localizedDescription)
            }
            isBusy = false
        }
    }
}



struct TrackEditSheet: View {
    let playlistID: UUID
    let track: Track
    @EnvironmentObject var library: LibraryStore
    @Environment(\.dismiss) private var dismiss
    @State private var title = ""
    @State private var artist = ""
    @State private var selectedPhoto: PhotosPickerItem?
    @State private var artworkData: Data?
    @State private var removeArtwork = false

    var body: some View {
        NavigationStack {
            Form {
                Section("Трек") {
                    TextField("Название", text: $title)
                    TextField("Исполнитель", text: $artist)
                }
                Section("Обложка трека") {
                    HStack(spacing: 14) {
                        Group {
                            if let artworkData, let image = UIImage(data: artworkData) {
                                Image(uiImage: image).resizable().scaledToFill()
                            } else if removeArtwork {
                                Image(systemName: "music.note")
                                    .font(.title2).foregroundStyle(.secondary)
                                    .frame(width: 76, height: 76)
                                    .background(.ultraThinMaterial, in: RoundedRectangle(cornerRadius: 12))
                            } else {
                                TrackCover(track: track, size: 76, corner: 12)
                            }
                        }
                        .frame(width: 76, height: 76)
                        .clipShape(RoundedRectangle(cornerRadius: 12, style: .continuous))

                        VStack(alignment: .leading, spacing: 8) {
                            PhotosPicker(selection: $selectedPhoto, matching: .images, photoLibrary: .shared()) {
                                Label("Выбрать изображение", systemImage: "photo")
                            }
                            .tint(Theme.accentA)
                            if track.customArtworkFilename != nil || artworkData != nil {
                                Button("Вернуть исходную обложку", role: .destructive) {
                                    artworkData = nil
                                    selectedPhoto = nil
                                    removeArtwork = true
                                }
                                .font(.footnote)
                            }
                        }
                    }
                    Text("Своя обложка хранится в библиотеке приложения и не заменяется при обновлении плейлиста.")
                        .font(.footnote).foregroundStyle(.secondary)
                }
                Section {
                    Text("Правки хранятся на устройстве и не меняются при обновлении плейлиста.")
                        .font(.footnote).foregroundStyle(.secondary)
                }
            }
            .textFieldStyle(GlassTextFieldStyle())
            .scrollContentBackground(.hidden)
            .background { AppBackground() }
            .navigationTitle("Изменить трек")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .topBarLeading) { Button("Отмена") { dismiss() } }
                ToolbarItem(placement: .topBarTrailing) {
                    Button("Сохранить") {
                        library.updateTrack(track.id, in: playlistID, title: title, artist: artist,
                                            artworkData: artworkData, removeCustomArtwork: removeArtwork)
                        dismiss()
                    }
                    .fontWeight(.semibold)
                    .disabled(title.trimmingCharacters(in: .whitespaces).isEmpty)
                }
            }
            .onAppear { title = track.title; artist = track.artist }
            .onChange(of: selectedPhoto) { _, item in
                guard let item else { return }
                Task {
                    artworkData = try? await item.loadTransferable(type: Data.self)
                    if artworkData != nil { removeArtwork = false }
                }
            }
        }
        .preferredColorScheme(AppearanceTheme.selected.colorScheme)
    }
}

struct TrackLinkSheet: View {
    let playlistID: UUID
    let track: Track
    @EnvironmentObject var library: LibraryStore
    @Environment(\.dismiss) private var dismiss
    @State private var link = ""
    @State private var isBusy = false
    @State private var message: String?
    @State private var showFile = false

    var body: some View {
        NavigationStack {
            ScrollView {
                VStack(spacing: 16) {
                    TrackCover(track: track, size: 120)
                    VStack(spacing: 4) {
                        Text(track.title).font(.headline).multilineTextAlignment(.center)
                        Text(track.artist).foregroundStyle(.secondary)
                    }
                    Text("У этого трека нет звука. Привяжи ссылку на тот же трек в VK или выбери аудиофайл с устройства. Название и исполнитель останутся как есть.")
                        .font(.footnote).foregroundStyle(.secondary).multilineTextAlignment(.center)

                    TextField("Ссылка на трек VK", text: $link)
                        .textFieldStyle(GlassTextFieldStyle())
                        .textInputAutocapitalization(.never)
                        .autocorrectionDisabled()
                    Button {
                        attachVK()
                    } label: {
                        Label("Привязать трек VK", systemImage: "link")
                    }
                    .buttonStyle(GradientButtonStyle())
                    .disabled(link.trimmingCharacters(in: .whitespaces).isEmpty || isBusy)

                    Button { showFile = true } label: {
                        Label("Выбрать аудиофайл", systemImage: "doc.badge.plus")
                    }
                    .buttonStyle(SoftButtonStyle())

                    if let s = track.ymURL, let url = URL(string: s) {
                        Button { UIApplication.shared.open(url) } label: {
                            Label("Открыть в Яндекс Музыке", systemImage: "arrow.up.forward.app")
                        }
                        .buttonStyle(SoftButtonStyle())
                    }
                    if isBusy { ProgressView() }
                    if let message { Text(message).font(.footnote).foregroundStyle(.red) }
                }
                .padding(24)
            }
            .background { AppBackground() }
            .navigationTitle("Привязать звук")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .topBarLeading) { Button("Закрыть") { dismiss() } }
            }
            .fileImporter(isPresented: $showFile, allowedContentTypes: [.audio],
                          allowsMultipleSelection: false) { result in
                guard case .success(let urls) = result, let url = urls.first else { return }
                isBusy = true
                Task {
                    let ok = await library.linkFile(trackID: track.id, in: playlistID, url: url)
                    isBusy = false
                    if ok { dismiss() } else { message = "Не удалось добавить файл." }
                }
            }
        }
        .preferredColorScheme(AppearanceTheme.selected.colorScheme)
    }

    private func attachVK() {
        isBusy = true
        message = nil
        let text = link
        Task {
            do {
                try await library.linkVKTrack(trackID: track.id, in: playlistID, url: text)
                dismiss()
            } catch {
                message = error.localizedDescription
            }
            isBusy = false
        }
    }
}




