import AppKit
import MediaPlayer

typealias MediaPress = @convention(c) (Int32, UInt32) -> Void

private var targets: [(MPRemoteCommand, Any)] = []

@_cdecl("girabrani_media_commands")
func mediaCommands(_ press: MediaPress?) {
    DispatchQueue.main.async {
        for (command, token) in targets {
            command.removeTarget(token)
        }
        targets.removeAll()
        guard let press else {
            let player = MPNowPlayingInfoCenter.default()
            player.playbackState = .stopped
            player.nowPlayingInfo = nil
            return
        }
        let commands = MPRemoteCommandCenter.shared()
        let buttons: [(MPRemoteCommand, Int32)] = [
            (commands.playCommand, 0), (commands.pauseCommand, 1),
            (commands.togglePlayPauseCommand, 2), (commands.nextTrackCommand, 3),
            (commands.previousTrackCommand, 4), (commands.stopCommand, 1)
        ]
        for (command, code) in buttons {
            command.isEnabled = true
            let token = command.addTarget { _ in
                press(code, 0)
                return .success
            }
            targets.append((command, token))
        }
        let seek = commands.changePlaybackPositionCommand
        seek.isEnabled = true
        let token = seek.addTarget { event in
            guard let change = event as? MPChangePlaybackPositionCommandEvent,
                  let ms = UInt32(exactly: (change.positionTime * 1000).rounded())
            else { return .commandFailed }
            press(5, ms)
            return .success
        }
        targets.append((seek, token))
    }
}

@_cdecl("girabrani_media_song")
func mediaSong(_ title: UnsafePointer<CChar>, _ artist: UnsafePointer<CChar>,
               _ album: UnsafePointer<CChar>, _ duration: UInt32,
               _ png: UnsafePointer<UInt8>, _ count: Int) {
    let name = String(cString: title)
    let credit = String(cString: artist)
    let record = String(cString: album)
    let data = Data(bytes: png, count: count)
    DispatchQueue.main.async {
        var info: [String: Any] = [
            MPMediaItemPropertyTitle: name,
            MPMediaItemPropertyArtist: credit,
            MPMediaItemPropertyAlbumTitle: record,
            MPMediaItemPropertyPlaybackDuration: Double(duration) / 1000
        ]
        if let image = NSImage(data: data) {
            info[MPMediaItemPropertyArtwork] = MPMediaItemArtwork(boundsSize: image.size) { _ in image }
        }
        MPNowPlayingInfoCenter.default().nowPlayingInfo = info
    }
}

@_cdecl("girabrani_media_progress")
func mediaProgress(_ seconds: Double, _ rate: Double) {
    DispatchQueue.main.async {
        let player = MPNowPlayingInfoCenter.default()
        guard var info = player.nowPlayingInfo else { return }
        info[MPNowPlayingInfoPropertyElapsedPlaybackTime] = seconds
        info[MPNowPlayingInfoPropertyPlaybackRate] = rate
        player.nowPlayingInfo = info
        player.playbackState = rate > 0 ? .playing : .paused
    }
}
