package app.zenfy

import android.app.Activity
import android.content.ContentValues
import android.content.Intent
import android.net.Uri
import android.os.Build
import android.os.Environment
import android.provider.MediaStore
import android.provider.OpenableColumns
import android.webkit.MimeTypeMap
import android.webkit.WebView
import app.tauri.annotation.Command
import app.tauri.annotation.InvokeArg
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Invoke
import app.tauri.plugin.JSArray
import app.tauri.plugin.JSObject
import app.tauri.plugin.Plugin
import java.io.File
import java.util.concurrent.Executors

@InvokeArg
class PublishArgs {
  /** Received file in the app's own storage. */
  lateinit var path: String

  /** Folder path under Downloads/Zenfy, "" for the top. Uses "/". */
  var folder: String = ""
}

@InvokeArg
class ImportArgs {
  lateinit var uris: Array<String>
}

/**
 * The Android side of the shell (ADR 0013): moves received files to the shared
 * Downloads folder, turns content:// URIs from the picker and the share sheet
 * into files the core can read, and starts the foreground service.
 */
@TauriPlugin
class ZenfyPlugin(private val activity: Activity) : Plugin(activity) {
  // File copies can be large; never run them on the main thread.
  private val io = Executors.newSingleThreadExecutor()

  /** Files or text shared to Zenfy that the UI hasn't taken yet. */
  private var pendingShare: Intent? = null

  override fun load(webView: WebView) {
    // Copies from earlier runs; no send can be in flight at startup.
    File(activity.cacheDir, "outgoing").deleteRecursively()
    ZenfyService.start(activity)
    keepIfShare(activity.intent)
  }

  override fun onNewIntent(intent: Intent) {
    keepIfShare(intent)
  }

  private fun keepIfShare(intent: Intent?) {
    if (intent?.action == Intent.ACTION_SEND || intent?.action == Intent.ACTION_SEND_MULTIPLE) {
      pendingShare = intent
    }
  }

  /** Returns `{ paths, text }` for the last share and forgets it. */
  @Command
  fun takeShared(invoke: Invoke) {
    val intent = pendingShare
    pendingShare = null
    io.execute {
      val result = JSObject()
      val paths = JSArray()
      var text: String? = null
      try {
        if (intent != null) {
          for (uri in sharedUris(intent)) paths.put(importUri(uri))
          if (paths.length() == 0) text = intent.getStringExtra(Intent.EXTRA_TEXT)
        }
        result.put("paths", paths)
        result.put("text", text)
        invoke.resolve(result)
      } catch (e: Exception) {
        invoke.reject(e.message ?: "share failed")
      }
    }
  }

  /** Copies content:// URIs (from the file picker) to files; returns `{ paths }`. */
  @Command
  fun importUris(invoke: Invoke) {
    val args = invoke.parseArgs(ImportArgs::class.java)
    io.execute {
      try {
        val paths = JSArray()
        for (u in args.uris) paths.put(importUri(Uri.parse(u)))
        val result = JSObject()
        result.put("paths", paths)
        invoke.resolve(result)
      } catch (e: Exception) {
        invoke.reject(e.message ?: "import failed")
      }
    }
  }

  /**
   * Moves a received file to Downloads/Zenfy/<folder>. Android 10+ uses
   * MediaStore (no permission); older versions keep the file where it is,
   * since writing to shared storage there needs a storage permission.
   * Returns `{ uri }`, or `{ uri: null }` when the file stayed.
   */
  @Command
  fun publish(invoke: Invoke) {
    val args = invoke.parseArgs(PublishArgs::class.java)
    io.execute {
      try {
        val result = JSObject()
        result.put("uri", publishFile(File(args.path), args.folder)?.toString())
        invoke.resolve(result)
      } catch (e: Exception) {
        invoke.reject(e.message ?: "publish failed")
      }
    }
  }

  private fun publishFile(file: File, folder: String): Uri? {
    if (Build.VERSION.SDK_INT < Build.VERSION_CODES.Q) return null
    val resolver = activity.contentResolver
    val relative = listOf(Environment.DIRECTORY_DOWNLOADS, "Zenfy", folder.trim('/'))
      .filter { it.isNotEmpty() }
      .joinToString("/") + "/"
    val values = ContentValues().apply {
      put(MediaStore.MediaColumns.DISPLAY_NAME, file.name)
      put(MediaStore.MediaColumns.MIME_TYPE, mimeOf(file.name))
      put(MediaStore.MediaColumns.RELATIVE_PATH, relative)
      put(MediaStore.MediaColumns.IS_PENDING, 1)
    }
    val collection = MediaStore.Downloads.getContentUri(MediaStore.VOLUME_EXTERNAL_PRIMARY)
    val uri = resolver.insert(collection, values) ?: error("MediaStore refused ${file.name}")
    try {
      resolver.openOutputStream(uri)!!.use { out -> file.inputStream().use { it.copyTo(out, 1 shl 20) } }
      values.clear()
      values.put(MediaStore.MediaColumns.IS_PENDING, 0)
      resolver.update(uri, values, null, null)
    } catch (e: Exception) {
      resolver.delete(uri, null, null)
      throw e
    }
    file.delete()
    return uri
  }

  private fun sharedUris(intent: Intent): List<Uri> {
    @Suppress("DEPRECATION")
    return when (intent.action) {
      Intent.ACTION_SEND -> listOfNotNull(intent.getParcelableExtra(Intent.EXTRA_STREAM) as? Uri)
      Intent.ACTION_SEND_MULTIPLE ->
        intent.getParcelableArrayListExtra<Uri>(Intent.EXTRA_STREAM)?.toList() ?: emptyList()
      else -> emptyList()
    }
  }

  /**
   * Copies one URI into the cache, under its own folder so names never clash,
   * and returns the file path. The core reads plain files only.
   */
  private fun importUri(uri: Uri): String {
    if (uri.scheme == "file") return uri.path!!
    val resolver = activity.contentResolver
    var name = "file"
    resolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)?.use { c ->
      if (c.moveToFirst()) c.getString(0)?.let { name = it }
    }
    name = name.replace('/', '_').ifEmpty { "file" }
    val dir = File(activity.cacheDir, "outgoing/${System.nanoTime()}")
    dir.mkdirs()
    val target = File(dir, name)
    resolver.openInputStream(uri)!!.use { input ->
      target.outputStream().use { input.copyTo(it, 1 shl 20) }
    }
    return target.absolutePath
  }

  private fun mimeOf(name: String): String {
    val ext = name.substringAfterLast('.', "").lowercase()
    return MimeTypeMap.getSingleton().getMimeTypeFromExtension(ext) ?: "application/octet-stream"
  }
}
