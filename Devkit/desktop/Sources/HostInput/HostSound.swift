import CLoomHost
import PlatformServices

package final class HostSound: PlatformSound {
    private let start: (UInt32) -> Void
    package private(set) var id: UInt32 = 0
    package var volume: Float = 1 {
        didSet { loom_sound_volume(id, volume) }
    }

    package init(start: @escaping (UInt32) -> Void) {
        self.start = start
    }

    package func play() -> Bool {
        stop()
        id = loom_sound_open(volume)
        guard id != 0 else { return false }
        start(id)
        return true
    }

    @discardableResult
    package func stop() -> Bool {
        defer { id = 0 }
        loom_sound_stop(id)
        return id != 0
    }
}
