import Foundation
import AVFoundation
import MediaToolbox
import AudioToolbox




@MainActor
protocol PlaybackBackend: AnyObject {
    var onEnded: (() -> Void)? { get set }
    var onFailed: ((String) -> Void)? { get set }
    var isPlaying: Bool { get }
    var currentTime: Double { get }
    var duration: Double { get }
    var rate: Float { get set }
    var volume: Float { get set }
    func play()
    func pause()
    func seek(to seconds: Double)
    func stop()
}

@MainActor
final class EngineBackend: PlaybackBackend {
    var onEnded: (() -> Void)?
    var onFailed: ((String) -> Void)?
    private(set) var isPlaying = false
    private(set) var duration: Double = 0
    
    var rate: Float = 1 { didSet { timePitch.rate = rate } }
    var volume: Float = 1 { didSet { engine.mainMixerNode.outputVolume = min(1, max(0, volume)) } }

    private let engine = AVAudioEngine()
    private let node = AVAudioPlayerNode()
    private let timePitch = AVAudioUnitTimePitch()
    private let eq: EqualizerModel
    private let spectrum: SpectrumModel
    private let analyzer = SpectrumAnalyzer(bars: SpectrumModel.barCount)
    private var spectrumTapInstalled = false
    private var file: AVAudioFile?
    private var connectedFormat: AVAudioFormat?
    private var startFrame: AVAudioFramePosition = 0
    private var generation = 0
    private var lastTime: Double = 0

    init(eq: EqualizerModel, spectrum: SpectrumModel) {
        self.eq = eq
        self.spectrum = spectrum
        engine.attach(node)
        engine.attach(timePitch)
        // A larger overlap gives AVAudioUnitTimePitch more context for transients
        // and reduces grain/phase artifacts at slow playback rates.
        timePitch.overlap = 16
        timePitch.pitch = 0
        engine.attach(eq.unit)
        NotificationCenter.default.addObserver(forName: .AVAudioEngineConfigurationChange,
                                               object: engine, queue: .main) { [weak self] _ in
            self?.recoverFromConfigChange()
        }
    }

    var currentTime: Double {
        guard isPlaying, let nodeTime = node.lastRenderTime,
              let playerTime = node.playerTime(forNodeTime: nodeTime) else { return lastTime }
        let t = Double(startFrame + playerTime.sampleTime) / playerTime.sampleRate
        lastTime = min(max(t, 0), max(duration, 0))
        return lastTime
    }

    func load(url: URL) throws {
        generation += 1
        engine.pause()
        removeSpectrumTap()
        node.stop()
        isPlaying = false
        let f = try AVAudioFile(forReading: url)
        file = f
        duration = Double(f.length) / f.processingFormat.sampleRate
        startFrame = 0
        lastTime = 0
        try prepareGraph(for: f.processingFormat)
        schedule(from: 0)
    }

    func play() {
        guard file != nil else { return }
        installSpectrumTap()
        if !engine.isRunning { try? engine.start() }
        node.play()
        isPlaying = true
    }

    func pause() {
        lastTime = currentTime
        node.pause()
        engine.pause()
        removeSpectrumTap()
        isPlaying = false
    }

    func seek(to seconds: Double) {
        guard let f = file else { return }
        let wasPlaying = isPlaying
        generation += 1
        node.stop()
        let target = min(max(seconds, 0), max(duration - 0.05, 0))
        startFrame = AVAudioFramePosition(target * f.processingFormat.sampleRate)
        lastTime = target
        schedule(from: startFrame)
        if wasPlaying {
            installSpectrumTap()
            if !engine.isRunning { try? engine.start() }
            node.play()
        }
    }

    func stop() {
        generation += 1
        node.stop()
        engine.pause()
        removeSpectrumTap()
        isPlaying = false
        lastTime = 0
    }

    

    private func prepareGraph(for format: AVAudioFormat) throws {
        let same = connectedFormat.map {
            $0.sampleRate == format.sampleRate && $0.channelCount == format.channelCount
        } ?? false
        guard !same else { return }
        engine.pause()
        removeSpectrumTap()
        engine.stop()
        engine.connect(node, to: timePitch, format: format)
        engine.connect(timePitch, to: eq.unit, format: format)
        engine.connect(eq.unit, to: engine.mainMixerNode, format: format)
        engine.prepare()
        connectedFormat = format
    }

    private func installSpectrumTap() {
        guard !spectrumTapInstalled else { return }
        let analyzer = self.analyzer
        let sink = self.spectrum
        engine.mainMixerNode.installTap(onBus: 0, bufferSize: 512, format: nil) { buffer, _ in
            guard let bars = analyzer.analyze(buffer) else { return }
            sink.enqueue(bars)
        }
        spectrumTapInstalled = true
    }

    private func removeSpectrumTap() {
        guard spectrumTapInstalled else { return }
        engine.mainMixerNode.removeTap(onBus: 0)
        spectrumTapInstalled = false
    }

    private func schedule(from frame: AVAudioFramePosition) {
        guard let f = file else { return }
        let remaining = f.length - frame
        guard remaining > 0 else { return }
        let gen = generation
        node.scheduleSegment(f, startingFrame: frame, frameCount: AVAudioFrameCount(remaining),
                             at: nil, completionCallbackType: .dataPlayedBack) { [weak self] _ in
            DispatchQueue.main.async {
                guard let self, self.generation == gen else { return }
                self.isPlaying = false
                self.engine.pause()
                self.removeSpectrumTap()
                self.onEnded?()
            }
        }
    }

    
    private func recoverFromConfigChange() {
        guard let f = file else { return }
        let wasPlaying = isPlaying
        let t = currentTime
        generation += 1
        engine.pause()
        removeSpectrumTap()
        node.stop()
        connectedFormat = nil
        try? prepareGraph(for: f.processingFormat)
        startFrame = AVAudioFramePosition(t * f.processingFormat.sampleRate)
        schedule(from: startFrame)
        if wasPlaying {
            installSpectrumTap()
            if !engine.isRunning { try? engine.start() }
            node.play()
        }
    }
}


private final class StreamSpectrumTapContext {
    private let analyzer = SpectrumAnalyzer(bars: SpectrumModel.barCount)
    private weak var spectrum: SpectrumModel?
    private var format: AVAudioFormat?
    private var pcmBuffer: AVAudioPCMBuffer?
    private var bufferCapacities: [UInt32] = []
    private let analysisChunkFrames: AVAudioFrameCount = 512
    private var accumulatedFrames = 0

    init(spectrum: SpectrumModel) {
        self.spectrum = spectrum
    }

    func prepare(_ description: UnsafePointer<AudioStreamBasicDescription>) {
        guard let format = AVAudioFormat(streamDescription: description),
              let buffer = AVAudioPCMBuffer(pcmFormat: format, frameCapacity: analysisChunkFrames) else {
            self.format = nil
            pcmBuffer = nil
            bufferCapacities = []
            accumulatedFrames = 0
            return
        }

        buffer.frameLength = analysisChunkFrames
        self.format = format
        pcmBuffer = buffer
        accumulatedFrames = 0
        bufferCapacities = UnsafeMutableAudioBufferListPointer(buffer.mutableAudioBufferList)
            .map(\.mDataByteSize)
    }

    func unprepare() {
        format = nil
        pcmBuffer = nil
        bufferCapacities = []
        accumulatedFrames = 0
    }

    func consume(_ sourceList: UnsafeMutablePointer<AudioBufferList>, frameCount: CMItemCount) {
        guard frameCount > 0, let pcm = pcmBuffer else { return }
        let source = UnsafeMutableAudioBufferListPointer(sourceList)
        let destination = UnsafeMutableAudioBufferListPointer(pcm.mutableAudioBufferList)
        guard source.count == destination.count,
              source.count == bufferCapacities.count else { return }

        let totalFrames = Int(frameCount)
        let chunkFrames = Int(analysisChunkFrames)
        var sourceOffset = 0

        while sourceOffset < totalFrames {
            let count = min(chunkFrames - accumulatedFrames, totalFrames - sourceOffset)
            var validChunk = true

            for index in 0..<source.count {
                guard let sourceData = source[index].mData,
                      let destinationData = destination[index].mData else {
                    validChunk = false
                    break
                }
                let bytesPerFrame = Int(source[index].mDataByteSize) / totalFrames
                let sourceByteOffset = sourceOffset * bytesPerFrame
                let destinationByteOffset = accumulatedFrames * bytesPerFrame
                let byteCount = count * bytesPerFrame
                guard bytesPerFrame > 0,
                      sourceByteOffset + byteCount <= Int(source[index].mDataByteSize),
                      destinationByteOffset + byteCount <= Int(bufferCapacities[index]) else {
                    validChunk = false
                    break
                }
                memcpy(destinationData.advanced(by: destinationByteOffset),
                       sourceData.advanced(by: sourceByteOffset), byteCount)
                destination[index].mDataByteSize = UInt32(destinationByteOffset + byteCount)
            }

            guard validChunk else {
                accumulatedFrames = 0
                for index in 0..<destination.count {
                    destination[index].mDataByteSize = bufferCapacities[index]
                }
                return
            }

            accumulatedFrames += count
            sourceOffset += count
            guard accumulatedFrames == chunkFrames else { continue }

            pcm.frameLength = analysisChunkFrames
            if let values = analyzer.analyze(pcm) {
                spectrum?.enqueue(values)
            }
            accumulatedFrames = 0
            for index in 0..<destination.count {
                destination[index].mDataByteSize = bufferCapacities[index]
            }
        }
    }
}

private func streamTapContext(for tap: MTAudioProcessingTap) -> StreamSpectrumTapContext {
    Unmanaged<StreamSpectrumTapContext>
        .fromOpaque(MTAudioProcessingTapGetStorage(tap))
        .takeUnretainedValue()
}

private let streamTapInitCallback: MTAudioProcessingTapInitCallback = { _, clientInfo, storageOut in
    storageOut.pointee = clientInfo
}

private let streamTapFinalizeCallback: MTAudioProcessingTapFinalizeCallback = { tap in
    Unmanaged<StreamSpectrumTapContext>
        .fromOpaque(MTAudioProcessingTapGetStorage(tap))
        .release()
}

private let streamTapPrepareCallback: MTAudioProcessingTapPrepareCallback = { tap, _, processingFormat in
    streamTapContext(for: tap).prepare(processingFormat)
}

private let streamTapUnprepareCallback: MTAudioProcessingTapUnprepareCallback = { tap in
    streamTapContext(for: tap).unprepare()
}

private let streamTapProcessCallback: MTAudioProcessingTapProcessCallback = {
    tap, requestedFrames, _, bufferList, framesOut, flagsOut in
    let status = MTAudioProcessingTapGetSourceAudio(
        tap, requestedFrames, bufferList, flagsOut, nil, framesOut
    )
    guard status == noErr else { return }
    streamTapContext(for: tap).consume(bufferList, frameCount: framesOut.pointee)
}

private enum StreamSpectrumTap {
    static func make(spectrum: SpectrumModel) -> MTAudioProcessingTap? {
        let retainedContext = Unmanaged.passRetained(StreamSpectrumTapContext(spectrum: spectrum))
        var callbacks = MTAudioProcessingTapCallbacks(
            version: kMTAudioProcessingTapCallbacksVersion_0,
            clientInfo: retainedContext.toOpaque(),
            init: streamTapInitCallback,
            finalize: streamTapFinalizeCallback,
            prepare: streamTapPrepareCallback,
            unprepare: streamTapUnprepareCallback,
            process: streamTapProcessCallback
        )

        var tap: MTAudioProcessingTap?
        let status = MTAudioProcessingTapCreate(
            kCFAllocatorDefault,
            &callbacks,
            kMTAudioProcessingTapCreationFlag_PostEffects,
            &tap
        )
        guard status == noErr, let tap else {
            retainedContext.release()
            return nil
        }
        return tap
    }
}

@MainActor
final class StreamBackend: PlaybackBackend {
    var onEnded: (() -> Void)?
    var onFailed: ((String) -> Void)?
    private(set) var duration: Double = 0
    var rate: Float = 1 {
        didSet {
            player.defaultRate = rate
            if player.timeControlStatus != .paused { player.rate = rate }
        }
    }

    private let player = AVPlayer()
    var volume: Float = 1 { didSet { player.volume = min(1, max(0, volume)) } }
    private var endObserver: NSObjectProtocol?
    private var statusObserver: NSKeyValueObservation?
    private var spectrumMix: AVAudioMix?
    private var tapSetupTask: Task<Void, Never>?
    private var wantsPlayback = false

    var isPlaying: Bool { wantsPlayback && player.timeControlStatus == .playing }

    var currentTime: Double {
        let t = player.currentTime().seconds
        return t.isFinite ? t : 0
    }

    @MainActor
    func load(url: URL, headers: [String: String]) {
        tapSetupTask?.cancel()
        tapSetupTask = nil
        wantsPlayback = false
        spectrumMix = nil
        player.pause()
        player.replaceCurrentItem(with: nil)

        let asset = AVURLAsset(url: url, options: ["AVURLAssetHTTPHeaderFieldsKey": headers])
        let item = AVPlayerItem(asset: asset)
        // Streaming sources need the same pitch-preserving path as local files.
        // Spectral processing is slower than time-domain but cleaner for music.
        item.audioTimePitchAlgorithm = .spectral
        duration = 0
        if let o = endObserver { NotificationCenter.default.removeObserver(o) }
        endObserver = NotificationCenter.default.addObserver(
            forName: .AVPlayerItemDidPlayToEndTime,
            object: item,
            queue: .main
        ) { [weak self] _ in
            Task { @MainActor in
                self?.onEnded?()
            }
        }
        statusObserver = item.observe(\.status, options: [.new]) { [weak self] item, _ in
            let status = item.status
            let message = item.error?.localizedDescription ?? "ошибка воспроизведения"
            let seconds = item.duration.seconds
            Task { @MainActor in
                if status == .readyToPlay, seconds.isFinite, seconds > 0 {
                    self?.duration = seconds
                }
                if status == .failed {
                    self?.onFailed?(message)
                }
            }
        }

        if #available(iOS 27.0, *) {
            
            spectrumMix = makeSpectrumMix(track: nil, useMixID: true)
            item.audioMix = spectrumMix
            player.replaceCurrentItem(with: item)
        } else {
            
            tapSetupTask = Task { @MainActor [weak self] in
                let tracks = try? await asset.loadTracks(withMediaType: .audio)
                guard !Task.isCancelled, let self else { return }
                if let audioTrack = tracks?.first {
                    self.spectrumMix = self.makeSpectrumMix(track: audioTrack, useMixID: false)
                    item.audioMix = self.spectrumMix
                }
                self.player.replaceCurrentItem(with: item)
                if self.wantsPlayback { self.player.play() }
                self.tapSetupTask = nil
            }
        }
    }

    @MainActor
    private func makeSpectrumMix(track: AVAssetTrack?, useMixID: Bool) -> AVAudioMix? {
        guard let tap = StreamSpectrumTap.make(spectrum: SpectrumModel.shared) else { return nil }
        let parameters = AVMutableAudioMixInputParameters(track: track)
        if useMixID {
            if #available(iOS 27.0, *) {
                parameters.trackID = 0
            } else {
                return nil
            }
        }
        parameters.audioTapProcessor = tap
        let mix = AVMutableAudioMix()
        mix.inputParameters = [parameters]
        return mix
    }
    func play() {
        wantsPlayback = true
        if player.currentItem != nil { player.play() }
    }

    func pause() {
        wantsPlayback = false
        player.pause()
    }

    func seek(to seconds: Double) {
        player.seek(to: CMTime(seconds: seconds, preferredTimescale: 600))
    }

    func stop() {
        wantsPlayback = false
        tapSetupTask?.cancel()
        tapSetupTask = nil
        player.pause()
        player.replaceCurrentItem(with: nil)
        spectrumMix = nil
    }
}
