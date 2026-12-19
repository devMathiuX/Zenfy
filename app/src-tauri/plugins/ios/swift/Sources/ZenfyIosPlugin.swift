// Publishes Zenfy's `_zenfy._udp` service through Bonjour (ADR 0018).
//
// The Rust core's own mDNS sockets can't send multicast on iOS without the
// multicast entitlement, so other devices never see the iPhone. NetService
// registers the service with the system mDNS responder instead, which only
// needs NSBonjourServices and the local network permission.

import Foundation
import Photos
import SwiftRs
import Tauri
import UIKit
import WebKit

struct SaveArgs: Decodable {
  let path: String
  let video: Bool
}

struct AdvertiseArgs: Decodable {
  let instance: String
  let port: Int
  let txt: [String: String]
}

class ZenfyIosPlugin: Plugin, NetServiceDelegate {
  private var service: NetService?
  private var args: AdvertiseArgs?
  private var observers: [NSObjectProtocol] = []
  // Last thing that happened to the service, shown in Settings so a device
  // test can tell whether iOS published it. Read from the IPC queue.
  private let statusLock = NSLock()
  private var statusText = "not started"

  private func setStatus(_ text: String) {
    statusLock.lock()
    statusText = text
    statusLock.unlock()
    Logger.info("zenfy: Bonjour \(text)")
  }

  override init() {
    super.init()
    let center = NotificationCenter.default
    // A suspended app can't answer QUIC connections: withdraw the service
    // in the background so peers drop the iPhone, and publish it again when
    // the app comes back.
    observers.append(
      center.addObserver(
        forName: UIApplication.didEnterBackgroundNotification, object: nil, queue: .main
      ) { [weak self] _ in self?.unpublish() })
    observers.append(
      center.addObserver(
        forName: UIApplication.willEnterForegroundNotification, object: nil, queue: .main
      ) { [weak self] _ in self?.publish() })
  }

  deinit {
    observers.forEach { NotificationCenter.default.removeObserver($0) }
  }

  @objc public func advertise(_ invoke: Invoke) throws {
    let args = try invoke.parseArgs(AdvertiseArgs.self)
    DispatchQueue.main.async {
      self.args = args
      self.publish()
    }
    invoke.resolve()
  }

  // The phone's languages, most preferred first. The web view only reports
  // languages the app bundle has a .lproj folder for, which is English only,
  // so the UI asks here instead.
  @objc public func languages(_ invoke: Invoke) throws {
    invoke.resolve(["languages": Locale.preferredLanguages])
  }

  @objc public func status(_ invoke: Invoke) throws {
    statusLock.lock()
    let text = statusText
    statusLock.unlock()
    invoke.resolve(["status": text])
  }

  // Copies a received photo or video into the Photos library, so it shows
  // up where people look for pictures, not only in Files. The file stays in
  // Documents. Asks once for add-only access; if refused, nothing happens.
  @objc public func saveToPhotos(_ invoke: Invoke) throws {
    let args = try invoke.parseArgs(SaveArgs.self)
    invoke.resolve()
    let url = URL(fileURLWithPath: args.path)
    let save = {
      PHPhotoLibrary.shared().performChanges({
        if args.video {
          PHAssetChangeRequest.creationRequestForAssetFromVideo(atFileURL: url)
        } else {
          PHAssetChangeRequest.creationRequestForAssetFromImage(atFileURL: url)
        }
      }) { ok, error in
        if !ok { Logger.info("zenfy: save to Photos failed: \(String(describing: error))") }
      }
    }
    if #available(iOS 14, *) {
      PHPhotoLibrary.requestAuthorization(for: .addOnly) { status in
        if status == .authorized || status == .limited { save() }
      }
    } else {
      PHPhotoLibrary.requestAuthorization { status in
        if status == .authorized { save() }
      }
    }
  }

  // Main queue only.
  private func publish() {
    unpublish()
    guard let args = args, args.port > 0, args.port <= 65535 else {
      setStatus("not published: no port")
      return
    }
    let svc = NetService(
      domain: "local.", type: "_zenfy._udp.", name: args.instance, port: Int32(args.port))
    svc.delegate = self
    svc.setTXTRecord(NetService.data(fromTXTRecord: args.txt.mapValues { Data($0.utf8) }))
    // NetService schedules on the current run loop; this is the main one.
    svc.publish()
    service = svc
    setStatus("publishing \(args.instance) on port \(args.port)")
  }

  private func unpublish() {
    guard let svc = service else { return }
    // Clear the delegate first: stop() would report it as stopped.
    svc.delegate = nil
    svc.stop()
    service = nil
    setStatus("withdrawn (app in background)")
  }

  func netServiceDidPublish(_ sender: NetService) {
    setStatus("published as \(sender.name)")
  }

  func netService(_ sender: NetService, didNotPublish errorDict: [String: NSNumber]) {
    let code = errorDict[NetService.errorCode]?.intValue ?? 0
    setStatus("publish failed: error \(code)")
  }

  func netServiceDidStop(_ sender: NetService) {
    setStatus("stopped by iOS")
  }
}

@_cdecl("init_plugin_zenfy_ios")
func initPlugin() -> Plugin {
  return ZenfyIosPlugin()
}
