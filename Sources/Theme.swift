import SwiftUI
import UIKit
import ImageIO
import Foundation

enum AccentTheme: String, CaseIterable, Identifiable {
    case systemDefault = "default"
    case pink
    case violet
    case blue
    case mint

    var id: String { rawValue }

    var title: String {
        switch self {
        case .systemDefault: "По умолчанию"
        case .pink: "Розовый"
        case .violet: "Фиолетовый"
        case .blue: "Синий"
        case .mint: "Мятный"
        }
    }

    func title(for appearance: AppearanceTheme) -> String {
        guard appearance != .classic else { return title }
        return switch (appearance, self) {
        case (.graphite, .systemDefault): "Медь"
        case (.graphite, .pink): "Полярный"
        case (.graphite, .violet): "Электрум"
        case (.graphite, .blue): "Лайм"
        case (.graphite, .mint): "Рубин"
        case (.softLight, .systemDefault): "Коралл"
        case (.softLight, .pink): "Морской"
        case (.softLight, .violet): "Ирис"
        case (.softLight, .blue): "Ягода"
        case (.softLight, .mint): "Шафран"
        case (.classic, _): title
        }
    }

    var colors: (Color, Color) {
        switch self {
        case .systemDefault:
            (Color(red: 1.00, green: 0.30, blue: 0.56), Color(red: 0.47, green: 0.38, blue: 1.00))
        case .pink:
            (Color(red: 1.00, green: 0.24, blue: 0.55), Color(red: 0.76, green: 0.25, blue: 0.86))
        case .violet:
            (Color(red: 0.62, green: 0.36, blue: 1.00), Color(red: 0.35, green: 0.31, blue: 0.92))
        case .blue:
            (Color(red: 0.22, green: 0.58, blue: 1.00), Color(red: 0.22, green: 0.82, blue: 0.92))
        case .mint:
            (Color(red: 0.20, green: 0.82, blue: 0.66), Color(red: 0.24, green: 0.66, blue: 0.94))
        }
    }

    func colors(for appearance: AppearanceTheme) -> (Color, Color) {
        guard appearance != .classic else { return colors }
        return switch (appearance, self) {
        case (.graphite, .systemDefault): (Color(red: 0.914, green: 0.631, blue: 0.353), Color(red: 0.776, green: 0.365, blue: 0.231))
        case (.graphite, .pink): (Color(red: 0.400, green: 0.851, blue: 0.910), Color(red: 0.239, green: 0.471, blue: 0.773))
        case (.graphite, .violet): (Color(red: 0.776, green: 0.608, blue: 1.000), Color(red: 0.459, green: 0.282, blue: 0.784))
        case (.graphite, .blue): (Color(red: 0.820, green: 0.902, blue: 0.420), Color(red: 0.498, green: 0.643, blue: 0.235))
        case (.graphite, .mint): (Color(red: 0.941, green: 0.471, blue: 0.471), Color(red: 0.710, green: 0.184, blue: 0.333))
        case (.softLight, .systemDefault): (Color(red: 0.776, green: 0.357, blue: 0.290), Color(red: 0.910, green: 0.608, blue: 0.459))
        case (.softLight, .pink): (Color(red: 0.224, green: 0.498, blue: 0.471), Color(red: 0.510, green: 0.722, blue: 0.655))
        case (.softLight, .violet): (Color(red: 0.463, green: 0.380, blue: 0.710), Color(red: 0.710, green: 0.651, blue: 0.847))
        case (.softLight, .blue): (Color(red: 0.659, green: 0.278, blue: 0.439), Color(red: 0.847, green: 0.549, blue: 0.659))
        case (.softLight, .mint): (Color(red: 0.643, green: 0.478, blue: 0.165), Color(red: 0.843, green: 0.722, blue: 0.365))
        case (.classic, _): colors
        }
    }
    var backgroundColors: (Color, Color) {
        switch self {
        case .systemDefault, .pink:
            (Color(red: 0.045, green: 0.030, blue: 0.070), Color(red: 0.105, green: 0.055, blue: 0.145))
        case .violet:
            (Color(red: 0.035, green: 0.025, blue: 0.075), Color(red: 0.085, green: 0.050, blue: 0.155))
        case .blue:
            (Color(red: 0.020, green: 0.045, blue: 0.075), Color(red: 0.035, green: 0.085, blue: 0.135))
        case .mint:
            (Color(red: 0.020, green: 0.050, blue: 0.045), Color(red: 0.035, green: 0.095, blue: 0.075))
        }
    }

    var surfaceColor: Color {
        switch self {
        case .systemDefault, .pink: Color(red: 0.075, green: 0.050, blue: 0.105)
        case .violet: Color(red: 0.060, green: 0.045, blue: 0.115)
        case .blue: Color(red: 0.035, green: 0.070, blue: 0.105)
        case .mint: Color(red: 0.035, green: 0.075, blue: 0.065)
        }
    }

    static var selected: AccentTheme {
        AccentTheme(rawValue: UserDefaults.standard.string(forKey: "app.accentTheme") ?? "") ?? .systemDefault
    }
}

enum AppearanceTheme: String, CaseIterable, Identifiable {
    case classic = "classic"
    case graphite = "graphite"
    case softLight = "light"

    var id: String { rawValue }
    var title: String {
        switch self {
        case .classic: "Исходная"
        case .graphite: "Graphite Dark"
        case .softLight: "Soft Light"
        }
    }
    var colorScheme: ColorScheme { self == .softLight ? .light : .dark }
    static var selected: AppearanceTheme {
        AppearanceTheme(rawValue: UserDefaults.standard.string(forKey: "app.appearanceTheme") ?? "") ?? .classic
    }
}

enum Theme {
    static var isLight: Bool { AppearanceTheme.selected == .softLight }

    private static func blended(_ base: Color, with tint: Color, amount: CGFloat) -> Color {
        let baseColor = UIColor(base)
        let tintColor = UIColor(tint)
        var br: CGFloat = 0, bg: CGFloat = 0, bb: CGFloat = 0, ba: CGFloat = 0
        var tr: CGFloat = 0, tg: CGFloat = 0, tb: CGFloat = 0, ta: CGFloat = 0
        baseColor.getRed(&br, green: &bg, blue: &bb, alpha: &ba)
        tintColor.getRed(&tr, green: &tg, blue: &tb, alpha: &ta)
        return Color(red: Double(br + (tr - br) * amount), green: Double(bg + (tg - bg) * amount), blue: Double(bb + (tb - bb) * amount), opacity: Double(ba))
    }
    static var bgTop: Color {
        switch AppearanceTheme.selected {
        case .classic: AccentTheme.selected.backgroundColors.0
        case .graphite: blended(Color(red: 0.090, green: 0.098, blue: 0.110), with: accentA, amount: 0.055)
        case .softLight: blended(Color(red: 0.975, green: 0.953, blue: 0.929), with: accentA, amount: 0.045)
        }
    }
    static var bgBottom: Color {
        switch AppearanceTheme.selected {
        case .classic: AccentTheme.selected.backgroundColors.1
        case .graphite: blended(Color(red: 0.155, green: 0.145, blue: 0.165), with: accentB, amount: 0.075)
        case .softLight: blended(Color(red: 0.902, green: 0.886, blue: 0.929), with: accentB, amount: 0.065)
        }
    }
    static var surface: Color {
        switch AppearanceTheme.selected {
        case .classic: AccentTheme.selected.surfaceColor
        case .graphite: blended(Color(red: 0.145, green: 0.145, blue: 0.160), with: accentA, amount: 0.075)
        case .softLight: blended(Color(red: 0.985, green: 0.968, blue: 0.949), with: accentA, amount: 0.055)
        }
    }
    static var primaryText: Color { isLight ? Color(red: 0.17, green: 0.15, blue: 0.18) : Color(red: 0.96, green: 0.94, blue: 0.96) }
    static var secondaryText: Color { isLight ? Color(red: 0.39, green: 0.36, blue: 0.41) : Color(red: 0.72, green: 0.69, blue: 0.73) }
    static var ambientGlowA: Color {
        switch AppearanceTheme.selected {
        case .classic: AccentTheme.selected.colors.1
        case .graphite, .softLight: accentB
        }
    }
    static var ambientGlowB: Color {
        switch AppearanceTheme.selected {
        case .classic: AccentTheme.selected.colors.0
        case .graphite, .softLight: accentA
        }
    }
    static var accentA: Color { AccentTheme.selected.colors(for: AppearanceTheme.selected).0 }
    static var accentB: Color { AccentTheme.selected.colors(for: AppearanceTheme.selected).1 }
    static var spectrumColors: [Color] {
        [accentA.opacity(0.42), accentB.opacity(0.88), accentA]
    }

    static var accentGradient: LinearGradient {
        LinearGradient(colors: [accentA, accentB], startPoint: .topLeading, endPoint: .bottomTrailing)
    }

    static var spectrumGradient: LinearGradient {
        LinearGradient(colors: spectrumColors, startPoint: .bottom, endPoint: .top)
    }

    static func gradient(for seed: String) -> LinearGradient {
        let isReversed = seed.utf8.reduce(0) { ($0 &+ Int($1)) % 2 } == 1
        let colors = isReversed ? [accentB.opacity(0.78), accentA.opacity(0.58)] : [accentA.opacity(0.78), accentB.opacity(0.58)]
        return LinearGradient(colors: colors, startPoint: .topLeading, endPoint: .bottomTrailing)
    }

    static func haptic(_ style: UIImpactFeedbackGenerator.FeedbackStyle = .light) {
        guard AppPreferences.hapticsEnabled else { return }
        let playFeedback = {
            let generator = UIImpactFeedbackGenerator(style: style)
            generator.prepare()
            generator.impactOccurred(intensity: 0.9)
        }
        if Thread.isMainThread {
            playFeedback()
        } else {
            DispatchQueue.main.async(execute: playFeedback)
        }
    }
}

enum AppPreferences {
    static var hapticsEnabled: Bool {
        UserDefaults.standard.object(forKey: "app.haptics.enabled") as? Bool ?? true
    }

    static var coverAnimationEnabled: Bool {
        UserDefaults.standard.object(forKey: "app.coverAnimation.enabled") as? Bool ?? true
    }

}

struct AppBackground: View {
    @EnvironmentObject private var thermalPolicy: ThermalPerformancePolicy
    /// Retains the same ambient lighting while disabling continuous backdrop animation on scroll-heavy screens.
    var animatesAmbientGlow: Bool = true
    // Observe the persisted theme directly so the background redraws when
    // the palette changes, including when this view is used as a background.
    @AppStorage("app.accentTheme") private var accentTheme = AccentTheme.systemDefault.rawValue
    @AppStorage("app.appearanceTheme") private var appearanceTheme = AppearanceTheme.classic.rawValue
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @State private var glowPhase = false

    var body: some View {
        ZStack {
            LinearGradient(colors: [Theme.bgTop, Theme.bgBottom], startPoint: .topLeading, endPoint: .bottomTrailing)
            Circle().fill(
                RadialGradient(
                    colors: [
                        Theme.ambientGlowA.opacity(Theme.isLight ? 0.18 : 0.22),
                        Theme.ambientGlowA.opacity(Theme.isLight ? 0.11 : 0.14),
                        .clear
                    ],
                    center: .center, startRadius: 0, endRadius: 290
                )
            )
            .frame(width: 580, height: 580)
            .offset(x: glowPhase ? -85 : -145, y: glowPhase ? -235 : -285)
            Circle().fill(
                RadialGradient(
                    colors: [
                        Theme.ambientGlowB.opacity(Theme.isLight ? 0.13 : 0.16),
                        Theme.ambientGlowB.opacity(Theme.isLight ? 0.08 : 0.10),
                        .clear
                    ],
                    center: .center, startRadius: 0, endRadius: 285
                )
            )
            .frame(width: 570, height: 570)
            .offset(x: glowPhase ? 170 : 115, y: glowPhase ? 270 : 330)
            Circle().fill(
                RadialGradient(
                    colors: [
                        Color(red: 0.72, green: 0.59, blue: 0.67).opacity(Theme.isLight ? 0.10 : 0.055),
                        Color(red: 0.72, green: 0.59, blue: 0.67).opacity(Theme.isLight ? 0.055 : 0.03),
                        .clear
                    ],
                    center: .center, startRadius: 0, endRadius: 220
                )
            )
            .frame(width: 440, height: 440)
            .offset(x: glowPhase ? 20 : -30, y: glowPhase ? 20 : -20)
        }
        .ignoresSafeArea()
        .onAppear {
            guard animatesAmbientGlow, !reduceMotion, !thermalPolicy.isConstrained else { return }
            withAnimation(.easeInOut(duration: 19).repeatForever(autoreverses: true)) { glowPhase = true }
        }
        .onChange(of: thermalPolicy.isConstrained) { _, constrained in
            if !animatesAmbientGlow || constrained || reduceMotion {
                glowPhase = false
            } else {
                withAnimation(.easeInOut(duration: 19).repeatForever(autoreverses: true)) { glowPhase = true }
            }
        }
        .animation(.easeInOut(duration: 0.42), value: appearanceTheme)
    }
}

struct GradientButtonStyle: ButtonStyle {
    func makeBody(configuration: Configuration) -> some View {
        configuration.label
            .font(.headline)
            .foregroundStyle(Color.white)
            .padding(.vertical, 13)
            .padding(.horizontal, 20)
            .frame(maxWidth: .infinity)
            .background(Theme.accentGradient, in: Capsule())
            .overlay(Capsule().stroke(Color.white.opacity(0.25), lineWidth: 0.5))
            .shadow(color: Theme.accentA.opacity(configuration.isPressed ? 0.15 : 0.45), radius: 12, y: 6)
            .opacity(configuration.isPressed ? 0.85 : 1)
            .scaleEffect(configuration.isPressed ? 0.97 : 1)
            .animation(.spring(response: 0.3, dampingFraction: 0.7), value: configuration.isPressed)
    }
}

struct SoftButtonStyle: ButtonStyle {
    func makeBody(configuration: Configuration) -> some View {
        configuration.label
            .font(.subheadline.weight(.semibold))
            .foregroundStyle(Color.white)
            .padding(.vertical, 11)
            .padding(.horizontal, 16)
            .background(Color.white.opacity(configuration.isPressed ? 0.2 : 0.12), in: Capsule())
            .overlay(Capsule().stroke(Color.white.opacity(0.10), lineWidth: 0.5))
            .scaleEffect(configuration.isPressed ? 0.97 : 1)
            .animation(.spring(response: 0.3, dampingFraction: 0.7), value: configuration.isPressed)
    }
}


extension View {
    
    func glassCard(corner: CGFloat = 22) -> some View {
        background(.ultraThinMaterial, in: RoundedRectangle(cornerRadius: corner, style: .continuous))
            .overlay(RoundedRectangle(cornerRadius: corner, style: .continuous)
                .stroke(Color.white.opacity(0.10), lineWidth: 0.5))
    }
}



/// Coalesces simultaneous requests for the same remote artwork so playlist rows,
/// mini-player and full-player never download/decode the same image in parallel.
private actor RemoteArtworkRequestPool {
    static let shared = RemoteArtworkRequestPool()
    private var requests: [String: Task<UIImage?, Never>] = [:]

    func image(for url: URL, maxPixelSize: Int) async -> UIImage? {
        let key = "\(url.absoluteString)#\(maxPixelSize)"
        if let existing = requests[key] {
            return await existing.value
        }

        let request = Task.detached(priority: .utility) {
            guard let (data, _) = try? await URLSession.shared.data(from: url),
                  !Task.isCancelled,
                  let source = CGImageSourceCreateWithData(data as CFData, nil) else {
                return nil as UIImage?
            }
            let options: [CFString: Any] = [
                kCGImageSourceCreateThumbnailFromImageAlways: true,
                kCGImageSourceCreateThumbnailWithTransform: true,
                kCGImageSourceShouldCacheImmediately: true,
                kCGImageSourceThumbnailMaxPixelSize: maxPixelSize
            ]
            guard let image = CGImageSourceCreateThumbnailAtIndex(source, 0, options as CFDictionary) else {
                return nil as UIImage?
            }
            return UIImage(cgImage: image)
        }
        requests[key] = request
        let image = await request.value
        requests[key] = nil
        return image
    }
}

enum LocalImageCache {
    private static let cache: NSCache<NSString, UIImage> = {
        let cache = NSCache<NSString, UIImage>()
        cache.totalCostLimit = 64 * 1024 * 1024
        cache.countLimit = 180
        return cache
    }()

    /// Release decoded artwork promptly when iOS sends a memory-pressure warning.
    /// Disk-backed originals remain untouched and can be downsampled again on demand.
    private static let memoryWarningObserver: NSObjectProtocol = NotificationCenter.default.addObserver(
        forName: UIApplication.didReceiveMemoryWarningNotification,
        object: nil,
        queue: .main
    ) { _ in
        cache.removeAllObjects()
    }

    private static func prepareCache() {
        _ = memoryWarningObserver
    }

    private static func cacheKey(for url: URL, maxPixelSize: Int) -> NSString {
        "\(url.absoluteString)#\(maxPixelSize)" as NSString
    }

    static func cachedImage(at url: URL, targetSize: CGFloat) -> UIImage? {
        prepareCache()
        let maxPixelSize = max(1, Int((targetSize * 3).rounded(.up)))
        return cache.object(forKey: cacheKey(for: url, maxPixelSize: maxPixelSize))
    }

    static func loadImage(at url: URL, targetSize: CGFloat) async -> UIImage? {
        prepareCache()
        let maxPixelSize = max(1, Int((targetSize * 3).rounded(.up)))
        let key = cacheKey(for: url, maxPixelSize: maxPixelSize)
        if let cached = cache.object(forKey: key) { return cached }

        let loaded = await Task.detached(priority: .utility) {
            guard let source = CGImageSourceCreateWithURL(url as CFURL, nil) else { return nil as UIImage? }
            let options: [CFString: Any] = [
                kCGImageSourceCreateThumbnailFromImageAlways: true,
                kCGImageSourceCreateThumbnailWithTransform: true,
                kCGImageSourceShouldCacheImmediately: true,
                kCGImageSourceThumbnailMaxPixelSize: maxPixelSize
            ]
            guard let image = CGImageSourceCreateThumbnailAtIndex(source, 0, options as CFDictionary) else {
                return nil as UIImage?
            }
            return UIImage(cgImage: image)
        }.value

        if let loaded {
            let cost = loaded.cgImage.map { $0.bytesPerRow * $0.height } ?? 0
            cache.setObject(loaded, forKey: key, cost: cost)
        }
        return loaded
    }

    static func loadRemoteImage(at url: URL, targetSize: CGFloat) async -> UIImage? {
        prepareCache()
        let maxPixelSize = max(1, Int((targetSize * 3).rounded(.up)))
        let key = cacheKey(for: url, maxPixelSize: maxPixelSize)
        if let cached = cache.object(forKey: key) { return cached }

        let loaded = await RemoteArtworkRequestPool.shared.image(for: url, maxPixelSize: maxPixelSize)
        guard !Task.isCancelled else { return nil }

        if let loaded {
            let cost = loaded.cgImage.map { $0.bytesPerRow * $0.height } ?? 0
            cache.setObject(loaded, forKey: key, cost: cost)
        }
        return loaded
    }

}

private struct CachedLocalImage<Placeholder: View>: View {
    let url: URL
    let targetSize: CGFloat
    @ViewBuilder let placeholder: () -> Placeholder
    @State private var image: UIImage?

    var body: some View {
        Group {
            if let image {
                Image(uiImage: image).resizable().scaledToFill()
            } else {
                placeholder()
            }
        }
        .task(id: url) {
            image = nil
            if let cached = LocalImageCache.cachedImage(at: url, targetSize: targetSize) {
                image = cached
                return
            }
            let loaded = await LocalImageCache.loadImage(at: url, targetSize: targetSize)
            guard !Task.isCancelled else { return }
            image = loaded
        }
    }
}

private struct CachedRemoteImage<Placeholder: View>: View {
    let url: URL
    let targetSize: CGFloat
    @ViewBuilder let placeholder: () -> Placeholder
    @State private var image: UIImage?

    var body: some View {
        Group {
            if let image {
                Image(uiImage: image).resizable().scaledToFill()
            } else {
                placeholder()
            }
        }
        .task(id: url) {
            image = nil
            if let cached = LocalImageCache.cachedImage(at: url, targetSize: targetSize) {
                image = cached
                return
            }
            let loaded = await LocalImageCache.loadRemoteImage(at: url, targetSize: targetSize)
            guard !Task.isCancelled else { return }
            image = loaded
        }
    }
}

struct TrackCover: View {
    let track: Track?
    let size: CGFloat
    var corner: CGFloat? = nil

    var body: some View {
        ZStack { content }
            .frame(width: size, height: size)
            .clipShape(RoundedRectangle(cornerRadius: corner ?? size * 0.14, style: .continuous))
    }

    @ViewBuilder private var content: some View {
        if let t = track {
            if let url = AudioPaths.trackArtworkURL(for: t), FileManager.default.fileExists(atPath: url.path) {
                CachedLocalImage(url: url, targetSize: size) { placeholder(t.artist + t.title) }
            } else if let url = AudioPaths.coverURL(for: t), FileManager.default.fileExists(atPath: url.path) {
                CachedLocalImage(url: url, targetSize: size) { placeholder(t.artist + t.title) }
            } else if let s = t.coverURL, let url = URL(string: s) {
                CachedRemoteImage(url: url, targetSize: size) {
                    placeholder(t.artist + t.title)
                }
            } else {
                placeholder(t.artist + t.title)
            }
        } else {
            placeholder("empty")
        }
    }

    private func placeholder(_ seed: String) -> some View {
        ZStack {
            Theme.gradient(for: seed)
            Image(systemName: "music.note")
                .font(.system(size: size * 0.35, weight: .semibold))
                .foregroundStyle(Color.white.opacity(0.85))
        }
    }
}


struct AnimatedTrackCover: View {
    @EnvironmentObject private var player: PlayerManager
    @EnvironmentObject private var thermalPolicy: ThermalPerformancePolicy
    @AppStorage("app.coverAnimation.enabled") private var animationEnabled = true
    @State private var pulseActive = false
    let track: Track?
    let size: CGFloat

    private var isAnimating: Bool { animationEnabled && player.isPlaying }

    var body: some View {
        TrackCover(track: track, size: size)
            // The moving highlight is the only TimelineView subtree. Album art,
            // clipping, border and shadow remain static between playback changes.
            .overlay {
                TimelineView(.animation(minimumInterval: thermalPolicy.coverInterval, paused: !isAnimating)) { context in
                    GeometryReader { geometry in
                        let elapsed = context.date.timeIntervalSinceReferenceDate
                        let phase = isAnimating ? (elapsed.truncatingRemainder(dividingBy: 3.6) / 3.6) : 0
                        let bandWidth = size * 0.72
                        let travelDistance = geometry.size.width + bandWidth
                        let offsetX = -bandWidth + phase * travelDistance

                        LinearGradient(
                            colors: [
                                .clear,
                                Theme.accentA.opacity(isAnimating ? 0.16 : 0.025),
                                Color.white.opacity(isAnimating ? 0.10 : 0.015),
                                Theme.accentB.opacity(isAnimating ? 0.17 : 0.025),
                                .clear
                            ],
                            startPoint: .leading,
                            endPoint: .trailing
                        )
                        .frame(width: bandWidth, height: geometry.size.height)
                        .blur(radius: max(5, size * 0.025))
                        .offset(x: offsetX)
                    }
                    .clipped()
                }
                .blendMode(.screen)
            }
            .overlay {
                RoundedRectangle(cornerRadius: size * 0.14, style: .continuous)
                    .stroke(Theme.accentGradient.opacity(isAnimating ? 0.58 : 0.10),
                            lineWidth: isAnimating ? 1.8 : 1)
                    .shadow(color: Theme.accentA.opacity(isAnimating ? 0.38 : 0),
                            radius: isAnimating ? max(5, size * 0.075) : 0)
            }
            .clipShape(RoundedRectangle(cornerRadius: size * 0.14, style: .continuous))
            // A compositor-driven pulse replaces per-frame SwiftUI scale updates.
            .scaleEffect(isAnimating ? (pulseActive ? 1.008 : 0.992) : 1)
            .animation(
                isAnimating
                    ? .easeInOut(duration: 2.6).repeatForever(autoreverses: true)
                    : .easeOut(duration: 0.18),
                value: pulseActive
            )
            .shadow(color: Theme.accentA.opacity(isAnimating ? 0.28 : 0.08),
                    radius: isAnimating ? max(9, size * 0.11) : 6, y: isAnimating ? 5 : 2)
            .frame(width: size, height: size)
            .onAppear { pulseActive = isAnimating }
            .onChange(of: isAnimating) { _, active in pulseActive = active }
            .accessibilityLabel("Обложка\(isAnimating ? ", анимация включена" : "")")
    }
}

struct PlaylistCover: View {
    let playlist: Playlist

    var body: some View {
        GeometryReader { geo in
            let side = geo.size.width
            let tracks = Array(playlist.tracks.prefix(4))
            Group {
                if let url = AudioPaths.customCoverURL(for: playlist),
                   FileManager.default.fileExists(atPath: url.path) {
                    CachedLocalImage(url: url, targetSize: side) {
                        ZStack {
                            Theme.gradient(for: playlist.title)
                            Image(systemName: "music.note.list")
                                .font(.system(size: side * 0.3, weight: .semibold))
                                .foregroundStyle(Color.white.opacity(0.85))
                        }
                    }
                } else if let raw = playlist.coverURL, let url = URL(string: raw) {
                    CachedRemoteImage(url: url, targetSize: side) {
                        ZStack {
                            Theme.gradient(for: playlist.title)
                            Image(systemName: "music.note.list")
                                .font(.system(size: side * 0.3, weight: .semibold))
                                .foregroundStyle(Color.white.opacity(0.85))
                        }
                    }
                } else if tracks.count >= 4 {
                    VStack(spacing: 0) {
                        HStack(spacing: 0) {
                            TrackCover(track: tracks[0], size: side / 2, corner: 0)
                            TrackCover(track: tracks[1], size: side / 2, corner: 0)
                        }
                        HStack(spacing: 0) {
                            TrackCover(track: tracks[2], size: side / 2, corner: 0)
                            TrackCover(track: tracks[3], size: side / 2, corner: 0)
                        }
                    }
                } else if let first = tracks.first {
                    TrackCover(track: first, size: side, corner: 0)
                } else {
                    ZStack {
                        Theme.gradient(for: playlist.title)
                        Image(systemName: playlist.id == LibraryStore.favoritesID ? "heart.fill" : "music.note.list")
                            .font(.system(size: side * 0.3, weight: .semibold))
                            .foregroundStyle(Color.white.opacity(0.85))
                    }
                }
            }
            .frame(width: side, height: side)
            .clipShape(RoundedRectangle(cornerRadius: side * 0.09, style: .continuous))
        }
        .aspectRatio(1, contentMode: .fit)
    }
}



struct GlassTextFieldStyle: TextFieldStyle {
    func _body(configuration: TextField<Self._Label>) -> some View {
        configuration
            .font(.system(size: 16, weight: .medium, design: .rounded))
            .foregroundStyle(.white)
            .tint(Theme.accentA)
            .padding(.horizontal, 15)
            .padding(.vertical, 13)
            .background(Color.white.opacity(0.075), in: RoundedRectangle(cornerRadius: 14, style: .continuous))
            .overlay(RoundedRectangle(cornerRadius: 14, style: .continuous)
                .stroke(Theme.accentA.opacity(0.24), lineWidth: 1))
    }
}

