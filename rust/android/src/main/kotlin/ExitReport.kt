package dev.cmdrchara.girabrani

import android.app.Activity
import android.app.ActivityManager
import android.app.AlertDialog
import android.app.ApplicationExitInfo
import android.content.Intent
import android.os.Build
import java.util.Date
import java.util.Locale

/** After an abnormal exit, offers what Android recorded about it. Nothing leaves the phone unless shared. */
internal object ExitReport {
    private const val SEEN = "last-exit"
    private const val TRACE_BYTES = 4 * 1024 * 1024
    private const val TRACE_CHARS = 60_000

    fun offer(activity: Activity) {
        Thread({
            val report = runCatching { unseen(activity) }.getOrNull() ?: return@Thread
            activity.runOnUiThread {
                if (!activity.isFinishing && !activity.isDestroyed) show(activity, report)
            }
        }, "Girabrani exit report").start()
    }

    private fun unseen(activity: Activity): String? {
        val preferences = activity.getSharedPreferences("exit-report", Activity.MODE_PRIVATE)
        val exit = activity.getSystemService(ActivityManager::class.java)
            .getHistoricalProcessExitReasons(null, 0, 8)
            .firstOrNull { it.processName == activity.packageName } ?: return null
        if (exit.timestamp <= preferences.getLong(SEEN, 0)) return null
        preferences.edit().putLong(SEEN, exit.timestamp).apply()
        val visible = exit.importance <= ActivityManager.RunningAppProcessInfo.IMPORTANCE_FOREGROUND_SERVICE
        val reason = when (exit.reason) {
            ApplicationExitInfo.REASON_CRASH -> "crash"
            ApplicationExitInfo.REASON_CRASH_NATIVE -> "native crash"
            ApplicationExitInfo.REASON_ANR -> "not responding"
            ApplicationExitInfo.REASON_LOW_MEMORY -> if (visible) "low memory" else return null
            ApplicationExitInfo.REASON_SIGNALED -> if (visible) "signal ${exit.status}" else return null
            ApplicationExitInfo.REASON_EXCESSIVE_RESOURCE_USAGE -> "excessive resource usage"
            else -> return null
        }
        val version = activity.packageManager.getPackageInfo(activity.packageName, 0).versionName
        return buildString {
            appendLine("Girabrani $version: $reason")
            appendLine("${Build.MANUFACTURER} ${Build.MODEL}, Android ${Build.VERSION.RELEASE}, ${Build.SOC_MODEL}")
            appendLine("${Date(exit.timestamp)}, status ${exit.status}, importance ${exit.importance}")
            appendLine("memory: pss ${exit.pss / 1024} MB, rss ${exit.rss / 1024} MB")
            exit.description?.let(::appendLine)
            trace(exit)?.let { append('\n').append(it) }
        }
    }

    /** A native trace is a binary tombstone: its readable runs hold the abort message, libraries and symbols. */
    private fun trace(exit: ApplicationExitInfo): String? {
        val bytes = exit.traceInputStream?.use { it.readNBytes(TRACE_BYTES) } ?: return null
        val text = String(bytes, Charsets.ISO_8859_1)
        val readable = if (exit.reason == ApplicationExitInfo.REASON_CRASH_NATIVE) {
            Regex("[ -~]{5,}").findAll(text).joinToString("\n") { it.value }
        } else {
            text
        }
        return readable.take(TRACE_CHARS)
    }

    private fun show(activity: Activity, report: String) {
        val italian = Locale.getDefault().language == "it"
        AlertDialog.Builder(activity)
            .setTitle(if (italian) "Girabrani si è chiusa" else "Girabrani closed unexpectedly")
            .setMessage(report.lineSequence().take(6).joinToString("\n"))
            .setPositiveButton(if (italian) "Condividi" else "Share") { _, _ ->
                val send = Intent(Intent.ACTION_SEND).setType("text/plain").putExtra(Intent.EXTRA_TEXT, report)
                activity.startActivity(Intent.createChooser(send, null))
            }
            .setNegativeButton(if (italian) "Chiudi" else "Close", null)
            .show()
    }
}
