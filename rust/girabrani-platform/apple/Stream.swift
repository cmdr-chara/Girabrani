import WebKit
#if os(macOS)
import AppKit
#else
import UIKit
#endif

@MainActor
private final class StreamView: WKWebView, WKNavigationDelegate {
    private var loadingDocument = true

    init(html: String, autoplay: Bool) {
        let config = WKWebViewConfiguration()
        if autoplay { config.mediaTypesRequiringUserActionForPlayback = [] }
        #if os(iOS)
        config.allowsInlineMediaPlayback = true
        config.allowsPictureInPictureMediaPlayback = false
        #endif
        super.init(frame: .zero, configuration: config)
        navigationDelegate = self
        let identity = Bundle.main.bundleIdentifier ?? "dev.cmdrchara.girabrani"
        loadHTMLString(html, baseURL: URL(string: "https://\(identity.lowercased())/"))
    }

    required init?(coder: NSCoder) { nil }

    func webView(_ webView: WKWebView, decidePolicyFor action: WKNavigationAction,
                 decisionHandler: @escaping (WKNavigationActionPolicy) -> Void) {
        if action.targetFrame?.isMainFrame == true && loadingDocument {
            loadingDocument = false
            decisionHandler(.allow)
            return
        }
        if action.targetFrame?.isMainFrame == false {
            decisionHandler(.allow)
            return
        }
        decisionHandler(.cancel)
        if action.navigationType == .linkActivated, let url = action.request.url,
           url.scheme == "https" {
            #if os(macOS)
            NSWorkspace.shared.open(url)
            #else
            UIApplication.shared.open(url)
            #endif
        }
    }

    func stopPlayback() {
        if #available(macOS 12, *) {
            pauseAllMediaPlayback()
        }
        stopLoading()
        removeFromSuperview()
    }
}

#if os(macOS)
@MainActor
private final class StreamSheet: NSPanel {
    static weak var current: StreamSheet?

    @objc func finish() {
        (contentView?.subviews.first as? StreamView)?.stopPlayback()
        sheetParent?.endSheet(self)
    }

    override func cancelOperation(_ sender: Any?) { finish() }
}
#else
@MainActor
private final class StreamController: UIViewController {
    static weak var current: StreamController?

    override func loadView() {
        navigationItem.rightBarButtonItem = UIBarButtonItem(
            barButtonSystemItem: .done, target: self, action: #selector(finish))
        view = UIView()
        view.backgroundColor = .systemBackground
    }

    @objc func finish() {
        (view.subviews.first as? StreamView)?.stopPlayback()
        dismiss(animated: true)
    }

    override func viewDidDisappear(_ animated: Bool) {
        super.viewDidDisappear(animated)
        if navigationController?.isBeingDismissed == true {
            (view.subviews.first as? StreamView)?.stopPlayback()
        }
    }
}
#endif

@_cdecl("girabrani_close_stream")
func closeStream() {
    @MainActor func finish() {
        #if os(macOS)
        StreamSheet.current?.finish()
        #else
        StreamController.current?.finish()
        #endif
    }
    if Thread.isMainThread {
        MainActor.assumeIsolated { finish() }
    } else {
        DispatchQueue.main.async { finish() }
    }
}

@_cdecl("girabrani_open_stream")
func openStream(_ bytes: UnsafePointer<UInt8>, _ length: Int, _ autoplay: Bool) -> Bool {
    guard Thread.isMainThread else { return false }
    let html = String(decoding: UnsafeBufferPointer(start: bytes, count: length), as: UTF8.self)
    return MainActor.assumeIsolated {
        #if os(macOS)
        guard StreamSheet.current == nil, let parent = NSApp.keyWindow, parent.attachedSheet == nil,
              parent.sheetParent == nil else { return false }
        let size = NSSize(width: min(680, parent.frame.width), height: min(540, parent.frame.height - 40))
        guard size.width >= 200, size.height >= 250 else { return false }
        let sheet = StreamSheet(contentRect: NSRect(origin: .zero, size: size),
                                styleMask: [.titled], backing: .buffered, defer: false)
        StreamSheet.current = sheet
        let player = StreamView(html: html, autoplay: autoplay)
        player.frame = NSRect(x: 0, y: 50, width: size.width, height: size.height - 50)
        let close = NSButton(title: "OK", target: sheet, action: #selector(StreamSheet.finish))
        close.keyEquivalent = "\u{1b}"
        close.frame = NSRect(x: size.width - 98, y: 10, width: 84, height: 30)
        sheet.contentView?.addSubview(player)
        sheet.contentView?.addSubview(close)
        let center = NotificationCenter.default
        center.addObserver(sheet, selector: #selector(StreamSheet.finish),
                           name: NSApplication.didHideNotification, object: nil)
        center.addObserver(sheet, selector: #selector(StreamSheet.finish),
                           name: NSWindow.willMiniaturizeNotification, object: parent)
        parent.beginSheet(sheet) { _ in
            center.removeObserver(sheet)
            player.stopPlayback()
            sheet.orderOut(nil)
            StreamSheet.current = nil
        }
        #else
        guard StreamController.current == nil,
              let scene = UIApplication.shared.connectedScenes.compactMap({ $0 as? UIWindowScene })
                  .first(where: { $0.activationState == .foregroundActive }),
              let parent = scene.keyWindow?.rootViewController,
              parent.presentedViewController == nil else { return false }
        let content = StreamController()
        StreamController.current = content
        let player = StreamView(html: html, autoplay: autoplay)
        player.translatesAutoresizingMaskIntoConstraints = false
        content.view.addSubview(player)
        let area = content.view.safeAreaLayoutGuide
        NSLayoutConstraint.activate([
            player.leadingAnchor.constraint(equalTo: area.leadingAnchor),
            player.trailingAnchor.constraint(equalTo: area.trailingAnchor),
            player.topAnchor.constraint(equalTo: area.topAnchor),
            player.bottomAnchor.constraint(equalTo: area.bottomAnchor)
        ])
        NotificationCenter.default.addObserver(content, selector: #selector(StreamController.finish),
                                               name: UIApplication.didEnterBackgroundNotification, object: nil)
        parent.present(UINavigationController(rootViewController: content), animated: true)
        #endif
        return true
    }
}
