import AVFoundation
import UIKit
import UniformTypeIdentifiers

typealias FolderResult = @convention(c) (Int32, UnsafePointer<CChar>?, Bool) -> Void

@_cdecl("girabrani_choose_folder")
func chooseFolder(_ id: Int32, _ result: @escaping FolderResult) {
    DispatchQueue.main.async {
        let scene = UIApplication.shared.connectedScenes.compactMap { $0 as? UIWindowScene }
            .first { $0.activationState == .foregroundActive }
        guard let host = scene?.windows.first(where: { $0.isKeyWindow })?.rootViewController,
              host.presentedViewController == nil else {
            result(id, nil, true)
            return
        }
        let picker = UIDocumentPickerViewController(forOpeningContentTypes: [.folder])
        FolderPicker.shared.result = { path, failed in result(id, path, failed) }
        picker.delegate = FolderPicker.shared
        host.present(picker, animated: true)
    }
}

private final class FolderPicker: NSObject, UIDocumentPickerDelegate {
    static let shared = FolderPicker()
    var result: ((UnsafePointer<CChar>?, Bool) -> Void)?

    func documentPickerWasCancelled(_ controller: UIDocumentPickerViewController) {
        result?(nil, false)
        result = nil
    }

    func documentPicker(_ controller: UIDocumentPickerViewController, didPickDocumentsAt urls: [URL]) {
        guard let callback = result else { return }
        result = nil
        DispatchQueue.global(qos: .userInitiated).async {
            guard let folder = urls.first, folder.startAccessingSecurityScopedResource() else {
                callback(nil, true)
                return
            }
            defer { folder.stopAccessingSecurityScopedResource() }
            folder.path.withCString { callback($0, false) }
        }
    }
}

typealias Report = @convention(c) (Int32, Int32, UInt32, Bool) -> Void
typealias FilterPCM = @convention(c) (UnsafeMutablePointer<UInt8>, Int, UInt32, Int32, Bool) -> Void

@_cdecl("girabrani_filters")
func girabraniFilters(_ filter: FilterPCM?) {
    DispatchQueue.main.async {
        AlbumPlayer.shared.setFilters(filter)
    }
}

@_cdecl("girabrani_request")
func girabraniRequest(_ index: Int32, _ path: UnsafePointer<CChar>?, _ play: Bool, _ seekMs: Int32, _ report: @escaping Report) {
    let local = path.map { URL(fileURLWithPath: String(cString: $0)) }
    DispatchQueue.main.async {
        AlbumPlayer.shared.request(index, local, play, seekMs, report)
    }
}

@_cdecl("girabrani_sleep_timer")
func girabraniSleepTimer(_ seconds: UInt32) {
    DispatchQueue.main.async {
        AlbumPlayer.shared.setSleepTimer(seconds)
    }
}

@_cdecl("girabrani_tempo")
func girabraniTempo(_ percent: UInt32) {
    DispatchQueue.main.async {
        AlbumPlayer.shared.speed = Float(min(200, max(50, percent))) / 100
    }
}

// AVAudioPlayer has no processing tap. Decode into bounded blocks and keep
// the rendered file alive until the player has released it.
private final class FilteredFile {
    let url = FileManager.default.temporaryDirectory.appendingPathComponent("girabrani-\(UUID()).caf")

    deinit { try? FileManager.default.removeItem(at: url) }

    func render(_ source: URL, track: Int32, filter: FilterPCM, cancelled: () -> Bool) throws {
        let input = try AVAudioFile(forReading: source, commonFormat: .pcmFormatInt16, interleaved: true)
        let rate = input.processingFormat.sampleRate
        let channels = input.processingFormat.channelCount
        guard channels == 1 || channels == 2, (1...768000).contains(rate),
              let format = AVAudioFormat(commonFormat: .pcmFormatInt16, sampleRate: rate, channels: 2, interleaved: true),
              let buffer = AVAudioPCMBuffer(pcmFormat: input.processingFormat, frameCapacity: 16384),
              let stereo = AVAudioPCMBuffer(pcmFormat: format, frameCapacity: buffer.frameCapacity)
        else { throw CocoaError(.fileReadCorruptFile) }
        let output = try AVAudioFile(forWriting: url, settings: format.settings, commonFormat: .pcmFormatInt16, interleaved: true)
        var first = true
        // A further read at EOF can throw even after all frames were decoded.
        while !cancelled() && input.framePosition < input.length {
            try input.read(into: buffer)
            let frames = Int(buffer.frameLength)
            if frames == 0 { break }
            let block = channels == 2 ? buffer : stereo
            if channels == 1 {
                stereo.frameLength = buffer.frameLength
                let mono = buffer.int16ChannelData![0]
                let pair = stereo.int16ChannelData![0]
                for i in 0..<frames {
                    pair[i * 2] = mono[i]
                    pair[i * 2 + 1] = mono[i]
                }
            }
            let samples = block.mutableAudioBufferList.pointee.mBuffers.mData!
            filter(samples.assumingMemoryBound(to: UInt8.self), frames * 4, UInt32(rate), track, first)
            first = false
            try output.write(from: block)
        }
        if cancelled() || first { throw CocoaError(.userCancelled) }
    }
}

private final class AlbumPlayer: NSObject, AVAudioPlayerDelegate {
    static let shared = AlbumPlayer()

    private enum Event: Int32 {
        case paused = 0, playing, failed, ended, buffering
    }

    private var player: AVAudioPlayer?
    private let processing = DispatchQueue(label: "girabrani.study.filters", qos: .userInitiated)
    private var localFile: URL?
    private var rendered: FilteredFile?
    private var filter: FilterPCM?
    private var preparation: DispatchWorkItem?
    private var revision = 0
    private var requestedPlay = false
    private var requestedPosition: TimeInterval = 0
    var speed: Float = 1 {
        didSet { player?.rate = speed }
    }
    private var index: Int32?
    private var report: Report?
    private var sleepTimer: Timer?

    func setSleepTimer(_ seconds: UInt32) {
        sleepTimer?.invalidate()
        sleepTimer = nil
        guard seconds > 0 else { return }
        sleepTimer = Timer.scheduledTimer(withTimeInterval: Double(seconds), repeats: false) { [weak self] _ in
            self?.sleepTimer = nil
            if self?.requestedPlay == true { self?.pause() }
        }
    }

    private override init() {
        super.init()
        NotificationCenter.default.addObserver(
            self, selector: #selector(interruption),
            name: AVAudioSession.interruptionNotification, object: AVAudioSession.sharedInstance()
        )
    }

    func request(_ track: Int32, _ local: URL?, _ play: Bool, _ seekMs: Int32, _ callback: @escaping Report) {
        report = callback
        if track != index || localFile != local {
            cancelPreparation()
            player?.stop()
            player = nil
            rendered = nil
            localFile = local
            requestedPosition = 0
            index = track
        }
        requestedPlay = play
        if seekMs >= 0 {
            requestedPosition = Double(seekMs) / 1000.0
            player?.currentTime = requestedPosition
        }
        if player == nil && play {
            if preparation == nil { prepare(track) }
            send(.buffering)
            return
        }
        applyPlayback()
    }

    func setFilters(_ newFilter: FilterPCM?) {
        filter = newFilter
        if let index, player != nil || preparation != nil {
            prepare(index)
        }
    }

    private func cancelPreparation() {
        revision += 1
        preparation?.cancel()
        preparation = nil
    }

    // Keep playing until the replacement is ready.
    private func prepare(_ track: Int32) {
        cancelPreparation()
        let generation = revision
        weak var job: DispatchWorkItem?
        let work = DispatchWorkItem { [weak self, filter, localFile] in
            let prepared: AVAudioPlayer?
            let copy = filter.map { _ in FilteredFile() }
            do {
                guard let file = localFile else {
                    throw CocoaError(.fileNoSuchFile)
                }
                if let filter, let copy {
                    try copy.render(file, track: track, filter: filter) { job?.isCancelled != false }
                }
                prepared = try AVAudioPlayer(contentsOf: copy?.url ?? file)
            } catch {
                prepared = nil
            }
            DispatchQueue.main.async {
                guard let self, self.revision == generation else { return }
                self.preparation = nil
                guard let prepared else { self.fail(); return }
                let position = self.player?.currentTime ?? self.requestedPosition
                self.requestedPosition = position
                self.player?.stop()
                self.player = prepared
                self.rendered = copy
                prepared.enableRate = true
                prepared.rate = self.speed
                prepared.delegate = self
                prepared.currentTime = position
                self.applyPlayback()
            }
        }
        job = work
        preparation = work
        processing.async(execute: work)
    }

    private func applyPlayback() {
        do {
            guard requestedPlay else {
                pause()
                return
            }
            let session = AVAudioSession.sharedInstance()
            try session.setCategory(.playback)
            try session.setActive(true)
            requestedPosition = player?.currentTime ?? requestedPosition
            guard player?.play() == true else {
                fail()
                return
            }
            send(.playing)
        } catch {
            fail()
        }
    }

    private func send(_ event: Event) {
        if let index {
            let ms = max(0, player?.currentTime ?? requestedPosition) * 1000
            report?(index, event.rawValue, UInt32(min(ms, Double(UInt32.max))), localFile != nil)
        }
    }

    private func pause() {
        requestedPlay = false
        player?.pause()
        requestedPosition = player?.currentTime ?? requestedPosition
        try? AVAudioSession.sharedInstance().setActive(false, options: .notifyOthersOnDeactivation)
        send(.paused)
    }

    private func fail() {
        cancelPreparation()
        requestedPlay = false
        if let player, player.currentTime > 0 {
            requestedPosition = player.currentTime
        }
        player?.stop()
        player = nil
        rendered = nil
        try? AVAudioSession.sharedInstance().setActive(false, options: .notifyOthersOnDeactivation)
        send(.failed)
    }

    @objc private func interruption(_ notification: Notification) {
        if let type = notification.userInfo?[AVAudioSessionInterruptionTypeKey] as? UInt,
           type == AVAudioSession.InterruptionType.began.rawValue {
            requestedPlay = false
            player?.pause()
            send(.paused)
        }
    }

    func audioPlayerDidFinishPlaying(_ finished: AVAudioPlayer, successfully flag: Bool) {
        guard finished === player else { return }
        cancelPreparation()
        requestedPlay = false
        requestedPosition = 0
        player = nil
        rendered = nil
        if flag {
            send(.ended)
        } else {
            fail()
        }
    }

    func audioPlayerDecodeErrorDidOccur(_ source: AVAudioPlayer, error: Error?) {
        if source === player { fail() }
    }
}
