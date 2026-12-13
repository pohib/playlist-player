import SwiftUI
import PhotosUI
import UniformTypeIdentifiers

private struct PlaylistManagementRow: View {
    let playlist: Playlist
    let isSelecting: Bool
    let isSelected: Bool
    let onSelect: () -> Void
    let onTogglePin: () -> Void
    let onDelete: () -> Void

    private var isPinned: Bool { playlist.isPinned == true }

    var body: some View {
        HStack(spacing: 12) {
            if isSelecting {
                Image(systemName: isSelected ? "checkmark.circle.fill" : "circle")
                    .font(.system(size: 22, weight: .semibold))
                    .foregroundStyle(isSelected ? Theme.accentA : Color.secondary)
                    .frame(width: 28, height: 40)
                    .accessibilityHidden(true)
            }
            PlaylistCover(playlist: playlist).frame(width: 48, height: 48)
            VStack(alignment: .leading, spacing: 3) {
                Text(playlist.title)
                    .font(.subheadline.weight(.semibold))
                    .foregroundStyle(.primary)
                    .lineLimit(1)
                Text(playlist.summary)
                    .font(.caption)
                    .foregroundStyle(.secondary)
            }
            Spacer(minLength: 4)
            Button(action: onTogglePin) {
                pinIcon
                    .frame(width: 36, height: 36)
                    .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .accessibilityLabel(isPinned ? "Открепить" : "Закрепить")
        }
        .contentShape(Rectangle())
        .onTapGesture { if isSelecting { onSelect() } }
        .padding(12)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background {
            RoundedRectangle(cornerRadius: 18, style: .continuous)
                .fill(LinearGradient(
                    colors: [
                        Theme.accentA.opacity(isSelected ? 0.38 : (isPinned ? 0.30 : 0.23)),
                        Theme.surface.opacity(0.98),
                        Theme.accentB.opacity(isSelected ? 0.28 : (isPinned ? 0.22 : 0.14))
                    ],
                    startPoint: .topLeading,
                    endPoint: .bottomTrailing
                ))
                .overlay {
                    RoundedRectangle(cornerRadius: 18, style: .continuous)
                        .stroke(
                            LinearGradient(
                                colors: [Theme.accentA.opacity(isSelected ? 0.85 : 0.58), Color.white.opacity(0.12), Theme.accentB.opacity(0.42)],
                                startPoint: .topLeading,
                                endPoint: .bottomTrailing
                            ),
                            lineWidth: 1
                        )
                }
                .shadow(color: Theme.accentA.opacity(0.10), radius: 10, y: 4)
        }
        .listRowInsets(EdgeInsets(top: 5, leading: 14, bottom: 5, trailing: 14))
        .listRowSeparator(.hidden)
        .listRowBackground(Color.clear)
        .swipeActions(edge: .trailing, allowsFullSwipe: false) {
            if !isSelecting {
                Button(role: .destructive, action: onDelete) {
                    Label("Удалить", systemImage: "trash")
                }
            }
        }
    }

    private var pinIcon: some View {
        Group {
            if isPinned {
                Image(systemName: "pin.fill").foregroundStyle(Theme.accentA)
            } else {
                Image(systemName: "pin").foregroundStyle(.secondary)
            }
        }
    }
}

struct PlaylistManagementSheet: View {
    @EnvironmentObject private var library: LibraryStore
    @Environment(\.dismiss) private var dismiss
    @State private var playlistToDelete: UUID?
    @State private var selectedPlaylistIDs: Set<UUID> = []
    @State private var isSelecting = false
    @State private var showBulkDeleteConfirmation = false

    private var playlists: [Playlist] {
        library.orderedPlaylists.filter { $0.id != LibraryStore.favoritesID }
    }

    private var allPlaylistsSelected: Bool {
        !playlists.isEmpty && selectedPlaylistIDs.count == playlists.count
    }

    private func toggleSelection(_ id: UUID) {
        if selectedPlaylistIDs.contains(id) {
            selectedPlaylistIDs.remove(id)
        } else {
            selectedPlaylistIDs.insert(id)
        }
    }

    var body: some View {
        NavigationStack {
            List {
                Section {
                    ForEach(playlists) { playlist in
                        PlaylistManagementRow(
                            playlist: playlist,
                            isSelecting: isSelecting,
                            isSelected: selectedPlaylistIDs.contains(playlist.id),
                            onSelect: { toggleSelection(playlist.id) },
                            onTogglePin: { library.setPlaylistPinned(id: playlist.id, isPinned: playlist.isPinned != true) },
                            onDelete: { playlistToDelete = playlist.id }
                        )
                    }
                    .onMove { source, destination in
                        library.reorderPlaylists(from: source, to: destination)
                    }
                } footer: {
                    Text(isSelecting
                        ? "Выбери один или несколько плейлистов касанием, затем удали их кнопкой вверху."
                        : "Перетаскивай плейлисты за значок справа, закрепляй кнопкой с булавкой. Для удаления можно смахнуть строку или выбрать несколько плейлистов.")
                }
            }
            .scrollContentBackground(.hidden)
            .background(AppBackground())
            .environment(\.editMode, .constant(.active))
            .navigationTitle("Плейлисты")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .topBarLeading) {
                    Button("Готово") {
                        selectedPlaylistIDs.removeAll()
                        dismiss()
                    }
                }
                ToolbarItemGroup(placement: .topBarTrailing) {
                    if isSelecting {
                        Button(allPlaylistsSelected ? "Снять" : "Все") {
                            selectedPlaylistIDs = allPlaylistsSelected ? [] : Set(playlists.map(\.id))
                        }
                        Button {
                            showBulkDeleteConfirmation = true
                        } label: {
                            Image(systemName: "trash")
                        }
                        .disabled(selectedPlaylistIDs.isEmpty)
                        .tint(.red)
                    } else {
                        Button("Выбрать") { isSelecting = true }
                            .disabled(playlists.isEmpty)
                    }
                }
            }
            .confirmationDialog("Удалить плейлист?", isPresented: Binding(
                get: { playlistToDelete != nil },
                set: { if !$0 { playlistToDelete = nil } }
            ), titleVisibility: .visible) {
                Button("Удалить", role: .destructive) {
                    if let id = playlistToDelete { library.deletePlaylist(id: id) }
                    playlistToDelete = nil
                }
                Button("Отмена", role: .cancel) { playlistToDelete = nil }
            } message: {
                Text("Плейлист и его локальные данные будут удалены.")
            }
            .confirmationDialog("Удалить выбранные плейлисты?", isPresented: $showBulkDeleteConfirmation, titleVisibility: .visible) {
                Button("Удалить \(selectedPlaylistIDs.count)", role: .destructive) {
                    let ids = selectedPlaylistIDs
                    for id in ids { library.deletePlaylist(id: id) }
                    selectedPlaylistIDs.removeAll()
                    isSelecting = false
                }
                Button("Отмена", role: .cancel) {}
            } message: {
                Text("Будут удалены выбранные плейлисты и их локальные данные. Избранное не затрагивается.")
            }
            .onChange(of: playlists.map(\.id)) { _, currentIDs in
                selectedPlaylistIDs.formIntersection(Set(currentIDs))
                if currentIDs.isEmpty { isSelecting = false }
            }
        }
        .preferredColorScheme(AppearanceTheme.selected.colorScheme)
    }
}

struct PlaylistCard: View {
    let playlist: Playlist
    @EnvironmentObject var downloads: DownloadManager

    private var sourceLabel: String {
        if playlist.appleMusicID != nil { return " · Apple Music" }
        if playlist.spotifyID != nil || playlist.tracks.contains(where: { $0.source == .spotify }) { return " · Spotify" }
        guard let url = playlist.sourceURL else { return "" }
        if YandexURL.isPlaylist(url) { return " · Яндекс" }
        if AppleMusicURL.isPlaylist(url) { return " · Apple Music" }
        return " · VK"
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            ZStack(alignment: .bottomTrailing) {
                PlaylistCover(playlist: playlist)
                    .overlay(RoundedRectangle(cornerRadius: 16, style: .continuous)
                        .stroke(Color.white.opacity(0.12), lineWidth: 0.5))
                    .shadow(color: .black.opacity(0.4), radius: 12, y: 8)
                badge.padding(8)
                if playlist.isPinned == true {
                    Image(systemName: "pin.fill")
                        .font(.caption.weight(.bold))
                        .foregroundStyle(.white)
                        .padding(7)
                        .background(.ultraThinMaterial, in: Circle())
                        .padding(8)
                        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topTrailing)
                }
            }
            Text(playlist.title).font(.subheadline.weight(.semibold)).lineLimit(2)
                .multilineTextAlignment(.leading)
            Text(playlist.summary + sourceLabel)
                .font(.caption).foregroundStyle(.secondary).lineLimit(1)
        }
    }

    @ViewBuilder private var badge: some View {
        if downloads.isRunning(playlist.id) {
            ProgressView().padding(7).background(.ultraThinMaterial, in: Circle())
        } else if !playlist.vkTracks.isEmpty && playlist.downloadedVKCount == playlist.vkTracks.count {
            Image(systemName: "arrow.down.circle.fill")
                .foregroundStyle(Color.white)
                .padding(5).background(Theme.accentGradient, in: Circle())
        }
    }
}



struct PlaylistEditSheet: View {
    let playlistID: UUID
    @EnvironmentObject var library: LibraryStore
    @Environment(\.dismiss) private var dismiss
    @State private var title = ""
    @State private var pickerItem: PhotosPickerItem?
    @State private var error: String?

    var body: some View {
        NavigationStack {
            ScrollView {
                if let playlist = library.playlist(id: playlistID) {
                    VStack(spacing: 18) {
                        PlaylistCover(playlist: playlist)
                            .frame(width: 220)
                            .shadow(color: .black.opacity(0.4), radius: 16, y: 8)

                        HStack(spacing: 12) {
                            PhotosPicker(selection: $pickerItem, matching: .images) {
                                Label("Выбрать обложку", systemImage: "photo")
                            }
                            .buttonStyle(SoftButtonStyle())
                            if playlist.customCoverFilename != nil {
                                Button { library.removeCover(id: playlistID) } label: {
                                    Label("Сбросить", systemImage: "arrow.uturn.backward")
                                }
                                .buttonStyle(SoftButtonStyle())
                            }
                        }

                        TextField("Название плейлиста", text: $title)
                            .textFieldStyle(GlassTextFieldStyle())

                        Text("Название и обложка хранятся только на этом устройстве. Обновление плейлиста из VK или Яндекс Музыки их не меняет.")
                            .font(.footnote).foregroundStyle(.secondary).multilineTextAlignment(.center)

                        if let error { Text(error).font(.footnote).foregroundStyle(.red) }
                    }
                    .padding(24)
                }
            }
            .background { AppBackground() }
            .navigationTitle("Изменить плейлист")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .topBarTrailing) {
                    Button("Готово") {
                        library.renamePlaylist(id: playlistID, title: title)
                        dismiss()
                    }
                    .fontWeight(.semibold)
                }
            }
            .onAppear { title = library.playlist(id: playlistID)?.title ?? "" }
            .onChange(of: pickerItem) { _, item in
                guard let item else { return }
                Task {
                    if let data = try? await item.loadTransferable(type: Data.self),
                       library.setCover(id: playlistID, data: data) {
                        error = nil
                    } else {
                        error = "Не удалось загрузить изображение."
                    }
                    pickerItem = nil
                }
            }
        }
        .preferredColorScheme(AppearanceTheme.selected.colorScheme)
    }
}



struct PlaylistPickerSheet: View {
    let excluding: UUID
    let title: String
    let onPick: (UUID) -> Void
    @EnvironmentObject var library: LibraryStore
    @Environment(\.dismiss) private var dismiss
    @State private var showNew = false
    @State private var newTitle = ""

    var body: some View {
        NavigationStack {
            List {
                Button {
                    newTitle = ""
                    showNew = true
                } label: {
                    HStack(spacing: 12) {
                        Image(systemName: "plus")
                            .font(.headline.weight(.bold))
                            .foregroundStyle(.white)
                            .frame(width: 46, height: 46)
                            .background(Theme.accentGradient, in: RoundedRectangle(cornerRadius: 14, style: .continuous))
                        VStack(alignment: .leading, spacing: 2) {
                            Text("Новый плейлист").font(.subheadline.weight(.semibold))
                            Text("Создать место для выбранных треков")
                                .font(.caption).foregroundStyle(.secondary)
                        }
                        Spacer()
                        Image(systemName: "chevron.right").font(.caption.weight(.bold)).foregroundStyle(.tertiary)
                    }
                    .padding(10)
                    .glassCard(corner: 18)
                }
                .buttonStyle(.plain)
                .listRowBackground(Color.clear)
                .listRowSeparator(.hidden)

                ForEach(library.orderedPlaylists.filter { $0.id != excluding }) { p in
                    Button {
                        onPick(p.id)
                        dismiss()
                    } label: {
                        HStack(spacing: 12) {
                            PlaylistCover(playlist: p).frame(width: 54)
                                .clipShape(RoundedRectangle(cornerRadius: 13, style: .continuous))
                            VStack(alignment: .leading, spacing: 4) {
                                Text(p.title).font(.subheadline.weight(.semibold))
                                    .foregroundStyle(Color.primary).lineLimit(1)
                                Text(p.summary).font(.caption).foregroundStyle(.secondary)
                            }
                            Spacer(minLength: 4)
                            Image(systemName: "arrow.right.circle.fill")
                                .font(.title3).foregroundStyle(Theme.accentA.opacity(0.9))
                        }
                        .padding(10)
                        .glassCard(corner: 18)
                    }
                    .buttonStyle(.plain)
                    .listRowBackground(Color.clear)
                    .listRowSeparator(.hidden)
                }
            }
            .listStyle(.plain)
            .scrollContentBackground(.hidden)
            .background { AppBackground() }
            .navigationTitle(title)
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .topBarLeading) { Button("Отмена") { dismiss() } }
            }
            .alert("Новый плейлист", isPresented: $showNew) {
                TextField("Название", text: $newTitle)
                Button("Создать") {
                    let name = newTitle.trimmingCharacters(in: .whitespacesAndNewlines)
                    guard !name.isEmpty else { return }
                    let id = library.createLocalPlaylist(title: name)
                    onPick(id)
                    dismiss()
                }
                Button("Отмена", role: .cancel) {}
            }
        }
        .preferredColorScheme(AppearanceTheme.selected.colorScheme)
    }
}


