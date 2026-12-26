import Foundation
import Combine

/// Observes the operating system's thermal pressure and bounds decorative UI
/// refresh work without changing audio rendering, playback timing, or features.
@MainActor
final class ThermalPerformancePolicy: ObservableObject {
    @Published private(set) var thermalState = ProcessInfo.processInfo.thermalState

    private var observer: NSObjectProtocol?

    init() {
        observer = NotificationCenter.default.addObserver(
            forName: ProcessInfo.thermalStateDidChangeNotification,
            object: nil,
            queue: .main
        ) { [weak self] _ in
            Task { @MainActor [weak self] in
                self?.thermalState = ProcessInfo.processInfo.thermalState
            }
        }
    }

    deinit {
        if let observer {
            NotificationCenter.default.removeObserver(observer)
        }
    }

    /// Keep continuous UI motion at a stable 60 Hz on healthy devices.
    /// Thermal pressure gradually reduces decorative refresh work, never audio.
    var seekBarInterval: TimeInterval {
        switch thermalState {
        case .critical: 1.0 / 20.0
        case .serious: 1.0 / 30.0
        case .fair: 1.0 / 45.0
        default: 1.0 / 60.0
        }
    }

    /// Visual interpolation is cheap; FFT input is deliberately sampled less often.
    var spectrumInterval: TimeInterval {
        switch thermalState {
        case .critical: 1.0 / 20.0
        case .serious: 1.0 / 30.0
        case .fair: 1.0 / 45.0
        default: 1.0 / 60.0
        }
    }

    var coverInterval: TimeInterval {
        switch thermalState {
        case .critical: 1.0 / 20.0
        case .serious: 1.0 / 30.0
        case .fair: 1.0 / 45.0
        default: 1.0 / 60.0
        }
    }

    var titleInterval: TimeInterval {
        switch thermalState {
        case .critical: 1.0 / 20.0
        case .serious: 1.0 / 30.0
        case .fair: 1.0 / 45.0
        default: 1.0 / 60.0
        }
    }

    var isConstrained: Bool {
        thermalState == .serious || thermalState == .critical
    }
}
