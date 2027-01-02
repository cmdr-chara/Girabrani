package dev.cmdrchara.girabrani

import android.app.Activity
import android.content.Intent
import com.google.android.gms.auth.api.identity.AuthorizationRequest
import com.google.android.gms.auth.api.identity.AuthorizationResult
import com.google.android.gms.auth.api.identity.Identity
import com.google.android.gms.common.api.ApiException
import com.google.android.gms.common.api.CommonStatusCodes
import com.google.android.gms.common.api.Scope
import java.util.concurrent.CompletableFuture

private const val READ_ONLY = "https://www.googleapis.com/auth/youtube.readonly"
private const val MANAGE = "https://www.googleapis.com/auth/youtube"
internal val YOUTUBE_REQUESTS = 0x7000..0x7fff
private var nextCode = YOUTUBE_REQUESTS.first

// JNI reads these fields on the requesting worker. Never send provider
// exception text (which may contain account details) to the UI or logs.
class YouTubeGrant internal constructor(
    @JvmField val token: String?,
    @JvmField val configurationError: Boolean = false,
)

// Main looper only. A late consent result must never complete a later import.
internal class YouTubeAuthorization(private val host: ProbeActivity) {
    private var pending: CompletableFuture<YouTubeGrant?>? = null
    private var consentCode: Int? = null

    private fun canAuthorize() = host.resumed && !host.isFinishing && !host.isDestroyed

    private var requestedScope = READ_ONLY

    fun begin(reply: CompletableFuture<YouTubeGrant?>, manage: Boolean) {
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
                when {
                    !task.isSuccessful -> failed(task.exception)
                    canAuthorize() -> handle(task.result)
                    else -> cancel()
                }
            }
        } catch (error: Exception) {
            failed(error)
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
        if (data == null || pending?.isDone != false) {
            cancel()
            return
        }
        try {
            // Play services can return the reason for a failed resolution in
            // the intent. Only a successful activity result can grant access.
            val result = Identity.getAuthorizationClient(host).getAuthorizationResultFromIntent(data)
            if (status == Activity.RESULT_OK) finish(result.readToken()) else cancel()
        } catch (error: Exception) {
            failed(error)
        }
    }

    private fun failed(error: Exception?) {
        val configurationError = error is ApiException && (
            error.statusCode == CommonStatusCodes.DEVELOPER_ERROR ||
                error.message?.contains("UNREGISTERED_ON_API_CONSOLE") == true
            )
        finish(if (configurationError) YouTubeGrant(null, true) else null)
    }

    private fun AuthorizationResult.readToken(): YouTubeGrant? =
        accessToken?.takeIf { it.isNotBlank() && requestedScope in grantedScopes }
            ?.let { YouTubeGrant(it) }

    // Play services detaches the task listener on stop. The consent screen
    // itself can stop us, so keep its request until onActivityResult or destroy.
    fun onStop() {
        if (consentCode == null) cancel()
    }

    fun cancel() = finish(null)

    private fun finish(grant: YouTubeGrant?) {
        val reply = pending
        pending = null
        consentCode = null
        reply?.complete(grant)
    }
}
