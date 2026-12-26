import SwiftUI
import PhotosUI
import UniformTypeIdentifiers

struct ImportLinkSheet: View {
    let onImport: (String) -> Void
    @Environment(\.dismiss) private var dismiss
    @State private var link = ""
    @State private var isYandexConnected = YandexCredentials.token != nil
    @State private var showYandexSettings = false
    @FocusState private var isLinkFieldFocused: Bool

    private var isUnsupportedVKPlaylistLink: Bool {
        VKURL.isUnsupportedPlaylistLink(link)
    }

    private var isYandexLink: Bool {
        YandexURL.isPlaylist(link) || YandexURL.isTrack(link)
    }

    private var canImport: Bool {
        !link.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty
            && (!isYandexLink || isYandexConnected)
    }

    var body: some View {
        NavigationStack {
            ScrollViewReader { scrollProxy in
                ScrollView {
                VStack(alignment: .leading, spacing: 18) {
                    VStack(alignment: .leading, spacing: 8) {
                        Image(systemName: "link.circle.fill")
                            .font(.system(size: 34))
                            .foregroundStyle(Theme.accentGradient)
                        Text("Добавить музыку").font(.title2.bold())
                        Text("Вставь ссылку на публичный плейлист или отдельный трек VK, Яндекс Музыки или Apple Music — мы создадим плейлист в медиатеке.")
                            .font(.subheadline).foregroundStyle(.secondary)
                    }

                    VStack(alignment: .leading, spacing: 12) {
                        HStack(spacing: 10) {
                            Image(systemName: "apple.logo")
                                .font(.title3)
                                .foregroundStyle(.white)
                                .frame(width: 40, height: 40)
                                .background(Theme.surface, in: RoundedRectangle(cornerRadius: 12))
                            VStack(alignment: .leading, spacing: 3) {
                                Text("Apple Music").font(.headline)
                                Text("Вход через системное разрешение iOS")
                                    .font(.caption).foregroundStyle(.secondary)
                            }
                            Spacer()
                            Image(systemName: "checkmark.circle")
                                .foregroundStyle(.secondary)
                        }
                        Text("Можно импортировать публичные ссылки на треки и плейлисты, а также выбрать плейлисты из личной медиатеки через кнопку «+».")
                            .font(.footnote).foregroundStyle(.secondary)
                    }

                    VStack(alignment: .leading, spacing: 12) {
                        HStack(spacing: 10) {
                            Image(systemName: "music.note")
                                .font(.title3)
                                .foregroundStyle(Theme.accentA)
                                .frame(width: 40, height: 40)
                                .background(Theme.accentA.opacity(0.14), in: RoundedRectangle(cornerRadius: 12))
                            VStack(alignment: .leading, spacing: 3) {
                                Text("Яндекс Музыка").font(.headline)
                                Text(isYandexConnected ? "Аккаунт подключён" : "Сначала подключи аккаунт")
                                    .font(.caption).foregroundStyle(isYandexConnected ? .green : .secondary)
                            }
                            Spacer()
                            Image(systemName: isYandexConnected ? "checkmark.circle.fill" : "lock.circle")
                                .foregroundStyle(isYandexConnected ? .green : .secondary)
                        }
                        if !isYandexConnected {
                            Text("Чтобы добавлять треки и плейлисты из Яндекс Музыки, сначала войди в аккаунт.")
                                .font(.footnote).foregroundStyle(.secondary)
                            Button {
                                showYandexSettings = true
                            } label: {
                                Label("Войти в Яндекс", systemImage: "person.crop.circle.badge.checkmark")
                            }
                            .buttonStyle(GradientButtonStyle())
                        } else {
                            Text("Готово к импорту: вставь ссылку на трек или плейлист Яндекса ниже.")
                                .font(.footnote).foregroundStyle(.secondary)
                        }
                    }
                    .padding(16)
                    .background(.ultraThinMaterial, in: RoundedRectangle(cornerRadius: 20, style: .continuous))
                    .overlay(RoundedRectangle(cornerRadius: 20, style: .continuous)
                        .stroke(Theme.accentA.opacity(0.18), lineWidth: 1))

                    VStack(alignment: .leading, spacing: 10) {
                        HStack(spacing: 10) {
                            Image(systemName: "person.2.fill")
                                .font(.title3)
                                .foregroundStyle(.white)
                                .frame(width: 40, height: 40)
                                .background(Color.blue.opacity(0.7), in: RoundedRectangle(cornerRadius: 12))
                            VStack(alignment: .leading, spacing: 3) {
                                Text("ВКонтакте").font(.headline)
                                Text("Можно импортировать публичный плейлист или отдельный трек")
                                    .font(.caption).foregroundStyle(.secondary)
                            }
                            Spacer()
                            Image(systemName: "checkmark.circle.fill").foregroundStyle(.green)
                        }
                        Text("Для импорта используй ссылку на публичный плейлист или отдельную аудиозапись VK. Плейлист должен быть доступен без авторизации:")
                            .font(.subheadline.weight(.semibold))
                        Text("1. Открой нужный плейлист в приложении VK.\n2. Нажми «Поделиться».\n3. Выбери «Поделиться через…».\n4. В системном меню нажми «Скопировать».")
                            .font(.footnote).foregroundStyle(.secondary)
                            .fixedSize(horizontal: false, vertical: true)
                        Text("Нужный формат:")
                            .font(.caption.weight(.semibold)).foregroundStyle(.secondary)
                        Text("https://vk.ru/music/playlist/241688629_5_b8781ccec850436700")
                            .font(.caption.monospaced())
                            .textSelection(.enabled)
                            .fixedSize(horizontal: false, vertical: true)
                    }
                    .padding(16)
                    .background(.ultraThinMaterial, in: RoundedRectangle(cornerRadius: 20, style: .continuous))

                    VStack(alignment: .leading, spacing: 8) {
                        Text("Ссылка").font(.subheadline.weight(.semibold))
                        TextField("Ссылка на плейлист или трек", text: $link)
                            .textFieldStyle(GlassTextFieldStyle())
                            .textInputAutocapitalization(.never)
                            .autocorrectionDisabled()
                            .keyboardType(.URL)
                            .focused($isLinkFieldFocused)
                            .id("import-link-input")
                        if isUnsupportedVKPlaylistLink {
                            Label("Эта ссылка может не сработать без ключа доступа VK.", systemImage: "exclamationmark.triangle.fill")
                                .font(.caption.weight(.medium)).foregroundStyle(.orange)
                            Text("VK скопировал ссылку вида audio_playlist241688629_71 без ключа доступа. Импорт всё равно будет запущен, но VK может не отдать содержимое. Для лучшего результата скопируй ссылку через «Поделиться» → «Поделиться через…» → «Скопировать» — формат music/playlist/OWNER_ID_PLAYLIST_ID_ACCESS_KEY.")
                                .font(.footnote).foregroundStyle(.secondary)
                                .fixedSize(horizontal: false, vertical: true)
                        } else if isYandexLink && !isYandexConnected {
                            Label("Для этой ссылки нужен вход в Яндекс", systemImage: "info.circle")
                                .font(.caption).foregroundStyle(.orange)
                        }
                    }

                    Button {
                        let value = link.trimmingCharacters(in: .whitespacesAndNewlines)
                        dismiss()
                        onImport(value)
                    } label: {
                        Label("Импортировать", systemImage: "arrow.down.circle.fill")
                    }
                    .buttonStyle(GradientButtonStyle())
                    .disabled(!canImport)
                    .opacity(canImport ? 1 : 0.55)
                }
                .padding(20)
                }
                .scrollDismissesKeyboard(.interactively)
                .onChange(of: isLinkFieldFocused) { _, focused in
                    guard focused else { return }
                    DispatchQueue.main.asyncAfter(deadline: .now() + 0.35) {
                        withAnimation(.easeOut(duration: 0.22)) {
                            scrollProxy.scrollTo("import-link-input", anchor: .bottom)
                        }
                    }
                }
            }
            .background { AppBackground() }
            .navigationTitle("Импорт")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .topBarTrailing) {
                    Button("Готово") { dismiss() }
                }
            }
        }
        .sheet(isPresented: $showYandexSettings, onDismiss: {
            isYandexConnected = YandexCredentials.token != nil
        }) {
            AppSettingsView()
                .presentationDetents([.large])
                .presentationDragIndicator(.visible)
        }
        .preferredColorScheme(AppearanceTheme.selected.colorScheme)
    }
}



struct YandexAccountPlaylistsSheet: View {
    @EnvironmentObject private var library: LibraryStore
    @Environment(\.dismiss) private var dismiss
    @State private var playlists: [YandexAccountPlaylist] = []
    @State private var selected = Set<String>()
    @State private var isLoading = true
    @State private var isImporting = false
    @State private var errorMessage: String?
    @State private var resultMessage: String?
    @State private var completed = 0
    @State private var failed = 0

    private var allSelected: Bool {
        !playlists.isEmpty && selected.count == playlists.count
    }

    var body: some View {
        NavigationStack {
            Group {
                if isLoading {
                    VStack(spacing: 12) {
                        ProgressView()
                        Text("Загружаем плейлисты аккаунта…")
                            .font(.subheadline).foregroundStyle(.secondary)
                    }
                    .frame(maxWidth: .infinity, maxHeight: .infinity)
                } else if let errorMessage {
                    ContentUnavailableView {
                        Label("Не удалось загрузить", systemImage: "exclamationmark.triangle")
                    } description: {
                        Text(errorMessage)
                    } actions: {
                        Button("Повторить") { loadPlaylists() }
                            .buttonStyle(GradientButtonStyle())
                    }
                } else if playlists.isEmpty {
                    ContentUnavailableView("Плейлистов нет", systemImage: "music.note.list",
                                           description: Text("В привязанном аккаунте не найдено доступных плейлистов."))
                } else {
                    VStack(spacing: 0) {
                        HStack {
                            VStack(alignment: .leading, spacing: 3) {
                                Text("Твоя медиатека Яндекс").font(.headline)
                                Text("\(playlists.count) плейлистов · выбрано \(selected.count)")
                                    .font(.caption).foregroundStyle(.secondary)
                            }
                            Spacer()
                            if !playlists.isEmpty {
                                Button(allSelected ? "Снять всё" : "Выбрать все") {
                                    selected = allSelected ? [] : Set(playlists.map(\.id))
                                }
                                .font(.subheadline.weight(.semibold))
                                .foregroundStyle(Theme.accentA)
                            }
                        }
                        .padding(.horizontal, 18)
                        .padding(.vertical, 14)

                        if playlists.isEmpty {
                            ContentUnavailableView(
                                "Плейлистов нет",
                                systemImage: "music.note.list",
                                description: Text("Импортируй плейлисты из своего аккаунта Яндекс Музыки.")
                            )
                            .frame(maxWidth: .infinity, maxHeight: .infinity)
                        } else {
                            List {
                                ForEach(playlists) { playlist in
                                Button {
                                    if selected.contains(playlist.id) {
                                        selected.remove(playlist.id)
                                    } else {
                                        selected.insert(playlist.id)
                                    }
                                } label: {
                                    HStack(spacing: 12) {
                                        AsyncImage(url: playlist.coverURL.flatMap(URL.init(string:))) { phase in
                                            if let image = phase.image {
                                                image.resizable().scaledToFill()
                                            } else {
                                                RoundedRectangle(cornerRadius: 10)
                                                    .fill(Theme.accentA.opacity(0.16))
                                                    .overlay(Image(systemName: "music.note").foregroundStyle(Theme.accentA))
                                            }
                                        }
                                        .frame(width: 52, height: 52)
                                        .clipShape(RoundedRectangle(cornerRadius: 10))
                                        VStack(alignment: .leading, spacing: 4) {
                                            Text(playlist.title)
                                                .font(.subheadline.weight(.semibold))
                                                .foregroundStyle(.primary)
                                                .lineLimit(2)
                                            Text("\(playlist.trackCount) треков")
                                                .font(.caption).foregroundStyle(.secondary)
                                        }
                                        Spacer(minLength: 4)
                                        Image(systemName: selected.contains(playlist.id) ? "checkmark.circle.fill" : "circle")
                                            .font(.title2)
                                            .foregroundStyle(selected.contains(playlist.id) ? Theme.accentA : .secondary)
                                    }
                                    .contentShape(Rectangle())
                                }
                                .buttonStyle(.plain)
                                .listRowBackground(Color.white.opacity(0.045))
                                .listRowSeparator(.hidden)
                            }
                        }
                            .listStyle(.plain)
                            .scrollContentBackground(.hidden)
                        }

                        VStack(spacing: 9) {
                            if let resultMessage {
                                Text(resultMessage)
                                    .font(.footnote)
                                    .foregroundStyle(failed == 0 ? .green : .orange)
                                    .multilineTextAlignment(.center)
                            }
                            Button {
                                importSelected()
                            } label: {
                                if isImporting {
                                    ProgressView().tint(.white)
                                        .frame(maxWidth: .infinity)
                                } else {
                                    Label("Перенести выбранные · \(selected.count)", systemImage: "arrow.down.to.line")
                                        .frame(maxWidth: .infinity)
                                }
                            }
                            .buttonStyle(GradientButtonStyle())
                            .disabled(selected.isEmpty || isImporting)
                        }
                        .padding(16)
                        .background(.ultraThinMaterial)
                    }
                }
            }
            .background { AppBackground() }
            .navigationTitle("Плейлисты Яндекса")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .topBarLeading) {
                    Button("Закрыть") { dismiss() }
                }
                ToolbarItem(placement: .topBarTrailing) {
                    Button {
                        loadPlaylists()
                    } label: {
                        Image(systemName: "arrow.clockwise")
                    }
                    .disabled(isLoading || isImporting)
                    .accessibilityLabel("Обновить список")
                }
            }
            .overlay {
                if isImporting {
                    VStack(spacing: 8) {
                        ProgressView(value: Double(completed + failed), total: Double(max(selected.count, 1)))
                        Text("Переносим плейлисты…")
                            .font(.subheadline.weight(.medium))
                        Text("Готово: \(completed + failed) из \(selected.count)")
                            .font(.caption).foregroundStyle(.secondary)
                    }
                    .padding(20)
                    .frame(maxWidth: 250)
                    .background(.regularMaterial, in: RoundedRectangle(cornerRadius: 18))
                    .shadow(radius: 18)
                }
            }
        }
        .task { loadPlaylists() }
        .preferredColorScheme(AppearanceTheme.selected.colorScheme)
    }

    private func loadPlaylists() {
        guard !isLoading || playlists.isEmpty else { return }
        isLoading = true
        errorMessage = nil
        resultMessage = nil
        Task {
            do {
                let items = try await YandexClient.shared.fetchAccountPlaylists()
                playlists = items
                selected = Set(items.map(\.id))
                errorMessage = nil
            } catch {
                errorMessage = error.localizedDescription
            }
            isLoading = false
        }
    }

    private func importSelected() {
        let chosen = playlists.filter { selected.contains($0.id) }
        guard !chosen.isEmpty else { return }
        isImporting = true
        completed = 0
        failed = 0
        resultMessage = nil
        Task {
            for item in chosen {
                do {
                    _ = try await library.importYandexPlaylist(url: item.url)
                    completed += 1
                } catch {
                    failed += 1
                }
            }
            isImporting = false
            resultMessage = failed == 0
                ? "Готово! Перенесено плейлистов: \(completed)."
                : "Перенесено: \(completed). Не удалось: \(failed). Неудачные плейлисты можно повторить отдельно."
            if failed == 0 { selected.removeAll() }
        }
    }
}



struct AppleMusicAccountPlaylistsSheet: View {
    @EnvironmentObject private var library: LibraryStore
    @Environment(\.dismiss) private var dismiss
    @State private var playlists: [AppleMusicLibraryPlaylist] = []
    @State private var selected = Set<String>()
    @State private var isLoading = true
    @State private var isImporting = false
    @State private var errorMessage: String?
    @State private var resultMessage: String?
    @State private var completed = 0
    @State private var failed = 0

    private var allSelected: Bool {
        !playlists.isEmpty && selected.count == playlists.count
    }

    var body: some View {
        NavigationStack {
            Group {
                if isLoading {
                    VStack(spacing: 12) {
                        ProgressView()
                        Text("Загружаем медиатеку Apple Music…")
                            .font(.subheadline).foregroundStyle(.secondary)
                    }
                    .frame(maxWidth: .infinity, maxHeight: .infinity)
                } else if let errorMessage {
                    ContentUnavailableView {
                        Label("Не удалось загрузить", systemImage: "exclamationmark.triangle")
                    } description: {
                        Text(errorMessage)
                    } actions: {
                        Button("Повторить") { loadPlaylists() }
                            .buttonStyle(GradientButtonStyle())
                    }
                } else {
                    VStack(spacing: 0) {
                        HStack {
                            VStack(alignment: .leading, spacing: 3) {
                                Text("Твоя медиатека Apple Music").font(.headline)
                                Text("\(playlists.count) плейлистов · выбрано \(selected.count)")
                                    .font(.caption).foregroundStyle(.secondary)
                            }
                            Spacer()
                            Button(allSelected ? "Снять всё" : "Выбрать все") {
                                selected = allSelected ? [] : Set(playlists.map(\.id))
                            }
                            .font(.subheadline.weight(.semibold))
                            .foregroundStyle(Theme.accentA)
                        }
                        .padding(.horizontal, 18)
                        .padding(.vertical, 14)

                        Button { importAllSongs() } label: {
                            Label("Импортировать все песни медиатеки", systemImage: "music.note.list")
                                .frame(maxWidth: .infinity)
                        }
                        .buttonStyle(SoftButtonStyle())
                        .padding(.horizontal, 18)
                        .padding(.bottom, 8)
                        .disabled(isImporting)

                        List {
                            ForEach(playlists) { playlist in
                                Button {
                                    if selected.contains(playlist.id) {
                                        selected.remove(playlist.id)
                                    } else {
                                        selected.insert(playlist.id)
                                    }
                                } label: {
                                    HStack(spacing: 12) {
                                        Image(systemName: "music.note.list")
                                            .font(.title3)
                                            .foregroundStyle(Theme.accentA)
                                            .frame(width: 52, height: 52)
                                            .background(Theme.accentA.opacity(0.14), in: RoundedRectangle(cornerRadius: 10))
                                        VStack(alignment: .leading, spacing: 4) {
                                            Text(playlist.title)
                                                .font(.subheadline.weight(.semibold))
                                                .foregroundStyle(.primary)
                                                .lineLimit(2)
                                            Text("Плейлист Apple Music")
                                                .font(.caption).foregroundStyle(.secondary)
                                        }
                                        Spacer(minLength: 4)
                                        Image(systemName: selected.contains(playlist.id) ? "checkmark.circle.fill" : "circle")
                                            .font(.title2)
                                            .foregroundStyle(selected.contains(playlist.id) ? Theme.accentA : .secondary)
                                    }
                                    .contentShape(Rectangle())
                                }
                                .buttonStyle(.plain)
                                .listRowBackground(Color.white.opacity(0.045))
                                .listRowSeparator(.hidden)
                            }
                        }
                        .listStyle(.plain)
                        .scrollContentBackground(.hidden)

                        VStack(spacing: 9) {
                            if let resultMessage {
                                Text(resultMessage)
                                    .font(.footnote)
                                    .foregroundStyle(failed == 0 ? .green : .orange)
                                    .multilineTextAlignment(.center)
                            }
                            Button { importSelected() } label: {
                                if isImporting {
                                    ProgressView().tint(.white).frame(maxWidth: .infinity)
                                } else {
                                    Label("Импортировать · \(selected.count)", systemImage: "arrow.down.to.line")
                                        .frame(maxWidth: .infinity)
                                }
                            }
                            .buttonStyle(GradientButtonStyle())
                            .disabled(selected.isEmpty || isImporting)
                        }
                        .padding(16)
                        .background(.ultraThinMaterial)
                    }
                }
            }
            .background { AppBackground() }
            .navigationTitle("Плейлисты Apple Music")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .topBarLeading) {
                    Button("Закрыть") { dismiss() }
                }
                ToolbarItem(placement: .topBarTrailing) {
                    Button { loadPlaylists() } label: {
                        Image(systemName: "arrow.clockwise")
                    }
                    .disabled(isLoading || isImporting)
                    .accessibilityLabel("Обновить список")
                }
            }
            .task { if isLoading { loadPlaylists() } }
        }
        .preferredColorScheme(AppearanceTheme.selected.colorScheme)
    }

    private func loadPlaylists() {
        isLoading = true
        errorMessage = nil
        resultMessage = nil
        Task {
            do {
                playlists = try await AppleMusicClient.shared.fetchLibraryPlaylists()
                selected = Set(playlists.map(\.id))
            } catch {
                errorMessage = error.localizedDescription
            }
            isLoading = false
        }
    }

    private func importAllSongs() {
        isImporting = true
        resultMessage = nil
        Task {
            do {
                let id = try await library.importAppleMusicLibrarySongs()
                completed = library.playlist(id: id)?.tracks.count ?? 0
                failed = 0
                resultMessage = "Импортировано песен из медиатеки: \(completed)."
            } catch {
                failed = 1
                resultMessage = error.localizedDescription
            }
            isImporting = false
        }
    }

    private func importSelected() {
        let chosen = playlists.filter { selected.contains($0.id) }
        guard !chosen.isEmpty else { return }
        isImporting = true
        completed = 0
        failed = 0
        resultMessage = nil
        Task {
            for item in chosen {
                do {
                    _ = try await library.importAppleMusicLibraryPlaylist(id: item.id)
                    completed += 1
                } catch {
                    failed += 1
                }
            }
            isImporting = false
            resultMessage = failed == 0
                ? "Готово! Импортировано плейлистов: \(completed)."
                : "Импортировано: \(completed). Не удалось: \(failed). Повтори импорт неудачных плейлистов отдельно."
            if failed == 0 { selected.removeAll() }
        }
    }
}



private enum UpdateInstaller: String, CaseIterable, Identifiable {
    case sideloadly
    case altStore
    case sideStore
    case trollStore
    case scarlet
    case feather
    case esign
    case gBox

    var id: String { rawValue }

    var title: String {
        switch self {
        case .sideloadly: "Sideloadly"
        case .altStore: "AltStore Classic"
        case .sideStore: "SideStore"
        case .trollStore: "TrollStore"
        case .scarlet: "Scarlet"
        case .feather: "Feather"
        case .esign: "ESign"
        case .gBox: "GBox"
        }
    }

    static let sourceURL = URL(string: "https://github.com/pohib/ios-playlist-player/releases/download/ios-latest/altstore-source.json")!
    static let altStoreSourceURL = URL(string: "altstore-classic://source?url=https%3A%2F%2Fgithub.com%2Fpohib%2Fios-playlist-player%2Freleases%2Fdownload%2Fios-latest%2Faltstore-source.json")!
    static let sideStoreSourceURL = URL(string: "sidestore://source?url=https%3A%2F%2Fgithub.com%2Fpohib%2Fios-playlist-player%2Freleases%2Fdownload%2Fios-latest%2Faltstore-source.json")!
}

private struct SettingsGlassCard<Content: View>: View {
    let title: String
    let content: Content

    init(title: String, @ViewBuilder content: () -> Content) {
        self.title = title
        self.content = content()
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 13) {
            Text(title)
                .font(.headline.weight(.semibold))
                .foregroundStyle(Theme.primaryText)

            content
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .padding(16)
        .background {
            RoundedRectangle(cornerRadius: 19, style: .continuous)
                .fill(Theme.surface.opacity(0.94))
                .overlay {
                    RoundedRectangle(cornerRadius: 19, style: .continuous)
                        .fill(
                            LinearGradient(
                                colors: [Color.white.opacity(0.055), Color.white.opacity(0.018)],
                                startPoint: .topLeading,
                                endPoint: .bottomTrailing
                            )
                        )
                }
                .shadow(color: Theme.accentB.opacity(0.08), radius: 9, y: 4)
        }
        .overlay {
            RoundedRectangle(cornerRadius: 19, style: .continuous)
                .stroke(Color.white.opacity(0.10), lineWidth: 0.8)
                .allowsHitTesting(false)
        }
    }
}

private struct PlaybackSettingsCard: View {
    @EnvironmentObject private var player: PlayerManager
    @State private var showSleepTimer = false

    var body: some View {
        SettingsGlassCard(title: "Воспроизведение") {
            VStack(alignment: .leading, spacing: 12) {
                Picker("Скорость", selection: $player.playbackRate) {
                    ForEach([Float(0.75), 1.0, 1.25, 1.5, 2.0], id: \.self) { rate in
                        Text(rate == 1 ? "Обычная (1×)" : String(format: "%g×", rate)).tag(rate)
                    }
                }
                Button {
                    showSleepTimer = true
                } label: {
                    Label("Таймер сна", systemImage: "moon.zzz")
                }
            }
        }
        .sheet(isPresented: $showSleepTimer) { SleepTimerSheet() }
    }
}

private struct ResetSettingsCard: View {
    @EnvironmentObject private var player: PlayerManager
    @AppStorage("app.haptics.enabled") private var hapticsEnabled = true
    @AppStorage("app.keepScreenAwake") private var keepScreenAwake = false
    @AppStorage("app.coverAnimation.enabled") private var coverAnimationEnabled = true
    @AppStorage("app.accentTheme") private var accentTheme = AccentTheme.systemDefault.rawValue
    @AppStorage("app.appearanceTheme") private var appearanceTheme = AppearanceTheme.classic.rawValue
    @AppStorage("app.spectrum.mini.enabled") private var miniSpectrumEnabled = false
    @AppStorage("app.spectrum.playlist.enabled") private var playlistSpectrumEnabled = false
    @AppStorage("app.spectrum.full.enabled") private var fullSpectrumEnabled = true
    @AppStorage("app.spectrum.refreshRate") private var spectrumRefreshRate = 120
    @AppStorage("app.listening.recent.enabled") private var showRecentListening = false
    @AppStorage("app.listening.stats.enabled") private var showListeningStats = false

    var body: some View {
        SettingsGlassCard(title: "Сброс") {
            Button("Сбросить настройки приложения", role: .destructive) {
                hapticsEnabled = true
                keepScreenAwake = false
                coverAnimationEnabled = true
                accentTheme = AccentTheme.systemDefault.rawValue
                appearanceTheme = AppearanceTheme.classic.rawValue
                miniSpectrumEnabled = false
                playlistSpectrumEnabled = false
                fullSpectrumEnabled = true
                spectrumRefreshRate = 120
                showRecentListening = false
                showListeningStats = false
                player.playbackRate = 1
            }
        }
    }
}


struct AppSettingsView: View {
    @Environment(\.dismiss) private var dismiss
        @AppStorage("app.haptics.enabled") private var hapticsEnabled = true
    @AppStorage("app.keepScreenAwake") private var keepScreenAwake = false
    @AppStorage("app.coverAnimation.enabled") private var coverAnimationEnabled = true
    @AppStorage("app.accentTheme") private var accentTheme = AccentTheme.systemDefault.rawValue
    @AppStorage("app.appearanceTheme") private var appearanceTheme = AppearanceTheme.graphite.rawValue
    @AppStorage("app.spectrum.mini.enabled") private var miniSpectrumEnabled = false
    @AppStorage("app.spectrum.playlist.enabled") private var playlistSpectrumEnabled = false
    @AppStorage("app.spectrum.full.enabled") private var fullSpectrumEnabled = true
    @AppStorage("app.spectrum.refreshRate") private var spectrumRefreshRate = 120
    @AppStorage("app.listening.recent.enabled") private var showRecentListening = false
    @AppStorage("app.listening.stats.enabled") private var showListeningStats = false
    @State private var isSigningIn = false
    @State private var status: String?
    @State private var userCode: String?
    @State private var verificationURL: URL?
    @State private var login = YandexOAuthLogin()
    @State private var spotifyLogin = SpotifyOAuthLogin()
    @State private var spotifyClientID = SpotifyCredentials.clientID
    @State private var spotifyConnected = SpotifyCredentials.isConnected
    @State private var spotifyStatus: String?
    @State private var isSpotifySigningIn = false
    @State private var showSpotifyClientIDWarning = false
    @State private var isCheckingUpdates = false
    @State private var isDownloadingUpdate = false
    @State private var updateInfo: AppUpdateInfo?
    @State private var downloadedIPA: URL?
    @State private var updateStatus: String?
    @State private var updateSourceError: String?
    @State private var updateSourceErrorInstaller: String?
    @AppStorage("app.update.installer") private var updateInstaller = UpdateInstaller.sideloadly.rawValue

    var body: some View {
        NavigationStack {
            ScrollView {
                LazyVStack(alignment: .leading, spacing: 14) {
                    statsSection
                    yandexLoginSection
                    spotifyLoginSection
                    updateSection
                    playbackSection
                    appearanceThemeSection
                    accentSection
                    appearanceSection
                    spectrumSection
                    resetSection
                    yandexAboutSection
                }
                .padding(.horizontal, 16)
                .padding(.vertical, 14)
            }
            .accessibilityIdentifier("settings.scroll")
            .background { AppBackground(animatesAmbientGlow: false) }
            .tint(Theme.accentA)
            .textFieldStyle(GlassTextFieldStyle())
            .navigationTitle("Настройки")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .topBarTrailing) {
                    Button("Готово") { dismiss() }
                }
            }
        }
        .preferredColorScheme(AppearanceTheme.selected.colorScheme)
    }

    @ViewBuilder
    private var statsSection: some View {
                SettingsGlassCard(title: "Статистика прослушивания") {
                    VStack(alignment: .leading, spacing: 12) {
                    Toggle(isOn: $showRecentListening) {
                        Label("Недавно прослушанное", systemImage: "clock.arrow.circlepath")
                    }
                    Text("Показывать компактную горизонтальную ленту последних треков в библиотеке.")
                        .font(.footnote).foregroundStyle(.secondary)
                    Toggle(isOn: $showListeningStats) {
                        Label("Время и запуски треков", systemImage: "chart.bar.xaxis")
                    }
                    Text("Показывать сводку времени прослушивания и количества запусков за 7 дней.")
                        .font(.footnote).foregroundStyle(.secondary)
                    }
                }
    }

    @ViewBuilder
    private var yandexLoginSection: some View {
                SettingsGlassCard(title: "Вход в Яндекс Музыку") {
                    VStack(alignment: .leading, spacing: 12) {
                    if YandexCredentials.token == nil {
                        Button {
                            isSigningIn = true
                            status = nil
                            userCode = nil
                            verificationURL = nil
                            Task {
                                do {
                                    try await login.signIn { code, url in
                                        userCode = code
                                        verificationURL = url
                                        status = "Открой страницу Яндекса и подтверди вход кодом ниже."
                                    }
                                    status = "Вход выполнен. Авторизация сохранена в Keychain этого устройства."
                                } catch is CancellationError {
                                    status = "Вход отменён."
                                } catch {
                                    status = error.localizedDescription
                                }
                                isSigningIn = false
                            }
                        } label: {
                            HStack {
                                if isSigningIn { ProgressView() }
                                Label(isSigningIn ? "Ожидаем подтверждение…" : "Войти через Яндекс",
                                      systemImage: "person.crop.circle.badge.checkmark")
                            }
                        }
                        .disabled(isSigningIn)
                    }

                    if let userCode {
                        VStack(alignment: .leading, spacing: 8) {
                            Text("Код подтверждения").font(.caption).foregroundStyle(.secondary)
                            Text(userCode)
                                .font(.system(size: 28, weight: .bold, design: .rounded).monospaced())
                                .textSelection(.enabled)
                            if let verificationURL {
                                Link(destination: verificationURL) {
                                    Label("Открыть страницу Яндекса", systemImage: "safari")
                                }
                            }
                            Text("Введи этот код на странице Яндекса. Приложение автоматически завершит вход после подтверждения.")
                                .font(.footnote).foregroundStyle(.secondary)
                        }
                        .padding(.vertical, 6)
                    }

                    if YandexCredentials.token != nil {
                        Label("Яндекс подключён", systemImage: "checkmark.circle.fill")
                            .foregroundStyle(.green)
                        Button("Выйти из Яндекса", role: .destructive) {
                            YandexCredentials.clear()
                            status = "Выход выполнен. Для повторного входа нажми кнопку выше."
                            userCode = nil
                            verificationURL = nil
                        }
                    }
                    if let status {
                        Text(status).font(.footnote).foregroundStyle(.secondary)
                    }
                    }
                }
    }

    @ViewBuilder
    private var spotifyLoginSection: some View {
                SettingsGlassCard(title: "Вход в Spotify") {
                    VStack(alignment: .leading, spacing: 12) {
                    TextField("Spotify Client ID", text: $spotifyClientID)
                        .textInputAutocapitalization(.never)
                        .autocorrectionDisabled()
                    Text("Client ID создаётся в Spotify Developer Dashboard. Redirect URI: \(SpotifyOAuthLogin.redirectURI)")
                        .font(.footnote).foregroundStyle(.secondary)
                        .textSelection(.enabled)
                    Button {
                        let clientID = spotifyClientID.trimmingCharacters(in: .whitespacesAndNewlines)
                        guard !clientID.isEmpty else {
                            showSpotifyClientIDWarning = true
                            return
                        }
                        SpotifyCredentials.clientID = clientID
                        isSpotifySigningIn = true
                        spotifyStatus = nil
                        Task {
                            do {
                                try await spotifyLogin.signIn()
                                spotifyConnected = true
                                spotifyStatus = "Spotify подключён. Токены сохранены в Keychain."
                            } catch { spotifyStatus = error.localizedDescription }
                            isSpotifySigningIn = false
                        }
                    } label: {
                        HStack {
                            if isSpotifySigningIn { ProgressView() }
                            Label(isSpotifySigningIn ? "Выполняется вход…" : (spotifyConnected ? "Переподключить Spotify" : "Войти через Spotify"),
                                  systemImage: "music.note")
                        }
                    }
                    .disabled(isSpotifySigningIn)
                    .alert("Нужен Spotify Client ID", isPresented: $showSpotifyClientIDWarning) {
                        Button("Понятно", role: .cancel) { }
                    } message: {
                        Text("Сначала добавь Spotify Client ID в поле выше, затем повтори вход.")
                    }
                    if spotifyConnected {
                        Label("Spotify подключён", systemImage: "checkmark.circle.fill").foregroundStyle(.green)
                        Button("Отключить Spotify", role: .destructive) {
                            SpotifyCredentials.clear()
                            spotifyConnected = false
                            spotifyStatus = "Аккаунт Spotify отключён."
                        }
                    }
                    spotifyStatusMessage
                    }
                }
    }

    @ViewBuilder
    private var updateInstallerPicker: some View {
                    Picker("Способ установки", selection: $updateInstaller) {
                        ForEach(UpdateInstaller.allCases) { installer in
                            Text(installer.title).tag(installer.rawValue)
                        }
                    }
                    .onChange(of: updateInstaller) { _, _ in
                        updateSourceError = nil
                        updateSourceErrorInstaller = nil
                    }
    }

    @ViewBuilder
    private var updateInstallerInstructions: some View {
                    switch UpdateInstaller(rawValue: updateInstaller) ?? .sideloadly {
                    case .altStore:
                        Button {
                            openUpdateSource(.altStore)
                        } label: {
                            Label("Добавить источник в AltStore", systemImage: "plus.app")
                        }
                        Text("После добавления Playlist Player появится в источнике. Новые сборки будут доступны в AltStore → My Apps.")
                            .font(.footnote).foregroundStyle(.secondary)
                    case .sideStore:
                        Button {
                            openUpdateSource(.sideStore)
                        } label: {
                            Label("Добавить источник в SideStore", systemImage: "plus.app")
                        }
                        Text("SideStore совместим с AltStore Sources. После добавления источника обновляй приложение через My Apps.")
                            .font(.footnote).foregroundStyle(.secondary)
                    case .sideloadly:
                        Text("Скачай IPA, передай его на ПК и установи через Sideloadly с тем же Apple ID и Bundle ID.")
                            .font(.footnote).foregroundStyle(.secondary)
                    case .trollStore:
                        Text("TrollStore работает только на ограниченном наборе старых версий iOS. На актуальных версиях iOS он не поддерживается. Если он уже установлен на совместимом устройстве, сохрани IPA в «Файлы» и открой через TrollStore.")
                            .font(.footnote).foregroundStyle(.secondary)
                    case .scarlet:
                        Text("Сохрани IPA в «Файлы», затем открой его через меню «Поделиться» или импортируй из приложения Scarlet. Установка зависит от доступности действующего сертификата.")
                            .font(.footnote).foregroundStyle(.secondary)
                    case .feather:
                        Text("Сохрани IPA в «Файлы» и импортируй его в Feather. Для установки Feather использует собственный механизм подписи и сертификат.")
                            .font(.footnote).foregroundStyle(.secondary)
                    case .esign:
                        Text("Сохрани IPA в «Файлы» и импортируй его в ESign. Для установки потребуется настроенная подпись и действующий сертификат.")
                            .font(.footnote).foregroundStyle(.secondary)
                    case .gBox:
                        Text("Сохрани IPA в «Файлы» и импортируй его в GBox, если используемая версия поддерживает установку IPA.")
                            .font(.footnote).foregroundStyle(.secondary)
                    }
    }

    @ViewBuilder
    private var updateSection: some View {
                SettingsGlassCard(title: "Обновление приложения") {
                    VStack(alignment: .leading, spacing: 12) {
                    Button {
                        checkForAppUpdates()
                    } label: {
                        HStack {
                            if isCheckingUpdates {
                                ProgressView()
                            } else {
                                Label("Проверить обновления", systemImage: "arrow.clockwise")
                            }
                        }
                    }
                    .disabled(isCheckingUpdates || isDownloadingUpdate)

                    updateInfoDetails

                    updateInstallerPicker

                    updateInstallerInstructions

                    if let downloadedIPA {
                        ShareLink(item: downloadedIPA) {
                            Label("Передать IPA / открыть в установщике", systemImage: "square.and.arrow.up")
                        }
                    }
                    if let updateSourceError, updateSourceErrorInstaller == updateInstaller {
                        Label(updateSourceError, systemImage: "exclamationmark.triangle.fill")
                            .font(.footnote)
                            .foregroundStyle(.red)
                            .fixedSize(horizontal: false, vertical: true)
                            .textSelection(.enabled)
                    }
                    if let updateStatus {
                        Text(updateStatus)
                            .font(.footnote)
                            .foregroundStyle(.secondary)
                            .textSelection(.enabled)
                    }
                    Text("iOS не устанавливает IPA самостоятельно. После скачивания открой файл через выбранный выше способ установки и следуй инструкции для него. Требования и порядок действий зависят от выбранного установщика.")
                        .font(.footnote)
                        .foregroundStyle(.secondary)
                    }
                }
    }

    private var playbackSection: some View { PlaybackSettingsCard() }

    @ViewBuilder
    private var appearanceThemeSection: some View {
        SettingsGlassCard(title: "Стиль интерфейса") {
            VStack(alignment: .leading, spacing: 10) {
                ForEach(AppearanceTheme.allCases) { option in
                    Button {
                        withAnimation(.easeInOut(duration: 0.32)) { appearanceTheme = option.rawValue }
                    } label: {
                        HStack(spacing: 12) {
                            RoundedRectangle(cornerRadius: 9, style: .continuous)
                                .fill(LinearGradient(
                                    colors: option == .graphite
                                        ? [Color(red: 0.09, green: 0.10, blue: 0.11), Color(red: 0.34, green: 0.29, blue: 0.34)]
                                        : option == .softLight
                                            ? [Color(red: 0.99, green: 0.96, blue: 0.91), Color(red: 0.78, green: 0.74, blue: 0.84)]
                                            : [AccentTheme.selected.backgroundColors.0, AccentTheme.selected.backgroundColors.1],
                                    startPoint: .topLeading, endPoint: .bottomTrailing
                                ))
                                .frame(width: 48, height: 34)
                                .overlay(RoundedRectangle(cornerRadius: 9).stroke(Theme.accentA.opacity(0.25), lineWidth: 0.8))
                            VStack(alignment: .leading, spacing: 2) {
                                Text(option.title).font(.subheadline.weight(.semibold)).foregroundStyle(Theme.primaryText)
                                Text(option == .graphite ? "Графитовые поверхности и мягкие цветовые свечения" : option == .softLight ? "Молочные поверхности и пастельные градиенты" : "Исходная палитра выбранного цвета акцента")
                                    .font(.caption).foregroundStyle(Theme.secondaryText)
                            }
                            Spacer()
                            if appearanceTheme == option.rawValue {
                                Image(systemName: "checkmark.circle.fill").foregroundStyle(Theme.accentA)
                            }
                        }
                        .contentShape(Rectangle())
                    }
                    .buttonStyle(.plain)
                }
            }
        }
    }

    @ViewBuilder
    private var accentSection: some View {
                SettingsGlassCard(title: "Цвет акцента") {
                    VStack(alignment: .leading, spacing: 12) {
                    ForEach(AccentTheme.allCases) { option in
                        accentThemeButton(for: option)
                    }
                    Text("«По умолчанию» возвращает исходную розово-фиолетовую палитру приложения. Остальные темы меняют цвета фона, поверхностей, градиентов и элементов управления.")
                        .font(.footnote).foregroundStyle(.secondary)
                    }
                }
    }

    @ViewBuilder
    private var appearanceSection: some View {
                SettingsGlassCard(title: "Внешний вид и управление") {
                    VStack(alignment: .leading, spacing: 12) {
                    Toggle(isOn: $hapticsEnabled) {
                        Label("Тактильный отклик", systemImage: "hand.tap")
                    }
                    .onChange(of: hapticsEnabled) { _, enabled in
                        if enabled { Theme.haptic(.medium) }
                    }
                    Button {
                        Theme.haptic(.heavy)
                    } label: {
                        Label("Проверить тактильный отклик", systemImage: "waveform.path")
                    }
                    .disabled(!hapticsEnabled)
                    Text("Проверка должна дать короткую вибрацию. Если её нет, проверь Настройки iOS → Звуки, тактильные сигналы → Системные тактильные сигналы.")
                        .font(.footnote).foregroundStyle(.secondary)
                    Toggle(isOn: $coverAnimationEnabled) {
                        Label("Анимация обложки", systemImage: "waveform")
                    }
                    
                    Toggle(isOn: $keepScreenAwake) {
                        Label("Не выключать экран при воспроизведении", systemImage: "sun.max")
                    }
                    Text("Экран останется включённым, пока играет музыка. Настройка не влияет на блокировку вручную.")
                        .font(.footnote).foregroundStyle(.secondary)
                    }
                }
    }

    @ViewBuilder
    private var spectrumSection: some View {
                SettingsGlassCard(title: "Спектр-анализатор") {
                    VStack(alignment: .leading, spacing: 12) {
                        Toggle(isOn: $miniSpectrumEnabled) {
                            Label("Спектр в мини-плеере", systemImage: "waveform")
                        }
                        Toggle(isOn: $playlistSpectrumEnabled) {
                            Label("Спектр в списке треков", systemImage: "music.note.list")
                        }
                        Toggle(isOn: $fullSpectrumEnabled) {
                            Label("Спектр в полном плеере", systemImage: "slider.horizontal.3")
                        }
                        Picker("Плавность спектра", selection: $spectrumRefreshRate) {
                            ForEach([30, 60, 90, 120], id: \.self) { fps in
                                Text("\(fps) FPS").tag(fps)
                            }
                        }
                        .pickerStyle(.segmented)
                        Text("На ProMotion-дисплеях доступно до 120 FPS. Частота автоматически ограничивается возможностями экрана и тепловым состоянием устройства. FFT-анализ работает отдельно от частоты отрисовки.")
                            .font(.footnote).foregroundStyle(.secondary)
                    }
                }
    }

    private var resetSection: some View { ResetSettingsCard() }

    @ViewBuilder
    private var yandexAboutSection: some View {
                SettingsGlassCard(title: "О Яндекс Музыке") {
                    VStack(alignment: .leading, spacing: 12) {
                    Text("Полное воспроизведение и офлайн-загрузка зависят от возможностей аккаунта и доступности треков в Яндекс Музыке.")
                        .font(.footnote).foregroundStyle(.secondary)
                    }
                }
    }

    private func openUpdateSource(_ installer: UpdateInstaller) {
        updateSourceError = nil
        updateSourceErrorInstaller = nil
        let selectedInstaller = installer.rawValue

        let appName: String
        let url: URL
        switch installer {
        case .altStore:
            appName = "AltStore"
            url = UpdateInstaller.altStoreSourceURL
        case .sideStore:
            appName = "SideStore"
            url = UpdateInstaller.sideStoreSourceURL
        default:
            return
        }

        guard UIApplication.shared.canOpenURL(url) else {
            guard updateInstaller == selectedInstaller else { return }
            updateSourceError = "\(appName) не найдено на устройстве. Установи \(appName), затем повтори попытку."
            updateSourceErrorInstaller = selectedInstaller
            return
        }

        UIApplication.shared.open(url, options: [:]) { success in
            DispatchQueue.main.async {
                // A delayed callback from the previous installer must not restore its error.
                guard updateInstaller == selectedInstaller else { return }
                if !success {
                    updateSourceError = "Не удалось открыть \(appName) или добавить источник. Проверь, что приложение установлено и обновлено, затем попробуй ещё раз."
                    updateSourceErrorInstaller = selectedInstaller
                }
            }
        }
    }

    private func checkForAppUpdates() {
        isCheckingUpdates = true
        updateStatus = nil
        downloadedIPA = nil
        Task {
            do {
                let info = try await AppUpdateService.checkForUpdates()
                updateInfo = info
                if info.latestBuild == nil {
                    updateStatus = "Релиз найден, но его номер сборки не удалось определить. Можно скачать IPA и установить вручную."
                } else if info.isUpdateAvailable {
                    updateStatus = "Доступно обновление."
                } else {
                    updateStatus = "Новых сборок нет."
                }
            } catch {
                updateStatus = error.localizedDescription
            }
            isCheckingUpdates = false
        }
    }


    @ViewBuilder
    private var updateInfoDetails: some View {
                        if let updateInfo {
                            VStack(alignment: .leading, spacing: 6) {
                                Text(updateInfo.releaseName)
                                    .font(.subheadline.weight(.semibold))
                                let installedBuildLabel = updateInfo.installedBuild.map { String($0) } ?? "—"
                                let installedVersionLabel = "Установлена версия \(updateInfo.installedVersion) (сборка \(installedBuildLabel))"
                                let latestVersionLabel = updateInfo.latestVersion ?? "не указана"
                                let latestBuildLabel = updateInfo.latestBuild.map { String($0) } ?? "—"
                                let latestVersionDescription = "Последняя версия: \(latestVersionLabel) (сборка \(latestBuildLabel))"
                                Text(installedVersionLabel)
                                    .font(.caption)
                                    .foregroundStyle(.secondary)
                                Text(latestVersionDescription)
                                    .font(.caption)
                                    .foregroundStyle(.secondary)
                                if !updateInfo.releaseNotes.isEmpty {
                                    Text("Что изменено")
                                        .font(.footnote.weight(.semibold))
                                        .padding(.top, 5)
                                    Text(updateInfo.releaseNotes)
                                        .font(.footnote)
                                        .foregroundStyle(.secondary)
                                        .textSelection(.enabled)
                                        .fixedSize(horizontal: false, vertical: true)
                                }
        
                                VStack(alignment: .leading, spacing: 9) {
                                    Divider()
                                    Text("Установка обновления")
                                        .font(.footnote.weight(.semibold))
                                    Text("Размер IPA: \(ByteCountFormatter.string(fromByteCount: Int64(updateInfo.fileSize), countStyle: .file))")
                                        .font(.caption)
                                        .foregroundStyle(.secondary)
                                    if updateInfo.isUpdateAvailable {
                                        Button {
                                            downloadAppUpdate()
                                        } label: {
                                            HStack {
                                                if isDownloadingUpdate {
                                                    ProgressView()
                                                } else {
                                                    Label("Скачать IPA", systemImage: "arrow.down.circle")
                                                }
                                            }
                                        }
                                        .disabled(isDownloadingUpdate)
                                    } else {
                                        Label("Установлена последняя версия", systemImage: "checkmark.circle.fill")
                                            .font(.footnote)
                                            .foregroundStyle(.green)
                                    }
                                }
                                .padding(.top, 4)
                            }
                            .padding(.vertical, 4)
                        }
    }

    @ViewBuilder
    private var spotifyStatusMessage: some View {
        if let message = spotifyStatus {
            Text(message)
                .font(.footnote)
                .foregroundStyle(Color.secondary)
        }
    }

    private func accentThemeButton(for option: AccentTheme) -> some View {
        let colors = option.colors(for: AppearanceTheme.selected)
        let isSelected = accentTheme == option.rawValue
        let swatch = LinearGradient(
            colors: [colors.0, colors.1],
            startPoint: .topLeading,
            endPoint: .bottomTrailing
        )

        return Button {
            withAnimation(.easeInOut(duration: 0.22)) {
                accentTheme = option.rawValue
            }
        } label: {
            HStack(spacing: 12) {
                Circle()
                    .fill(swatch)
                    .frame(width: 26, height: 26)
                Text(option.title(for: AppearanceTheme.selected))
                    .foregroundStyle(Theme.primaryText)
                Spacer()
                if isSelected {
                    Image(systemName: "checkmark.circle.fill")
                        .foregroundStyle(Theme.accentA)
                }
            }
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
    }

    private func downloadAppUpdate() {
        guard let updateInfo else { return }
        isDownloadingUpdate = true
        updateStatus = nil
        Task {
            do {
                downloadedIPA = try await AppUpdateService.downloadIPA(from: updateInfo.downloadURL)
                updateStatus = "IPA скачан и сохранён в приложении."
            } catch {
                updateStatus = error.localizedDescription
            }
            isDownloadingUpdate = false
        }
    }
}
