import unittest
from pathlib import Path


ROOT = Path(__file__).resolve().parents[1]
SOURCES = ROOT / "Sources"


class IOSPerformanceContractTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.playback = (SOURCES / "Playback.swift").read_text(encoding="utf-8")
        cls.player_manager = (SOURCES / "PlayerManager.swift").read_text(encoding="utf-8")
        cls.components = (SOURCES / "PlayerComponents.swift").read_text(encoding="utf-8")
        cls.full_player = (SOURCES / "FullPlayerViews.swift").read_text(encoding="utf-8")
        cls.equalizer = (SOURCES / "Equalizer.swift").read_text(encoding="utf-8")
        cls.theme = (SOURCES / "Theme.swift").read_text(encoding="utf-8")
        cls.thermal = (SOURCES / "ThermalPerformance.swift").read_text(encoding="utf-8")
        cls.workflow = (ROOT / ".github/workflows/build-ios.yml").read_text(encoding="utf-8")


    def test_equalizer_slider_updates_coalesce_persistence_without_delaying_audio(self):
        model = self.equalizer.split("final class EqualizerModel", 1)[1].split(
            "final class SpectrumModel", 1
        )[0]
        self.assertIn("didSet { apply(); scheduleSave() }", model)
        self.assertIn("DispatchQueue.main.asyncAfter(deadline: .now() + 0.2", model)
        self.assertIn("pendingSave?.cancel()", model)
        self.assertIn("self?.flushPendingSave()", model)
        self.assertIn("UIApplication.willResignActiveNotification", model)
        # DSP parameter application remains immediate while disk-backed preferences are coalesced.
        self.assertIn("unit.bands[i].gain = gains[i]", model)
        self.assertNotIn("didSet { apply(); save() }", model)

    def test_volume_slider_keeps_audio_live_and_coalesces_preference_writes(self):
        manager = self.player_manager.split("final class PlayerManager", 1)[1]
        volume = manager.split("@Published var volume:", 1)[1].split("@Published private(set) var volumeAvailable", 1)[0]
        self.assertIn("scheduleVolumeSave()", volume)
        self.assertIn("active.volume = Float(normalized)", volume)
        self.assertNotIn('UserDefaults.standard.set(normalized, forKey: "player.volume")', volume)
        self.assertIn("DispatchQueue.main.asyncAfter(deadline: .now() + 0.2", manager)
        self.assertIn("pendingVolumeSave?.cancel()", manager)
        self.assertIn("UIApplication.willResignActiveNotification", manager)
        self.assertIn("flushPendingVolumeSave()", manager)

    def test_spectrum_fft_is_rate_limited_before_expensive_transform(self):
        analyzer = self.equalizer.split("final class SpectrumAnalyzer", 1)[1].split(
            "struct EqualizerView", 1
        )[0]
        self.assertIn("minimumAnalysisInterval: TimeInterval = 1.0 / 45.0", analyzer)
        self.assertIn("let analysisElapsed = min(max(now - lastAnalysisTime, 0), 0.2)", analyzer)
        self.assertIn("ref - Float(analysisElapsed * 15)", analyzer)
        self.assertIn("appendSamples(data, count: count)", analyzer)
        self.assertIn("historyCount == n", analyzer)
        self.assertLess(
            analyzer.index("guard now - lastAnalysisTime >= minimumAnalysisInterval else { return nil }"),
            analyzer.index("vDSP_fft_zrip")
        )

    def test_ci_creates_and_runs_the_exact_iphone_14_pro_max_simulator(self):
        self.assertIn('select(.name == "iPhone 14 Pro Max")', self.workflow)
        self.assertIn("    concurrency:\n      group: ios-main\n      cancel-in-progress: true", self.workflow)
        self.assertIn("    concurrency:\n      group: ios-release-main\n      cancel-in-progress: false", self.workflow)
        self.assertNotIn("\nconcurrency:\n", self.workflow.split("on:", 1)[0])
        self.assertNotIn("[skip release]", self.workflow)
        self.assertIn('xcrun simctl create "iPhone 14 Pro Max CI"', self.workflow)
        self.assertIn('platform=iOS Simulator,id=$IOS_SIMULATOR_ID', self.workflow)
        self.assertNotIn("grep -F -m1 'iPhone 14 Pro Max ('", self.workflow)
        # XcodeGen is installed independently in the simulator and release jobs.
        self.assertEqual(self.workflow.count("brew install xcodegen"), 2)
        self.assertIn("id: generate-xcode-project", self.workflow)
        self.assertIn("steps.generate-xcode-project.outcome == 'success'", self.workflow)

    def test_spectrum_refresh_rate_is_selectable_up_to_120fps_and_thermal_capped(self):
        self.assertIn('@AppStorage("app.spectrum.refreshRate") private var spectrumRefreshRate = 120', (SOURCES / "ServiceViews.swift").read_text(encoding="utf-8"))
        self.assertIn('ForEach([30, 60, 90, 120]', (SOURCES / "ServiceViews.swift").read_text(encoding="utf-8"))
        self.assertIn('spectrumInterval(preferredFPS: spectrumRefreshRate)', self.components)
        self.assertIn('spectrumInterval(preferredFPS: spectrumRefreshRate)', self.equalizer)
        self.assertIn('case .critical: thermalMaximum = 30', self.thermal)
        self.assertIn('case .serious: thermalMaximum = 60', self.thermal)
        self.assertIn('default: thermalMaximum = 120', self.thermal)
        self.assertIn('spectrumRefreshRate = 120', (SOURCES / "ServiceViews.swift").read_text(encoding="utf-8"))

    def test_local_audio_spectrum_tap_only_runs_during_playback(self):
        engine = self.playback.split("final class EngineBackend", 1)[1].split(
            "private final class StreamSpectrumTapContext", 1
        )[0]
        self.assertIn("private var spectrumTapInstalled = false", engine)
        self.assertIn("bufferSize: 512", engine)
        pause = engine.split("func pause()", 1)[1].split("func seek(", 1)[0]
        stop = engine.split("func stop()", 1)[1].split("private func prepareGraph", 1)[0]
        self.assertIn("engine.pause()", pause)
        self.assertIn("removeSpectrumTap()", pause)
        self.assertIn("engine.pause()", stop)
        self.assertIn("removeSpectrumTap()", stop)
        self.assertIn("installSpectrumTap()", engine.split("func play()", 1)[1].split("func pause()", 1)[0])

    def test_stream_spectrum_accumulates_a_full_fft_window(self):
        self.assertIn("analysisChunkFrames: AVAudioFrameCount = 512", self.playback)
        self.assertIn("private static let n = 2048", self.equalizer)
        self.assertIn("private var sampleHistory = [Float](repeating: 0, count: SpectrumAnalyzer.n)", self.equalizer)
        self.assertIn("private var accumulatedFrames = 0", self.playback)
        self.assertIn("accumulatedFrames += count", self.playback)
        self.assertIn("guard accumulatedFrames == chunkFrames else { continue }", self.playback)
        self.assertIn("pcm.frameLength = analysisChunkFrames", self.playback)

    def test_spectrum_does_not_publish_unused_history_on_every_audio_frame(self):
        spectrum = self.equalizer.split("final class SpectrumModel", 1)[1].split(
            "final class SpectrumAnalyzer", 1
        )[0]
        self.assertIn("private(set) var hasRealFrames = false", spectrum)
        self.assertIn("hasRealFrames = true", spectrum)
        self.assertIn("hasRealFrames = false", spectrum)
        self.assertIn("let peakDecay = Float(elapsed * 0.27)", spectrum)
        self.assertIn("let progress = Float(min(max((now - lastUpdateTime) / transitionDuration, 0), 1))", spectrum)
        self.assertIn("previousBars[index] += (bars[index] - previousBars[index]) * progress", spectrum)
        self.assertIn("func interpolationProgress(at time: TimeInterval) -> Float", spectrum)
        self.assertIn("interpolatedBar(at: time, index: i, progress: interpolationProgress)", self.equalizer)
        self.assertIn("interpolatedBar(at: phase, index: index, progress: interpolationProgress)", self.components)
        self.assertIn("func enqueue(_ new: [Float])", spectrum)
        self.assertIn("pendingFrame = new", spectrum)
        self.assertIn("guard !deliveryScheduled else", spectrum)
        self.assertIn("self.push(latest)", spectrum)
        self.assertNotIn("@Published var history", spectrum)
        self.assertNotIn("history.append", spectrum)
        self.assertIn("spectrum.hasRealFrames", self.components)

    def test_playback_backends_isolate_avfoundation_callbacks_on_main_actor(self):
        self.assertIn("@MainActor\nprotocol PlaybackBackend", self.playback)
        self.assertIn("@MainActor\nfinal class EngineBackend", self.playback)
        self.assertIn("@MainActor\nfinal class StreamBackend", self.playback)
        self.assertGreaterEqual(self.playback.count("Task { @MainActor in"), 2)
        downloads = (SOURCES / "Downloads.swift").read_text(encoding="utf-8")
        self.assertIn("@preconcurrency import AVFoundation", downloads)

    def test_equalizer_drawing_uses_immutable_graphics_contexts(self):
        self.assertNotIn("var ctx = ctx", self.equalizer)
        self.assertEqual(self.equalizer.count("let ctx = ctx"), 3)

    def test_full_player_uses_modern_on_change_closures(self):
        self.assertNotIn(".onChange(of: clock.currentTime) { newValue in", self.full_player)
        self.assertNotIn(".onChange(of: customHours) { customHours", self.full_player)
        self.assertNotIn(".onChange(of: customMinutes) { customMinutes", self.full_player)
        self.assertIn(".onChange(of: clock.currentTime) { _, newValue in", self.full_player)

    def test_spectrum_decay_is_time_based_and_independent_of_playback_clock_frequency(self):
        spectrum = self.equalizer.split("final class SpectrumModel", 1)[1].split(
            "final class SpectrumAnalyzer", 1
        )[0]
        self.assertIn("private var lastDecayTime = Date.timeIntervalSinceReferenceDate", spectrum)
        self.assertIn("lastDecayTime = now", spectrum)
        self.assertIn("let decaySteps = Float(elapsed / 0.25)", spectrum)
        self.assertIn("let barMultiplier = powf(0.8, decaySteps)", spectrum)
        self.assertIn("let peakDecay = 0.03 * decaySteps", spectrum)
        self.assertNotIn("bars[index] * 0.8", spectrum)

    def test_spectrum_frames_do_not_broadcast_redundant_swiftui_updates(self):
        spectrum = self.equalizer.split("final class SpectrumModel", 1)[1].split(
            "final class SpectrumAnalyzer", 1
        )[0]
        self.assertIn("private(set) var bars:", spectrum)
        self.assertIn("private(set) var peaks:", spectrum)
        self.assertNotIn("@Published var bars:", spectrum)
        self.assertNotIn("@Published var peaks:", spectrum)
        self.assertIn("TimelineView(.animation(minimumInterval: thermalPolicy.spectrumInterval(preferredFPS: spectrumRefreshRate)", self.components)
        self.assertIn("let spectrum = SpectrumModel.shared", self.components)

    def test_settings_scroll_keeps_ambient_and_card_compositing_static(self):
        settings = (SOURCES / "ServiceViews.swift").read_text(encoding="utf-8")
        self.assertIn('accessibilityIdentifier("settings.scroll")', settings)
        card = settings.split("private struct SettingsGlassCard", 1)[1].split(
            "private struct PlaybackSettingsCard", 1
        )[0]
        self.assertIn("AppBackground(animatesAmbientGlow: false)", settings)
        self.assertIn(".shadow(color: Theme.accentB.opacity(0.08), radius: 9, y: 4)", card)
        self.assertLess(card.index(".shadow(color:"), card.index("\n        }\n        .overlay"))
        self.assertNotIn("\n        .shadow(color:", card)

    def test_eq_static_curve_is_not_recomputed_on_every_spectrum_frame(self):
        graph = self.equalizer.split("private var graphCard", 1)[1].split("private func drawSpectrum", 1)[0]
        spectrum = self.equalizer.split("private func drawSpectrum", 1)[1].split("private func drawEQCurve", 1)[0]
        curve = self.equalizer.split("private func drawEQCurve", 1)[1].split("private var bandSelector", 1)[0]
        self.assertIn("drawGrid(ctx, size)", graph)
        self.assertIn("drawSpectrum(ctx, size, at:", graph)
        self.assertIn("drawEQCurve(ctx, size)", graph)
        self.assertLess(graph.index("drawGrid(ctx, size)"), graph.index("TimelineView("))
        self.assertLess(graph.index("TimelineView("), graph.index("drawEQCurve(ctx, size)"))
        self.assertNotIn("func response(", spectrum)
        self.assertNotIn("addFilter(.blur", spectrum)
        self.assertIn("func response(", curve)
        self.assertIn("ctx.drawLayer", curve)

    def test_app_background_uses_radial_glows_without_live_blur_filters(self):
        background = self.theme.split("struct AppBackground", 1)[1].split("struct GradientButtonStyle", 1)[0]
        self.assertIn("RadialGradient(", background)
        self.assertNotIn(".blur(", background)

    def test_playlist_detail_backdrop_decodes_a_smaller_cover(self):
        detail = (SOURCES / "PlaylistDetailViews.swift").read_text(encoding="utf-8")
        self.assertIn(".frame(width: 230, height: 230)", detail)
        self.assertLess(detail.index(".blur(radius: 35)"), detail.index(".scaleEffect(2)"))
        self.assertIn(".frame(width: 460, height: 460)", detail)

    def test_eq_spectrum_batches_bars_and_peaks_into_two_canvas_draw_calls(self):
        spectrum = self.equalizer.split("private func drawSpectrum", 1)[1].split(
            "private func drawGrid", 1
        )[0]
        self.assertIn("var barsPath = Path()", spectrum)
        self.assertIn("var peaksPath = Path()", spectrum)
        self.assertIn("barsPath.addRoundedRect(", spectrum)
        self.assertIn("peaksPath.addRoundedRect(", spectrum)
        self.assertEqual(spectrum.count("ctx.fill("), 2)
        self.assertIn("spectrum.interpolatedBar(at: time, index: i, progress: interpolationProgress)", spectrum)

    def test_spectrum_canvases_refresh_independently_of_audio_frame_publication(self):
        self.assertIn("minimumInterval: thermalPolicy.spectrumInterval(preferredFPS: spectrumRefreshRate), paused: !isActive", self.components)
        self.assertIn("TimelineView(.animation(minimumInterval: thermalPolicy.spectrumInterval(preferredFPS: spectrumRefreshRate), paused: !player.isPlaying))", self.equalizer)
        self.assertIn("spectrum.interpolatedBar(at: time, index: i, progress: interpolationProgress)", self.equalizer)
        self.assertNotIn("@Published var bars:", self.equalizer)
        self.assertIn("default: 1.0 / 60.0", self.thermal)

    def test_full_player_seek_bar_uses_adaptive_smooth_refresh(self):
        self.assertIn("minimumInterval: thermalPolicy.seekBarInterval, paused: !player.isPlaying || scrubbing", self.full_player)
        self.assertIn("default: 1.0 / 60.0", self.thermal)

    def test_animated_artwork_and_typography_use_bounded_refresh_rates(self):
        self.assertIn("minimumInterval: thermalPolicy.coverInterval, paused: !isAnimating", self.theme)
        self.assertIn("minimumInterval: thermalPolicy.titleInterval", self.components)
        cover = self.theme.split("struct AnimatedTrackCover", 1)[1].split("struct PlaylistCover", 1)[0]
        self.assertIn("TrackCover(track: track, size: size)", cover)
        self.assertIn("TimelineView(.animation(minimumInterval: thermalPolicy.coverInterval", cover)
        self.assertLess(cover.index("TrackCover(track: track, size: size)"), cover.index("TimelineView("))
        self.assertIn(".repeatForever(autoreverses: true)", cover)
        self.assertIn(".scaleEffect(isAnimating ? (pulseActive ? 1.008 : 0.992) : 1)", cover)
        self.assertIn("default: 1.0 / 60.0", self.thermal)

    def test_full_player_backdrop_uses_a_downsampled_cover(self):
        self.assertIn("TrackCover(track: player.currentTrack, size: 260, corner: 0)", self.full_player)
        self.assertLess(self.full_player.index(".blur(radius: 36)"), self.full_player.index(".scaleEffect(2)"))
        self.assertIn(".frame(width: 520, height: 520)", self.full_player)
        self.assertNotIn("TrackCover(track: player.currentTrack, size: 700, corner: 0)", self.full_player)

    def test_fft_band_scratch_storage_is_reused(self):
        self.assertIn("private var dbs: [Float]", self.equalizer)
        self.assertNotIn("var dbs = [Float](repeating: -120, count: bars)", self.equalizer)

    def test_now_playing_remote_artwork_reuses_downsampled_shared_cache(self):
        artwork = self.player_manager.split("private func loadArtwork(for track: Track)", 1)[1]
        self.assertIn("LocalImageCache.loadRemoteImage(at: url, targetSize: 600)", artwork)
        self.assertNotIn("UIImage(data: result.0)", artwork)
        self.assertNotIn("URLSession.shared.data(from: url)", artwork)

    def test_now_playing_progress_refresh_only_updates_timing_metadata(self):
        refresh = self.player_manager.split(
            "private func refreshNowPlayingProgressIfNeeded()", 1
        )[1].split("private func updateNowPlaying()", 1)[0]
        self.assertIn("nowPlayingCenter.nowPlayingInfo", refresh)
        self.assertIn("MPNowPlayingInfoPropertyElapsedPlaybackTime", refresh)
        self.assertIn("MPNowPlayingInfoPropertyPlaybackRate", refresh)
        self.assertIn("MPNowPlayingInfoPropertyDefaultPlaybackRate", refresh)
        self.assertIn("nowPlayingCenter.nowPlayingInfo = info", refresh)
        self.assertNotIn("MPRemoteCommandCenter.shared()", refresh)
        self.assertNotIn("MPMediaItemPropertyTitle", refresh)
        self.assertNotIn("MPMediaItemPropertyArtist", refresh)
        self.assertIn("nowPlayingCenter.playbackState = isPlaying ? .playing : .paused", refresh)

    def test_decoded_artwork_cache_is_purged_on_ios_memory_warning(self):
        cache = self.theme.split("enum LocalImageCache", 1)[1].split("private struct CachedLocalImage", 1)[0]
        self.assertIn("UIApplication.didReceiveMemoryWarningNotification", cache)
        self.assertIn("cache.removeAllObjects()", cache)
        self.assertIn("private static func prepareCache()", cache)
        self.assertIn("prepareCache()", cache)
        self.assertIn("Disk-backed originals remain untouched", cache)

    def test_simultaneous_remote_artwork_requests_are_coalesced(self):
        pool = self.theme.split("private actor RemoteArtworkRequestPool", 1)[1].split(
            "enum LocalImageCache", 1
        )[0]
        self.assertIn("private var requests: [String: Task<UIImage?, Never>]", pool)
        self.assertIn("if let existing = requests[key]", pool)
        self.assertIn("requests[key] = request", pool)
        self.assertIn("requests[key] = nil", pool)
        self.assertIn("RemoteArtworkRequestPool.shared.image(for: url, maxPixelSize: maxPixelSize)", self.theme)
        self.assertNotIn("URLSession.shared.data(from: url)", self.theme.split("func loadRemoteImage", 1)[1].split("}", 1)[0])

    def test_remote_track_artwork_is_downsampled_and_cached(self):
        self.assertIn("CGImageSourceCreateWithData(data as CFData, nil)", self.theme)
        self.assertIn("kCGImageSourceThumbnailMaxPixelSize: maxPixelSize", self.theme)
        self.assertIn("CachedRemoteImage(url: url, targetSize: size)", self.theme)
        self.assertNotIn("AsyncImage(url: url)", self.theme)

    def test_thermal_policy_reduces_decorative_refresh_work_only_under_pressure(self):
        self.assertIn("ProcessInfo.thermalStateDidChangeNotification", self.thermal)
        self.assertIn("var animatesAmbientGlow: Bool = true", (SOURCES / "Theme.swift").read_text(encoding="utf-8"))
        self.assertIn("AppBackground(animatesAmbientGlow: false)", (SOURCES / "ServiceViews.swift").read_text(encoding="utf-8"))
        self.assertIn("case .serious:", self.thermal)
        self.assertIn("case .critical:", self.thermal)
        self.assertIn("case .fair:", self.thermal)
        self.assertIn("case .fair: 1.0 / 60.0", self.thermal)
        self.assertIn("case .serious: 1.0 / 45.0", self.thermal)
        self.assertIn("case .critical: 1.0 / 30.0", self.thermal)
        self.assertIn("default: 1.0 / 60.0", self.thermal)
        self.assertIn("var isConstrained: Bool", self.thermal)
        self.assertIn("thermalPolicy.seekBarInterval", self.full_player)
        self.assertIn("thermalPolicy.spectrumInterval", self.components)
        self.assertIn("thermalPolicy.coverInterval", self.theme)
        self.assertIn("thermalPolicy.titleInterval", self.components)
        self.assertIn(".blur(radius: 36)", self.full_player)
        self.assertLess(self.full_player.index(".blur(radius: 36)"), self.full_player.index(".scaleEffect(2)"))
        self.assertNotIn(".blur(radius: 72)", self.full_player)
        self.assertIn(".opacity(0.32)", self.full_player)
        self.assertIn("if !animatesAmbientGlow || constrained || reduceMotion", self.theme)

    def test_thermal_policy_does_not_change_audio_engine_or_spectrum_tap(self):
        engine = self.playback.split("final class EngineBackend", 1)[1].split(
            "private final class StreamSpectrumTapContext", 1
        )[0]
        self.assertIn("installSpectrumTap()", engine)
        self.assertIn("removeSpectrumTap()", engine)
        self.assertNotIn("thermalPolicy", self.playback)

    def test_playback_clock_uses_half_second_samples_with_interpolated_seek_bars(self):
        self.assertIn("isPlaying ? 0.5 : 1.0", self.player_manager)
        self.assertNotIn("isPlaying ? 0.25 : 1.0", self.player_manager)
        mini = self.components.split("private struct MiniPlayerProgress", 1)[1].split(
            "struct MiniPlayer: View", 1
        )[0]
        self.assertIn("TimelineView(.animation(minimumInterval: thermalPolicy.seekBarInterval, paused: !player.isPlaying))", mini)
        self.assertIn("playbackAnchorTime + elapsed * Double(player.playbackRate)", mini)
        self.assertIn("onChange(of: clock.currentTime)", mini)
        self.assertIn("onChange(of: player.playbackRate)", mini)
        full = self.full_player.split("private struct FullPlayerSeekBar", 1)[1].split(
            "struct FullPlayerView: View", 1
        )[0]
        self.assertIn("playbackAnchorTime + elapsed", full)

    def test_playback_clock_updates_are_isolated_from_player_layouts(self):
        full_view = self.full_player.split("struct FullPlayerView: View", 1)[1].split("struct SleepTimerSheet: View", 1)[0]
        self.assertNotIn("@EnvironmentObject var clock: PlaybackClock", full_view)
        self.assertIn("FullPlayerSeekBar()", full_view)
        self.assertIn("FullPlayerStatusLine()", full_view)
        mini_view = self.components.split("struct MiniPlayer: View", 1)[1]
        self.assertNotIn("@EnvironmentObject var clock: PlaybackClock", mini_view)
        self.assertIn("MiniPlayerProgress()", mini_view)


if __name__ == "__main__":
    unittest.main()
