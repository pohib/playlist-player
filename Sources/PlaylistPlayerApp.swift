import SwiftUI

@main
struct PlaylistPlayerApp: App {
    @StateObject private var library = LibraryStore()
    @StateObject private var player = PlayerManager()
    @StateObject private var downloads = DownloadManager()

    var body: some Scene {
        WindowGroup {
            RootView()
                .environmentObject(library)
                .environmentObject(player)
                .environmentObject(player.clock)
                .environmentObject(downloads)
                .environmentObject(EqualizerModel.shared)
                .environmentObject(SpectrumModel.shared)
        }
    }
}
