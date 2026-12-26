import XCTest

/// End-to-end performance measurements against the actual app process.
/// These run on the iOS Simulator; they are regression signals, not device thermals.
final class IOSPerformanceUITests: XCTestCase {
    private func makeApp() -> XCUIApplication {
        let app = XCUIApplication()
        app.launchArguments += ["-AppleLanguages", "(ru)", "-AppleLocale", "ru_RU"]
        return app
    }

    func testColdLaunchCPUAndMemory() {
        let app = makeApp()
        let metrics: [XCTMetric] = [
            XCTApplicationLaunchMetric(),
            XCTCPUMetric(),
            XCTMemoryMetric()
        ]
        let options = XCTMeasureOptions()
        options.iterationCount = 5

        measure(metrics: metrics, options: options) {
            app.launch()
            XCTAssertTrue(app.wait(for: .runningForeground, timeout: 15))
            app.terminate()
        }
    }

    func testSustainedIdleCPUAndMemory() {
        let app = makeApp()
        app.launch()
        XCTAssertTrue(app.wait(for: .runningForeground, timeout: 15))

        let metrics: [XCTMetric] = [
            XCTCPUMetric(),
            XCTMemoryMetric(),
            XCTClockMetric()
        ]
        let options = XCTMeasureOptions()
        options.iterationCount = 3

        measure(metrics: metrics, options: options) {
            // A sustained foreground idle window catches runaway SwiftUI timelines,
            // polling loops, repeated decoding, and unbounded memory growth.
            Thread.sleep(forTimeInterval: 20)
        }
        app.terminate()
    }

    func testSettingsScrollingCPUAndMemory() {
        let app = makeApp()
        app.launch()
        XCTAssertTrue(app.wait(for: .runningForeground, timeout: 15))

        let settingsButton = app.buttons["Настройки"]
        XCTAssertTrue(settingsButton.waitForExistence(timeout: 10))
        settingsButton.tap()

        let settingsScroll = app.scrollViews["settings.scroll"]
        XCTAssertTrue(settingsScroll.waitForExistence(timeout: 10))

        let metrics: [XCTMetric] = [
            XCTCPUMetric(),
            XCTMemoryMetric(),
            XCTClockMetric()
        ]
        let options = XCTMeasureOptions()
        options.iterationCount = 2

        measure(metrics: metrics, options: options) {
            settingsScroll.swipeUp()
            settingsScroll.swipeUp()
            settingsScroll.swipeDown()
            settingsScroll.swipeDown()
        }
        app.terminate()
    }

    func testRepeatedForegroundBackgroundTransitions() {
        let app = makeApp()
        let metrics: [XCTMetric] = [
            XCTCPUMetric(),
            XCTMemoryMetric(),
            XCTClockMetric()
        ]
        let options = XCTMeasureOptions()
        options.iterationCount = 3

        measure(metrics: metrics, options: options) {
            app.launch()
            XCTAssertTrue(app.wait(for: .runningForeground, timeout: 15))
            XCUIDevice.shared.press(.home)
            app.activate()
            XCTAssertTrue(app.wait(for: .runningForeground, timeout: 10))
            app.terminate()
        }
    }
}
