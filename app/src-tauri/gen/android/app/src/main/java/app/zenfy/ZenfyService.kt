package app.zenfy

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.Context
import android.content.Intent
import android.content.pm.ServiceInfo
import android.net.wifi.WifiManager
import android.os.Build
import android.os.IBinder
import androidx.core.app.NotificationCompat
import androidx.core.app.ServiceCompat

/**
 * Keeps Zenfy reachable while the app is in the background: a foreground
 * service with a quiet notification, plus the Wi-Fi locks that discovery and
 * fast transfers need. The Rust node runs in the same process; this service
 * only keeps that process alive and the radio awake.
 */
class ZenfyService : Service() {
  private var multicastLock: WifiManager.MulticastLock? = null
  private var wifiLock: WifiManager.WifiLock? = null

  override fun onBind(intent: Intent?): IBinder? = null

  override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
    if (intent?.action == ACTION_QUIT) {
      stopForegroundCompat()
      stopSelf()
      // The node lives in this process; quitting means ending it.
      android.os.Process.killProcess(android.os.Process.myPid())
      return START_NOT_STICKY
    }
    val type = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
      ServiceInfo.FOREGROUND_SERVICE_TYPE_CONNECTED_DEVICE
    } else {
      0
    }
    ServiceCompat.startForeground(this, NOTIFICATION_ID, notification(), type)
    acquireLocks()
    // Not sticky: after the process dies the node is gone too, so a restarted
    // service would only show a notification for nothing.
    return START_NOT_STICKY
  }

  override fun onDestroy() {
    multicastLock?.release()
    wifiLock?.release()
    multicastLock = null
    wifiLock = null
    super.onDestroy()
  }

  private fun acquireLocks() {
    val wifi = applicationContext.getSystemService(Context.WIFI_SERVICE) as WifiManager
    if (multicastLock == null) {
      multicastLock = wifi.createMulticastLock("zenfy-service").apply {
        setReferenceCounted(false)
        acquire()
      }
    }
    if (wifiLock == null) {
      @Suppress("DEPRECATION")
      val mode = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
        WifiManager.WIFI_MODE_FULL_LOW_LATENCY
      } else {
        WifiManager.WIFI_MODE_FULL_HIGH_PERF
      }
      wifiLock = wifi.createWifiLock(mode, "zenfy-transfer").apply {
        setReferenceCounted(false)
        acquire()
      }
    }
  }

  private fun stopForegroundCompat() {
    ServiceCompat.stopForeground(this, ServiceCompat.STOP_FOREGROUND_REMOVE)
  }

  private fun notification(): Notification {
    val manager = getSystemService(NotificationManager::class.java)
    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
      val channel = NotificationChannel(
        CHANNEL_ID,
        getString(R.string.service_channel),
        NotificationManager.IMPORTANCE_MIN,
      )
      channel.setShowBadge(false)
      manager.createNotificationChannel(channel)
    }
    val open = PendingIntent.getActivity(
      this,
      0,
      Intent(this, MainActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_SINGLE_TOP),
      PendingIntent.FLAG_IMMUTABLE,
    )
    val quit = PendingIntent.getService(
      this,
      1,
      Intent(this, ZenfyService::class.java).setAction(ACTION_QUIT),
      PendingIntent.FLAG_IMMUTABLE,
    )
    return NotificationCompat.Builder(this, CHANNEL_ID)
      .setSmallIcon(R.drawable.ic_stat_zenfy)
      .setContentTitle(getString(R.string.service_title))
      .setContentText(getString(R.string.service_text))
      .setContentIntent(open)
      .addAction(0, getString(R.string.service_quit), quit)
      .setOngoing(true)
      .setSilent(true)
      .setPriority(NotificationCompat.PRIORITY_MIN)
      .setCategory(NotificationCompat.CATEGORY_SERVICE)
      .build()
  }

  companion object {
    private const val CHANNEL_ID = "zenfy-ready"
    private const val NOTIFICATION_ID = 1
    const val ACTION_QUIT = "app.zenfy.QUIT"

    fun start(context: Context) {
      val intent = Intent(context, ZenfyService::class.java)
      if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
        context.startForegroundService(intent)
      } else {
        context.startService(intent)
      }
    }

    fun stop(context: Context) {
      context.stopService(Intent(context, ZenfyService::class.java))
    }
  }
}
