#if os(macOS)
import AppKit
#else
import UIKit
import AVKit

@MainActor
@_cdecl("girabrani_install_route_picker")
func installRoutePicker(_ host: UnsafeMutableRawPointer) {
    let parent = Unmanaged<UIView>.fromOpaque(host).takeUnretainedValue()
    let picker = AVRoutePickerView(frame: parent.bounds)
    picker.autoresizingMask = [.flexibleWidth, .flexibleHeight]
    picker.tintColor = .white
    picker.activeTintColor = .systemTeal
    parent.addSubview(picker)
}
#endif

// The host follows the slider, leaving touch and accessibility to Rune.
@MainActor
@_cdecl("girabrani_install_seek_glass")
func installSeekGlass(_ host: UnsafeMutableRawPointer) -> Bool {
    #if compiler(>=6.2)
    guard #available(macOS 26.0, iOS 26.0, *) else { return false }
    #if os(macOS)
    let parent = Unmanaged<NSView>.fromOpaque(host).takeUnretainedValue()
    let glass = NSGlassEffectView(frame: parent.bounds)
    glass.style = .clear
    glass.cornerRadius = 4
    glass.tintColor = NSColor.white.withAlphaComponent(0.24)
    glass.setAccessibilityElement(false)
    #else
    let parent = Unmanaged<UIView>.fromOpaque(host).takeUnretainedValue()
    let effect = UIGlassEffect(style: .clear)
    effect.tintColor = UIColor.white.withAlphaComponent(0.24)
    let glass = UIVisualEffectView(effect: effect)
    glass.cornerConfiguration = .capsule()
    glass.isUserInteractionEnabled = false
    glass.accessibilityElementsHidden = true
    #endif
    parent.addSubview(glass)
    return true
    #else
    return false
    #endif
}
