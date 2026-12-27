package dev.cmdrchara.girabrani

import android.app.Activity
import android.content.Intent
import com.google.android.gms.auth.api.identity.AuthorizationRequest
import com.google.android.gms.auth.api.identity.AuthorizationResult
import com.google.android.gms.auth.api.identity.Identity
import com.google.android.gms.common.api.Scope
import java.util.concurrent.CompletableFuture

private const val READ_ONLY = "https://www.googleapis.com/auth/youtube.readonly"
private const val MANAGE = "https://www.googleapis.com/auth/youtube"
internal val YOUTUBE_REQUESTS = 0x7000..0x7fff
private var nextCode = YOUTUBE_REQUESTS.first

// Main looper only. A late consent result must never complete a later import.
internal class YouTubeAuthorization(private val host: ProbeActivity) {
    private var pending: CompletableFuture<String?>? = null
    private var consentCode: Int? = null

    private fun canAuthorize() = host.resumed && !host.isFinishing && !host.isDestroyed

    private var requestedScope = READ_ONLY

    fun begin(reply: CompletableFuture<String?>, manage: Boolean) {
        if (reply.isDone) return
        if (!canAuthorize() || pending?.isDone == false) {
            reply.complete(null)
            return
        }
        pending = reply
        requestedScope = if (manage) MANAGE else READ_ONLY
        consentCode = null
        try {
            val request = AuthorizationRequest.builder()
                .setRequestedScopes(listOf(Scope(requestedScope)))
                .build()
            Identity.getAuthorizationClient(host).authorize(request).addOnCompleteListener(host) { task ->
                if (pending !== reply || reply.isDone) return@addOnCompleteListener
                if (task.isSuccessful && canAuthorize()) handle(task.result) else cancel()
            }
        } catch (_: Exception) {
            cancel()
        }
    }

    private fun handle(result: AuthorizationResult) {
        try {
            if (!result.hasResolution()) {
                finish(result.readToken())
                return
            }
            val sender = checkNotNull(result.pendingIntent).intentSender
            val code = nextCode
            nextCode = if (code == YOUTUBE_REQUESTS.last) YOUTUBE_REQUESTS.first else code + 1
            consentCode = code
            host.startIntentSenderForResult(sender, code, null, 0, 0, 0)
        } catch (_: Exception) {
            cancel()
        }
    }

    fun onResult(code: Int, status: Int, data: Intent?) {
        if (code != consentCode) return
        if (status != Activity.RESULT_OK || data == null || pending?.isDone != false) {
            cancel()
            return
        }
        val token = try {
            Identity.getAuthorizationClient(host).getAuthorizationResultFromIntent(data).readToken()
        } catch (_: Exception) {
            null
        }
        finish(token)
    }

    private fun AuthorizationResult.readToken(): String? =
        accessToken?.takeIf { it.isNotBlank() && requestedScope in grantedScopes }

    // Play services detaches the task listener on stop. The consent screen
    // itself can stop us, so keep its request until onActivityResult or destroy.
    fun onStop() {
        if (consentCode == null) cancel()
    }

    fun cancel() = finish(null)

    private fun finish(token: String?) {
        val reply = pending
        pending = null
        consentCode = null
        reply?.complete(token)
    }
}
