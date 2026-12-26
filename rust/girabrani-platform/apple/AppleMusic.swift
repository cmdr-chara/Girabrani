import Foundation
#if canImport(MusicKit)
import MusicKit
#endif

@_cdecl("girabrani_apple_music_available")
func appleMusicAvailable() -> Bool {
    #if canImport(MusicKit)
    guard #available(macOS 12, iOS 15, *),
          let identifier = Bundle.main.bundleIdentifier, !identifier.isEmpty,
          let purpose = Bundle.main.infoDictionary?["NSAppleMusicUsageDescription"] as? String
    else { return false }
    return !purpose.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty
    #else
    return false
    #endif
}

// Only the task writes tokens. The worker reads them only after a successful wait.
private final class MusicReply: @unchecked Sendable {
    let ready = DispatchSemaphore(value: 0)
    var tokens: (String, String)?
}

@_cdecl("girabrani_apple_music_authorize")
func authorizeAppleMusic(
    _ context: UnsafeMutableRawPointer,
    _ receive: @convention(c) (
        UnsafeMutableRawPointer, UnsafePointer<CChar>, UnsafePointer<CChar>
    ) -> Void
) {
    #if canImport(MusicKit)
    guard #available(macOS 12, iOS 15, *), !Thread.isMainThread,
          appleMusicAvailable() else { return }
    let reply = MusicReply()
    let request = Task { @MainActor in
        defer { reply.ready.signal() }
        guard !Task.isCancelled, await MusicAuthorization.request() == .authorized,
              !Task.isCancelled else { return }
        let provider = MusicDataRequest.tokenProvider
        guard let developer = try? await provider.developerToken(options: []),
              !developer.isEmpty, !Task.isCancelled,
              let user = try? await provider.userToken(for: developer, options: []),
              !user.isEmpty, !Task.isCancelled else { return }
        reply.tokens = (developer, user)
    }

    // A system prompt may outlive this call. The task never captures Rust pointers.
    guard reply.ready.wait(timeout: .now() + .seconds(90)) == .success else {
        request.cancel()
        return
    }
    guard let (developer, user) = reply.tokens else { return }
    developer.withCString { developerPtr in
        user.withCString { userPtr in
            receive(context, developerPtr, userPtr)
        }
    }
    #endif
}
