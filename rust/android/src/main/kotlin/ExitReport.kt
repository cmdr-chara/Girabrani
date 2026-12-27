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
    private const val SEEN = "last-abnormal-exit"
    private const val TRACE_BYTES = 4 * 1024 * 1024
    private const val TRACE_CHARS = 20_000

    private data class Report(val timestamp: Long, val text: String)

    fun offer(activity: Activity) {
        Thread({
            val report = runCatching { unseen(activity) }.getOrNull() ?: return@Thread
            activity.runOnUiThread {
                if (activity.isFinishing || activity.isDestroyed) return@runOnUiThread
                val prefs = activity.getSharedPreferences("exit-report", Activity.MODE_PRIVATE)
                if (report.timestamp <= prefs.getLong(SEEN, 0)) return@runOnUiThread
                show(activity, report.text)
                prefs.edit().putLong(SEEN, report.timestamp).apply()
            }
        }, "Girabrani exit report").start()
    }

    private fun unseen(activity: Activity): Report? {
        val preferences = activity.getSharedPreferences("exit-report", Activity.MODE_PRIVATE)
        // An update or a restart after the crash adds its own, uninteresting exit.
        val (exit, reason) = activity.getSystemService(ActivityManager::class.java)
            .getHistoricalProcessExitReasons(null, 0, 16)
            .filter { it.processName == activity.packageName }
            .firstNotNullOfOrNull { exit -> abnormal(exit)?.let { exit to it } } ?: return null
        if (exit.timestamp <= preferences.getLong(SEEN, 0)) return null
        val info = activity.packageManager.getPackageInfo(activity.packageName, 0)
        val version = if (exit.timestamp < info.lastUpdateTime) "before update" else info.versionName
        val text = buildString {
            appendLine("Girabrani $version: $reason")
            appendLine("${Build.MANUFACTURER} ${Build.MODEL}, Android ${Build.VERSION.RELEASE}, ${Build.SOC_MODEL}")
            appendLine("${Date(exit.timestamp)}, status ${exit.status}, importance ${exit.importance}")
            appendLine("memory: pss ${exit.pss / 1024} MB, rss ${exit.rss / 1024} MB")
            runCatching { trace(exit) }
                .onSuccess { it?.let(::appendLine) }
                .onFailure { appendLine("trace unavailable: ${it.javaClass.simpleName}") }
            exit.description?.let(::appendLine)
        }
        return Report(exit.timestamp, text)
    }

    private fun abnormal(exit: ApplicationExitInfo): String? {
        val visible = exit.importance <= ActivityManager.RunningAppProcessInfo.IMPORTANCE_FOREGROUND_SERVICE
        return when (exit.reason) {
            ApplicationExitInfo.REASON_CRASH -> "crash"
            ApplicationExitInfo.REASON_CRASH_NATIVE -> "native crash"
            ApplicationExitInfo.REASON_ANR -> "not responding"
            ApplicationExitInfo.REASON_LOW_MEMORY -> "low memory".takeIf { visible }
            ApplicationExitInfo.REASON_SIGNALED -> "signal ${exit.status}".takeIf { visible }
            ApplicationExitInfo.REASON_EXCESSIVE_RESOURCE_USAGE -> "excessive resource usage"
            else -> null
        }
    }

    private fun trace(exit: ApplicationExitInfo): String? {
        val bytes = exit.traceInputStream?.use { it.readNBytes(TRACE_BYTES) } ?: return null
        val text = if (exit.reason == ApplicationExitInfo.REASON_CRASH_NATIVE) {
            Tombstone.describe(bytes)
        } else {
            String(bytes)
        }
        return text.take(TRACE_CHARS)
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
