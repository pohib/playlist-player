import AVFoundation
import SwiftUI
import Accelerate
import UIKit



final class EqualizerModel: ObservableObject {
    static let shared = EqualizerModel()

    static let defaultFrequencies: [Float] = [60, 230, 910, 3600, 14000]
    static let maxGain: Float = 12
    static let minFrequency: Float = 20
    static let maxFrequency: Float = 20000
    static let minQ: Float = 0.3
    static let maxQ: Float = 10

    struct Preset: Identifiable, Codable {
        let name: String
        let gains: [Float]
        // Optional fields keep presets saved by older app versions readable.
        let frequencies: [Float]?
        let qValues: [Float]?

        init(name: String, gains: [Float], frequencies: [Float]? = nil, qValues: [Float]? = nil) {
            self.name = name
            self.gains = gains
            self.frequencies = frequencies
            self.qValues = qValues
        }

        var id: String { name }
    }

    static let presets: [Preset] = [
        Preset(name: "Плоский", gains: [0, 0, 0, 0, 0]),
        Preset(name: "Бас", gains: [6, 4, 0, -1, -2]),
        Preset(name: "Высокие", gains: [-2, -1, 0, 4, 6]),
        Preset(name: "Вокал", gains: [-2, 0, 4, 3, -1]),
        Preset(name: "Рок", gains: [5, 3, -2, 3, 5]),
        Preset(name: "Поп", gains: [-1, 3, 4, 2, -1]),
        Preset(name: "Электроника", gains: [5, 2, -1, 3, 4]),
        Preset(name: "Классика", gains: [3, 2, -1, 2, 3])
    ]

    let unit = AVAudioUnitEQ(numberOfBands: 5)
    @Published var enabled: Bool { didSet { apply(); scheduleSave() } }
    @Published var gains: [Float] { didSet { apply(); scheduleSave() } }
    @Published var frequencies: [Float] { didSet { apply(); scheduleSave() } }
    @Published var qValues: [Float] { didSet { apply(); scheduleSave() } }
    @Published var presetName: String?
    @Published private(set) var userPresets: [Preset] = []
    private var pendingSave: DispatchWorkItem?
    private var saveObserver: NSObjectProtocol?

    init() {
        let d = UserDefaults.standard
        enabled = d.object(forKey: "eq.enabled") as? Bool ?? true
        if let saved = d.array(forKey: "eq.gains") as? [Double], saved.count == 5 {
            gains = saved.map { Float($0) }
        } else {
            gains = [0, 0, 0, 0, 0]
        }
        let savedFrequencies = d.array(forKey: "eq.frequencies") as? [Double]
        frequencies = savedFrequencies?.count == 5
            ? savedFrequencies!.map { min(Self.maxFrequency, max(Self.minFrequency, Float($0))) }
            : Self.defaultFrequencies
        let savedQ = d.array(forKey: "eq.q") as? [Double]
        qValues = savedQ?.count == 5
            ? savedQ!.map { min(Self.maxQ, max(Self.minQ, Float($0))) }
            : Array(repeating: 1.0, count: 5)
        presetName = d.string(forKey: "eq.preset")
        if let data = d.data(forKey: "eq.user"),
           let decoded = try? JSONDecoder().decode([Preset].self, from: data) {
            userPresets = decoded
        }
        configureBands()
        apply()
        saveObserver = NotificationCenter.default.addObserver(
            forName: UIApplication.willResignActiveNotification,
            object: nil,
            queue: .main
        ) { [weak self] _ in
            self?.flushPendingSave()
        }
    }

    deinit {
        pendingSave?.cancel()
        if let saveObserver {
            NotificationCenter.default.removeObserver(saveObserver)
        }
    }

    /// Slider drags can emit dozens of values per second. Keep EQ parameters
    /// live, but coalesce synchronous UserDefaults writes until interaction settles.
    private func scheduleSave() {
        pendingSave?.cancel()
        let work = DispatchWorkItem { [weak self] in
            self?.pendingSave = nil
            self?.save()
        }
        pendingSave = work
        DispatchQueue.main.asyncAfter(deadline: .now() + 0.2, execute: work)
    }

    private func flushPendingSave() {
        guard pendingSave != nil else { return }
        pendingSave?.cancel()
        pendingSave = nil
        save()
    }

    var allPresets: [Preset] { Self.presets + userPresets }
    func isUserPreset(_ name: String) -> Bool { userPresets.contains { $0.name == name } }

    private func configureBands() {
        for (i, band) in unit.bands.enumerated() {
            band.filterType = i == 0 ? .lowShelf : (i == 4 ? .highShelf : .parametric)
            band.frequency = frequencies[i]
            band.bandwidth = Self.bandwidth(forQ: qValues[i])
            band.gain = 0
            band.bypass = false
        }
    }

    private func apply() {
        unit.bypass = !enabled
        for i in 0..<5 {
            unit.bands[i].frequency = frequencies[i]
            unit.bands[i].bandwidth = Self.bandwidth(forQ: qValues[i])
            unit.bands[i].gain = gains[i]
        }
        
        unit.globalGain = -max(0, gains.max() ?? 0) * 0.7
    }

    private func save() {
        let d = UserDefaults.standard
        d.set(enabled, forKey: "eq.enabled")
        d.set(gains.map { Double($0) }, forKey: "eq.gains")
        d.set(frequencies.map { Double($0) }, forKey: "eq.frequencies")
        d.set(qValues.map { Double($0) }, forKey: "eq.q")
        d.set(presetName, forKey: "eq.preset")
    }

    func setGain(_ band: Int, value: Float) {
        guard gains.indices.contains(band) else { return }
        let clamped = min(Self.maxGain, max(-Self.maxGain, value))
        guard clamped != gains[band] else { return }
        presetName = nil
        gains[band] = clamped
    }

    static func bandwidth(forQ rawQ: Float) -> Float {
        let q = min(maxQ, max(minQ, rawQ))
        let q2 = q * q
        let ratio = 2 * q2 + 1 + sqrt(4 * q2 + 1)
        return min(5, max(0.05, log2(ratio / (2 * q2))))
    }

    func frequencyRange(for band: Int) -> ClosedRange<Float> {
        let lower = band == 0 ? Self.minFrequency : frequencies[band - 1] * 1.03
        let upper = band == 4 ? Self.maxFrequency : frequencies[band + 1] / 1.03
        return min(lower, upper)...max(lower, upper)
    }

    func setFrequency(_ band: Int, value: Float) {
        guard frequencies.indices.contains(band) else { return }
        let range = frequencyRange(for: band)
        let next = min(range.upperBound, max(range.lowerBound, value))
        guard abs(next - frequencies[band]) > 0.1 else { return }
        presetName = nil
        frequencies[band] = next
    }

    func setQ(_ band: Int, value: Float) {
        guard qValues.indices.contains(band) else { return }
        let next = min(Self.maxQ, max(Self.minQ, value))
        guard abs(next - qValues[band]) > 0.001 else { return }
        presetName = nil
        qValues[band] = next
    }

    func nudge(_ band: Int, by delta: Float) {
        guard gains.indices.contains(band) else { return }
        setGain(band, value: gains[band] + delta)
    }

    func apply(preset name: String) {
        guard let p = allPresets.first(where: { $0.name == name }) else { return }
        presetName = name
        gains = p.gains
        frequencies = p.frequencies?.count == 5 ? p.frequencies! : Self.defaultFrequencies
        qValues = p.qValues?.count == 5 ? p.qValues! : Array(repeating: 1, count: 5)
    }

    func saveUserPreset(named raw: String) {
        let name = raw.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !name.isEmpty,
              !Self.presets.contains(where: { $0.name.caseInsensitiveCompare(name) == .orderedSame }) else { return }
        userPresets.removeAll { $0.name.caseInsensitiveCompare(name) == .orderedSame }
        userPresets.append(Preset(name: name, gains: gains, frequencies: frequencies, qValues: qValues))
        presetName = name
        persistUserPresets()
        save()
    }

    func deleteUserPreset(_ name: String) {
        userPresets.removeAll { $0.name == name }
        if presetName == name { presetName = nil; save() }
        persistUserPresets()
    }

    private func persistUserPresets() {
        if let data = try? JSONEncoder().encode(userPresets) {
            UserDefaults.standard.set(data, forKey: "eq.user")
        }
    }
}



final class SpectrumModel: ObservableObject {
    static let shared = SpectrumModel()
    static let barCount = 40

    private(set) var bars: [Float] = Array(repeating: 0, count: SpectrumModel.barCount)
    private(set) var peaks: [Float] = Array(repeating: 0, count: SpectrumModel.barCount)
    private(set) var hasRealFrames = false
    private var previousBars = Array(repeating: Float.zero, count: SpectrumModel.barCount)
    private var lastUpdateTime = Date.timeIntervalSinceReferenceDate
    private var lastDecayTime = Date.timeIntervalSinceReferenceDate
    private var transitionDuration: TimeInterval = 1.0 / 60.0
    private let pendingLock = NSLock()
    private var pendingFrame: [Float]?
    private var deliveryScheduled = false

    /// Coalesce audio-thread publications so a busy main thread never builds a
    /// queue of obsolete spectrum frames. Only the newest measurement is useful.
    func enqueue(_ new: [Float]) {
        guard new.count == Self.barCount else { return }
        pendingLock.lock()
        pendingFrame = new
        guard !deliveryScheduled else {
            pendingLock.unlock()
            return
        }
        deliveryScheduled = true
        pendingLock.unlock()

        DispatchQueue.main.async { [weak self] in
            guard let self else { return }
            self.pendingLock.lock()
            let latest = self.pendingFrame
            self.pendingFrame = nil
            self.deliveryScheduled = false
            self.pendingLock.unlock()
            if let latest { self.push(latest) }
        }
    }

    func push(_ new: [Float]) {
        guard new.count == Self.barCount else { return }
        let now = Date.timeIntervalSinceReferenceDate
        let elapsed = min(max(now - lastUpdateTime, 0), 1.0 / 6.0)
        let progress = Float(min(max((now - lastUpdateTime) / transitionDuration, 0), 1))
        for index in bars.indices {
            previousBars[index] += (bars[index] - previousBars[index]) * progress
        }
        transitionDuration = min(max(elapsed, 1.0 / 120.0), 1.0 / 6.0)
        lastUpdateTime = now
        lastDecayTime = now
        bars = new
        let peakDecay = Float(elapsed * 0.27)
        for i in 0..<new.count {
            peaks[i] = max(new[i], peaks[i] - peakDecay)
        }
        hasRealFrames = true
    }

    func interpolationProgress(at time: TimeInterval) -> Float {
        Float(min(max((time - lastUpdateTime) / transitionDuration, 0), 1))
    }

    func interpolatedBar(at time: TimeInterval, index: Int) -> Float {
        interpolatedBar(at: time, index: index, progress: interpolationProgress(at: time))
    }

    func interpolatedBar(at time: TimeInterval, index: Int, progress: Float) -> Float {
        guard bars.indices.contains(index), previousBars.indices.contains(index) else { return 0 }
        let previous = previousBars[index]
        let current = bars[index]
        return previous + (current - previous) * progress
    }

    func reset() {
        bars = Array(repeating: 0, count: Self.barCount)
        previousBars = bars
        peaks = Array(repeating: 0, count: Self.barCount)
        hasRealFrames = false
        lastUpdateTime = Date.timeIntervalSinceReferenceDate
        lastDecayTime = lastUpdateTime
        transitionDuration = 1.0 / 60.0
    }

    func decay() {
        let now = Date.timeIntervalSinceReferenceDate
        let elapsed = min(max(now - lastDecayTime, 0), 1.0)
        lastDecayTime = now
        // Preserve the original 4 Hz visual decay curve when the playback clock
        // is sampled less often, rather than slowing spectrum tails with the timer.
        let decaySteps = Float(elapsed / 0.25)
        let barMultiplier = powf(0.8, decaySteps)
        let peakDecay = 0.03 * decaySteps
        for index in bars.indices {
            bars[index] = bars[index] < 0.01 ? 0 : bars[index] * barMultiplier
            peaks[index] = peaks[index] < peakDecay ? 0 : peaks[index] - peakDecay
        }
    }
}


final class SpectrumAnalyzer {
    private static let n = 2048
    private let log2n: vDSP_Length = 11
    private let setup: FFTSetup
    private let window: [Float]
    private var windowed = [Float](repeating: 0, count: SpectrumAnalyzer.n)
    private var real = [Float](repeating: 0, count: SpectrumAnalyzer.n / 2)
    private var imag = [Float](repeating: 0, count: SpectrumAnalyzer.n / 2)
    private var mags = [Float](repeating: 0, count: SpectrumAnalyzer.n / 2)
    private var dbs: [Float]
    private var ref: Float = 40
    private var analyzedSampleRate: Double = 0
    // A rolling 2048-sample window lets 512-frame audio callbacks overlap by 75%,
    // producing fresh spectral data near the audio callback cadence without increasing FFT size.
    private var sampleHistory = [Float](repeating: 0, count: SpectrumAnalyzer.n)
    private var historyWriteIndex = 0
    private var historyCount = 0
    private var lastAnalysisTime = ProcessInfo.processInfo.systemUptime
    // Audio callbacks arrive more often than needed for a smooth 120 Hz display.
    // Analyze at 45 Hz and interpolate on the UI timeline to avoid needless FFT heat.
    private let minimumAnalysisInterval: TimeInterval = 1.0 / 45.0
    private var frequencyBands: [(lower: Int, upper: Int, correction: Float)] = []
    private let bars: Int

    init(bars: Int) {
        self.bars = bars
        dbs = [Float](repeating: -120, count: bars)
        setup = vDSP_create_fftsetup(11, FFTRadix(kFFTRadix2))!
        var w = [Float](repeating: 0, count: SpectrumAnalyzer.n)
        vDSP_hann_window(&w, vDSP_Length(SpectrumAnalyzer.n), Int32(vDSP_HANN_NORM))
        window = w
    }

    deinit { vDSP_destroy_fftsetup(setup) }

    private func appendSamples(_ source: UnsafePointer<Float>, count: Int) {
        let n = Self.n
        if count >= n {
            sampleHistory.withUnsafeMutableBufferPointer { destination in
                destination.baseAddress!.update(from: source.advanced(by: count - n), count: n)
            }
            historyWriteIndex = 0
            historyCount = n
            return
        }

        let firstCount = min(count, n - historyWriteIndex)
        sampleHistory.withUnsafeMutableBufferPointer { destination in
            destination.baseAddress!.advanced(by: historyWriteIndex).update(from: source, count: firstCount)
            if firstCount < count {
                destination.baseAddress!.update(from: source.advanced(by: firstCount), count: count - firstCount)
            }
        }
        historyWriteIndex = (historyWriteIndex + count) % n
        historyCount = min(n, historyCount + count)
    }

    func analyze(_ buffer: AVAudioPCMBuffer) -> [Float]? {
        guard let data = buffer.floatChannelData?[0] else { return nil }
        let n = Self.n
        let count = min(Int(buffer.frameLength), n)
        guard count > 0 else { return nil }

        if buffer.format.sampleRate != analyzedSampleRate {
            let sr = Float(buffer.format.sampleRate)
            let binHz = sr / Float(n)
            let fMin: Float = 30
            let fMax = min(16000, sr / 2 - 1)
            frequencyBands = (0..<bars).map { band in
                let f0 = fMin * powf(fMax / fMin, Float(band) / Float(bars))
                let f1 = fMin * powf(fMax / fMin, Float(band + 1) / Float(bars))
                let lower = max(1, Int(f0 / binHz))
                let upper = max(lower, min(n / 2 - 1, Int(f1 / binHz)))
                let correction = 3 * log2f(sqrtf(f0 * f1) / 1000)
                return (lower: lower, upper: upper, correction: correction)
            }
            analyzedSampleRate = buffer.format.sampleRate
            historyWriteIndex = 0
            historyCount = 0
            sampleHistory = [Float](repeating: 0, count: n)
        }

        appendSamples(data, count: count)
        guard historyCount == n else { return nil }

        let now = ProcessInfo.processInfo.systemUptime
        guard now - lastAnalysisTime >= minimumAnalysisInterval else { return nil }
        let analysisElapsed = min(max(now - lastAnalysisTime, 0), 0.2)
        lastAnalysisTime = now

        let firstCount = n - historyWriteIndex
        sampleHistory.withUnsafeBufferPointer { history in
            window.withUnsafeBufferPointer { window in
                windowed.withUnsafeMutableBufferPointer { destination in
                    vDSP_vmul(
                        history.baseAddress!.advanced(by: historyWriteIndex), 1,
                        window.baseAddress!, 1,
                        destination.baseAddress!, 1,
                        vDSP_Length(firstCount)
                    )
                    if historyWriteIndex > 0 {
                        vDSP_vmul(
                            history.baseAddress!, 1,
                            window.baseAddress!.advanced(by: firstCount), 1,
                            destination.baseAddress!.advanced(by: firstCount), 1,
                            vDSP_Length(historyWriteIndex)
                        )
                    }
                }
            }
        }

        real.withUnsafeMutableBufferPointer { rp in
            imag.withUnsafeMutableBufferPointer { ip in
                var split = DSPSplitComplex(realp: rp.baseAddress!, imagp: ip.baseAddress!)
                windowed.withUnsafeBufferPointer { wp in
                    wp.baseAddress!.withMemoryRebound(to: DSPComplex.self, capacity: n / 2) { cp in
                        vDSP_ctoz(cp, 2, &split, 1, vDSP_Length(n / 2))
                    }
                }
                vDSP_fft_zrip(setup, &split, 1, log2n, FFTDirection(FFT_FORWARD))
                mags.withUnsafeMutableBufferPointer { mp in
                    vDSP_zvmags(&split, 1, mp.baseAddress!, 1, vDSP_Length(n / 2))
                }
            }
        }

        for (band, range) in frequencyBands.enumerated() {
            var peak: Float = 0
            for index in range.lower...range.upper {
                peak = max(peak, mags[index])
            }
            dbs[band] = 10 * log10f(max(peak, 1e-12)) + range.correction
        }
        let frameMax = dbs.max() ?? -120
        ref = max(frameMax, ref - Float(analysisElapsed * 15), 10)
        return dbs.map { min(1, max(0, ($0 - (ref - 50)) / 50)) }
    }
}



struct EqualizerView: View {
    @EnvironmentObject var eq: EqualizerModel
    @EnvironmentObject var spectrum: SpectrumModel
    @EnvironmentObject var player: PlayerManager
    @EnvironmentObject private var thermalPolicy: ThermalPerformancePolicy
    @AppStorage("app.spectrum.refreshRate") private var spectrumRefreshRate = 120
    @Environment(\.dismiss) private var dismiss
    @State private var selected = 2
    @State private var dragging = false
    @State private var lastStep = 0
    @State private var showSave = false
    @State private var presetName = ""

    
    private let insetX: CGFloat = 18
    private let top: CGFloat = 34
    private let bottom: CGFloat = 32
    private let fLow: Double = 20
    private let fHigh: Double = 20000

    private func frequencyLabel(_ frequency: Float) -> String {
        if frequency >= 1000 { return String(format: "%.1fk", frequency / 1000).replacingOccurrences(of: ".0k", with: "k") }
        return "\(Int(frequency.rounded()))"
    }

    private func frequency(forX xPos: CGFloat, width: CGFloat) -> Float {
        let t = min(1, max(0, Double((xPos - insetX) / max(1, width - insetX * 2))))
        return Float(pow(10, log10(fLow) + t * (log10(fHigh) - log10(fLow))))
    }

    private func logSliderValue(_ frequency: Float, band: Int) -> Double {
        let range = eq.frequencyRange(for: band)
        return (log10(Double(frequency)) - log10(Double(range.lowerBound)))
            / (log10(Double(range.upperBound)) - log10(Double(range.lowerBound)))
    }

    private func frequency(fromLogSlider value: Double, band: Int) -> Float {
        let range = eq.frequencyRange(for: band)
        let low = log10(Double(range.lowerBound))
        let high = log10(Double(range.upperBound))
        return Float(pow(10, low + min(1, max(0, value)) * (high - low)))
    }

    var body: some View {
        ZStack {
            AppBackground()
            VStack(spacing: 0) {
                header
                    .padding(.horizontal, 20)
                    .padding(.top, 12)
                    .padding(.bottom, 14)
                    .background {
                        LinearGradient(
                            colors: [Theme.bgTop.opacity(0.96), Theme.bgBottom.opacity(0.90)],
                            startPoint: .top,
                            endPoint: .bottom
                        )
                    }
                    .overlay(alignment: .bottom) {
                        Rectangle()
                            .fill(Color.white.opacity(0.08))
                            .frame(height: 1)
                    }

                ScrollView {
                    VStack(spacing: 18) {
                        graphCard
                        bandSelector
                        fineTune
                        presetsSection
                        Text("Тяни точки по графику. Пунктир показывает вклад выбранной полосы: чем выше Q, тем уже её влияние.")
                            .font(.footnote).foregroundStyle(.secondary).multilineTextAlignment(.center)
                    }
                    .padding(20)
                }
            }
        }
        .preferredColorScheme(AppearanceTheme.selected.colorScheme)
        .presentationDragIndicator(.visible)
        .alert("Свой пресет", isPresented: $showSave) {
            TextField("Название", text: $presetName)
            Button("Сохранить") { eq.saveUserPreset(named: presetName) }
            Button("Отмена", role: .cancel) {}
        } message: {
            Text("Текущие настройки будут сохранены в список пресетов")
        }
    }

    

    private var header: some View {
        HStack(spacing: 12) {
            VStack(alignment: .leading, spacing: 2) {
                Text("Эквалайзер").font(.title2.bold())
                Text(eq.presetName ?? "Свои настройки")
                    .font(.caption.weight(.semibold))
                    .foregroundStyle(Theme.accentA)
            }
            Spacer()
            Toggle("", isOn: $eq.enabled).labelsHidden().tint(Theme.accentA)
            Button { dismiss() } label: {
                Image(systemName: "xmark.circle.fill").font(.title2).foregroundStyle(.secondary)
            }
        }
    }

    

    private func x(for frequency: Double, width: CGFloat) -> CGFloat {
        let t = (log10(frequency) - log10(fLow)) / (log10(fHigh) - log10(fLow))
        return insetX + CGFloat(t) * (width - insetX * 2)
    }

    private func y(for gain: Float, height: CGFloat) -> CGFloat {
        let t = 1 - CGFloat((gain + EqualizerModel.maxGain) / (EqualizerModel.maxGain * 2))
        return top + t * (height - top - bottom)
    }

    private func gain(forY yPos: CGFloat, height: CGFloat) -> Float {
        let t = (yPos - top) / (height - top - bottom)
        var g = Float(0.5 - t) * 2 * EqualizerModel.maxGain
        g = (g * 2).rounded() / 2
        return abs(g) < 0.5 ? 0 : g           
    }

    private var graphCard: some View {
        GeometryReader { geo in
            ZStack {
                Canvas { ctx, size in drawGrid(ctx, size) }
                TimelineView(.animation(minimumInterval: thermalPolicy.spectrumInterval(preferredFPS: spectrumRefreshRate), paused: !player.isPlaying)) { timeline in
                    Canvas { ctx, size in
                        drawSpectrum(ctx, size, at: timeline.date.timeIntervalSinceReferenceDate)
                    }
                }
                Canvas { ctx, size in drawEQCurve(ctx, size) }
            }
            .contentShape(Rectangle())
                .gesture(
                    DragGesture(minimumDistance: 0)
                        .onChanged { v in
                            let size = geo.size
                            if !dragging {
                                dragging = true
                                let xs = (0..<5).map { x(for: Double(eq.frequencies[$0]), width: size.width) }
                                selected = xs.enumerated()
                                    .min(by: { abs($0.element - v.startLocation.x) < abs($1.element - v.startLocation.x) })?.offset ?? selected
                                Theme.haptic(.soft)
                            }
                            let g = gain(forY: v.location.y, height: size.height)
                            let step = Int((g * 2).rounded())
                            if step != lastStep { lastStep = step; Theme.haptic(.rigid) }
                            eq.setGain(selected, value: g)
                            eq.setFrequency(selected, value: frequency(forX: v.location.x, width: size.width))
                        }
                        .onEnded { _ in dragging = false }
                )
        }
        .frame(height: 310)
        .background(
            RoundedRectangle(cornerRadius: 24, style: .continuous)
                .fill(LinearGradient(colors: [Color.white.opacity(0.08), Color.white.opacity(0.03)],
                                     startPoint: .top, endPoint: .bottom)))
        .overlay(RoundedRectangle(cornerRadius: 24, style: .continuous).stroke(Color.white.opacity(0.08)))
        .opacity(eq.enabled ? 1 : 0.45)
    }

    private func drawSpectrum(_ ctx: GraphicsContext, _ size: CGSize, at time: TimeInterval) {
        let ctx = ctx
        let plotBottom = size.height - bottom
        let plotHeight = size.height - top - bottom

        let n = max(spectrum.bars.count, 1)
        let gap: CGFloat = 2
        let span = size.width - insetX * 2
        let w = (span - gap * CGFloat(n - 1)) / CGFloat(n)
        let barShading = GraphicsContext.Shading.linearGradient(
            Gradient(colors: [Theme.accentB.opacity(0.15), Theme.accentA.opacity(0.65)]),
            startPoint: CGPoint(x: 0, y: plotBottom), endPoint: CGPoint(x: 0, y: top))
        let interpolationProgress = spectrum.interpolationProgress(at: time)
        var barsPath = Path()
        var peaksPath = Path()

        for i in 0..<n {
            let value = spectrum.interpolatedBar(at: time, index: i, progress: interpolationProgress)
            let h = max(1.5, plotHeight * CGFloat(value))
            let xx = insetX + CGFloat(i) * (w + gap)
            barsPath.addRoundedRect(
                in: CGRect(x: xx, y: plotBottom - h, width: w, height: h),
                cornerSize: CGSize(width: w / 2, height: w / 2)
            )
            if i < spectrum.peaks.count, spectrum.peaks[i] > 0.03 {
                let py = plotBottom - plotHeight * CGFloat(spectrum.peaks[i])
                peaksPath.addRoundedRect(
                    in: CGRect(x: xx, y: py - 2, width: w, height: 2),
                    cornerSize: CGSize(width: 1, height: 1)
                )
            }
        }

        // Batch all bars and peak caps into two Core Graphics draw calls per frame.
        ctx.fill(barsPath, with: barShading)
        ctx.fill(peaksPath, with: .color(Color.white.opacity(0.7)))
    }

    private func drawGrid(_ ctx: GraphicsContext, _ size: CGSize) {
        let ctx = ctx
        let plotBottom = size.height - bottom

        
        for g in [-12, -6, 0, 6, 12] {
            let yy = y(for: Float(g), height: size.height)
            var line = Path()
            line.move(to: CGPoint(x: insetX, y: yy))
            line.addLine(to: CGPoint(x: size.width - insetX, y: yy))
            ctx.stroke(line, with: .color(Color.white.opacity(g == 0 ? 0.28 : 0.07)),
                       style: StrokeStyle(lineWidth: 1, dash: g == 0 ? [] : [3, 4]))
            ctx.draw(Text(g > 0 ? "+\(g)" : "\(g)").font(.system(size: 9)).foregroundColor(.secondary),
                     at: CGPoint(x: 5, y: yy), anchor: .leading)
        }

        
        for i in 0..<5 {
            let xx = x(for: Double(eq.frequencies[i]), width: size.width)
            var line = Path()
            line.move(to: CGPoint(x: xx, y: top - 6))
            line.addLine(to: CGPoint(x: xx, y: plotBottom))
            ctx.stroke(line, with: .color(Color.white.opacity(selected == i ? 0.22 : 0.06)),
                       style: StrokeStyle(lineWidth: 1, dash: [2, 4]))
        }
    }

    private func drawEQCurve(_ ctx: GraphicsContext, _ size: CGSize) {
        let ctx = ctx
        let plotBottom = size.height - bottom
        let accent = Gradient(colors: [Theme.accentA, Theme.accentB])

        func response(_ frequency: Double, only band: Int? = nil) -> Float {
            let logF = log2(frequency)
            var total: Float = 0
            for i in 0..<5 where band == nil || band == i {
                let center = max(20, Double(eq.frequencies[i]))
                let octaves = logF - log2(center)
                let q = max(Double(EqualizerModel.minQ), Double(eq.qValues[i]))
                let sigma = 1.0 / sqrt(q)
                let weight = exp(-0.5 * pow(octaves / sigma, 2))
                total += eq.gains[i] * Float(weight)
            }
            return min(EqualizerModel.maxGain, max(-EqualizerModel.maxGain, total))
        }

        let sampleCount = 220
        var curve = Path()
        var selectedCurve = Path()
        var fill = Path()
        for sample in 0...sampleCount {
            let t = Double(sample) / Double(sampleCount)
            let frequency = pow(10, log10(fLow) + t * (log10(fHigh) - log10(fLow)))
            let xx = insetX + CGFloat(t) * (size.width - insetX * 2)
            let yy = y(for: response(frequency), height: size.height)
            let selectedY = y(for: response(frequency, only: selected), height: size.height)
            let point = CGPoint(x: xx, y: yy)
            let selectedPoint = CGPoint(x: xx, y: selectedY)
            if sample == 0 {
                curve.move(to: point)
                selectedCurve.move(to: selectedPoint)
                fill.move(to: CGPoint(x: xx, y: y(for: 0, height: size.height)))
                fill.addLine(to: point)
            } else {
                curve.addLine(to: point)
                selectedCurve.addLine(to: selectedPoint)
                fill.addLine(to: point)
            }
        }
        fill.addLine(to: CGPoint(x: size.width - insetX, y: y(for: 0, height: size.height)))
        fill.closeSubpath()

        ctx.fill(fill, with: .linearGradient(Gradient(colors: [Theme.accentA.opacity(0.30), Theme.accentB.opacity(0.02)]),
                                             startPoint: CGPoint(x: 0, y: top), endPoint: CGPoint(x: 0, y: plotBottom)))

        
        ctx.stroke(selectedCurve, with: .color(Theme.accentB.opacity(0.9)),
                   style: StrokeStyle(lineWidth: 2, lineCap: .round, dash: [5, 4]))
        ctx.drawLayer { layer in
            layer.addFilter(.blur(radius: 9))
            layer.stroke(curve, with: .color(Theme.accentA.opacity(0.8)), lineWidth: 8)
        }
        ctx.stroke(curve, with: .linearGradient(accent, startPoint: CGPoint(x: 0, y: 0),
                                                endPoint: CGPoint(x: size.width, y: 0)),
                   style: StrokeStyle(lineWidth: 3.5, lineCap: .round, lineJoin: .round))

        
        let pts: [CGPoint] = (0..<5).map { i in
            CGPoint(x: x(for: Double(eq.frequencies[i]), width: size.width),
                    y: y(for: response(Double(eq.frequencies[i])), height: size.height))
        }

        
        for i in 0..<5 {
            let p = pts[i]
            let isSel = selected == i
            if isSel {
                let halo: CGFloat = dragging ? 26 : 20
                ctx.fill(Path(ellipseIn: CGRect(x: p.x - halo, y: p.y - halo, width: halo * 2, height: halo * 2)),
                         with: .color(Theme.accentA.opacity(0.25)))
            }
            let r: CGFloat = isSel ? 13 : 10
            ctx.fill(Path(ellipseIn: CGRect(x: p.x - r, y: p.y - r, width: r * 2, height: r * 2)), with: .color(.white))
            let inner = r - 4
            ctx.fill(Path(ellipseIn: CGRect(x: p.x - inner, y: p.y - inner, width: inner * 2, height: inner * 2)),
                     with: .linearGradient(accent, startPoint: CGPoint(x: p.x - inner, y: p.y - inner),
                                           endPoint: CGPoint(x: p.x + inner, y: p.y + inner)))
            ctx.draw(Text(frequencyLabel(eq.frequencies[i]))
                        .font(.system(size: 10, weight: isSel ? .bold : .regular))
                        .foregroundColor(isSel ? .white : .secondary),
                     at: CGPoint(x: p.x, y: size.height - 12))
        }

        
        let sp = pts[selected]
        let g = eq.gains[selected]
        let tip = (g > 0 ? "+" : "") + String(format: "%.1f дБ · Q %.2f", g, eq.qValues[selected])
        let tipW: CGFloat = 112, tipH: CGFloat = 24
        let tipX = min(max(sp.x - tipW / 2, 4), size.width - tipW - 4)
        let tipY = max(sp.y - 46, 4)
        ctx.fill(Path(roundedRect: CGRect(x: tipX, y: tipY, width: tipW, height: tipH), cornerRadius: 11),
                 with: .color(Color.black.opacity(0.65)))
        ctx.draw(Text(tip).font(.system(size: 11, weight: .bold)).foregroundColor(.white),
                 at: CGPoint(x: tipX + tipW / 2, y: tipY + tipH / 2))    }

    private var bandSelector: some View {
        HStack(spacing: 8) {
            ForEach(0..<5, id: \.self) { i in
                let g = eq.gains[i]
                Button {
                    selected = i
                    Theme.haptic(.soft)
                } label: {
                    VStack(spacing: 2) {
                        Text(frequencyLabel(eq.frequencies[i])).font(.subheadline.weight(.bold))
                        Text((g > 0 ? "+" : "") + String(format: "%.1f", g))
                            .font(.caption2).foregroundStyle(selected == i ? Color.white : Color.secondary)
                    }
                    .frame(maxWidth: .infinity)
                    .padding(.vertical, 9)
                    .background(
                        RoundedRectangle(cornerRadius: 12, style: .continuous)
                            .fill(selected == i ? AnyShapeStyle(Theme.accentGradient)
                                                : AnyShapeStyle(Color.white.opacity(0.08))))
                    .foregroundStyle(Color.white)
                }
            }
        }
    }

    private var fineTune: some View {
        VStack(spacing: 14) {
            HStack(spacing: 16) {
                roundButton("minus") { eq.nudge(selected, by: -0.5); Theme.haptic(.rigid) }
                VStack(spacing: 2) {
                    Text("Усиление").font(.caption).foregroundStyle(.secondary)
                    let g = eq.gains[selected]
                    Text((g > 0 ? "+" : "") + String(format: "%.1f дБ", g))
                        .font(.title2.bold().monospacedDigit())
                }
                .frame(maxWidth: .infinity)
                roundButton("plus") { eq.nudge(selected, by: 0.5); Theme.haptic(.rigid) }
            }
            VStack(alignment: .leading, spacing: 6) {
                HStack {
                    Text("Частота")
                    Spacer()
                    Text(frequencyLabel(eq.frequencies[selected]) + " Гц")
                        .monospacedDigit().foregroundStyle(Theme.accentA)
                }
                Slider(value: Binding(
                    get: { logSliderValue(eq.frequencies[selected], band: selected) },
                    set: { eq.setFrequency(selected, value: frequency(fromLogSlider: $0, band: selected)) }
                ), in: 0...1).tint(Theme.accentA)
                let range = eq.frequencyRange(for: selected)
                HStack {
                    Text(frequencyLabel(range.lowerBound) + " Гц")
                    Spacer()
                    Text(frequencyLabel(range.upperBound) + " Гц")
                }
                .font(.caption2).foregroundStyle(.tertiary)
            }
            VStack(alignment: .leading, spacing: 6) {
                HStack {
                    Text("Добротность Q · ширина полосы")
                    Spacer()
                    Text(String(format: "%.2f", eq.qValues[selected]))
                        .monospacedDigit().foregroundStyle(Theme.accentA)
                }
                Slider(value: Binding(
                    get: { Double(eq.qValues[selected]) },
                    set: { eq.setQ(selected, value: Float($0)) }
                ), in: Double(EqualizerModel.minQ)...Double(EqualizerModel.maxQ))
                    .tint(Theme.accentB)
                HStack { Text("Широкая"); Spacer(); Text("Узкая") }
                    .font(.caption2).foregroundStyle(.tertiary)
            }
        }
        .font(.subheadline.weight(.medium))
        .padding(14)
        .background(Color.white.opacity(0.06), in: RoundedRectangle(cornerRadius: 18, style: .continuous))
    }

    private func roundButton(_ symbol: String, action: @escaping () -> Void) -> some View {
        Button(action: action) {
            Image(systemName: symbol).font(.headline).foregroundStyle(Color.white)
                .frame(width: 44, height: 44)
                .background(Color.white.opacity(0.12), in: Circle())
        }
    }

    

    private var presetsSection: some View {
        VStack(alignment: .leading, spacing: 12) {
            HStack {
                Text("Пресеты").font(.headline)
                Spacer()
                Button { eq.apply(preset: "Плоский"); Theme.haptic() } label: {
                    Label("Сброс", systemImage: "arrow.counterclockwise")
                }
                .font(.subheadline).foregroundStyle(Theme.accentA)
            }

            Button {
                presetName = ""
                showSave = true
                Theme.haptic(.soft)
            } label: {
                HStack(spacing: 9) {
                    Image(systemName: "plus.circle.fill")
                        .font(.system(size: 17, weight: .semibold))
                    Text("Сохранить текущий пресет")
                        .font(.subheadline.weight(.bold))
                    Spacer()
                    Image(systemName: "chevron.right")
                        .font(.caption.weight(.bold))
                        .opacity(0.8)
                }
                .foregroundStyle(.white)
                .padding(.horizontal, 16)
                .frame(maxWidth: .infinity, minHeight: 48)
                .background(Theme.accentGradient, in: RoundedRectangle(cornerRadius: 15, style: .continuous))
                .overlay(RoundedRectangle(cornerRadius: 15, style: .continuous)
                    .stroke(Color.white.opacity(0.22), lineWidth: 0.8))
                .shadow(color: Theme.accentA.opacity(0.22), radius: 10, y: 4)
            }
            .buttonStyle(.plain)
            .accessibilityHint("Сохранить текущие настройки частот, усиления и добротности как отдельный пресет")

            ScrollView(.horizontal, showsIndicators: false) {
                HStack(spacing: 8) {
                    ForEach(eq.allPresets) { preset in
                        Button { eq.apply(preset: preset.name); Theme.haptic() } label: {
                            Text(preset.name)
                                .font(.subheadline.weight(.semibold))
                                .foregroundStyle(Color.white)
                                .padding(.vertical, 9).padding(.horizontal, 14)
                                .background(Capsule().fill(eq.presetName == preset.name
                                                           ? AnyShapeStyle(Theme.accentGradient)
                                                           : AnyShapeStyle(Color.white.opacity(0.12))))
                        }
                        .contextMenu {
                            if eq.isUserPreset(preset.name) {
                                Button("Удалить пресет", systemImage: "trash", role: .destructive) {
                                    eq.deleteUserPreset(preset.name)
                                }
                            }
                        }
                    }
                }
            }
            if !player.fxAvailable {
                Text("Для текущего трека эквалайзер и спектр недоступны (поток HLS).")
                    .font(.caption).foregroundStyle(.orange)
            }
        }
    }
}
