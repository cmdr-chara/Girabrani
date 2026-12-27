package dev.cmdrchara.girabrani

import android.Manifest
import android.content.ContentResolver
import android.content.Context
import android.content.pm.PackageManager
import android.net.Uri
import android.provider.DocumentsContract
import android.provider.DocumentsContract.Document
import android.provider.MediaStore
import android.provider.MediaStore.Audio.AudioColumns
import android.provider.MediaStore.MediaColumns

// Match folder.rs and leave RuneActivity's document picker (0x5255) to Rune.
internal val FOLDER_REQUESTS = 0x6000..0x6fff
private val musicTypes = setOf("mp3", "m4a", "flac", "wav", "aac", "ogg", "oga", "opus", "m3u", "m3u8")

// Return relative path / content URI pairs. The importer bounds concurrent opens.
internal fun scanTree(resolver: ContentResolver, tree: Uri, requestCode: Int): Array<String> {
    val columns = arrayOf(Document.COLUMN_DOCUMENT_ID, Document.COLUMN_DISPLAY_NAME, Document.COLUMN_MIME_TYPE)
    val pending = ArrayDeque<Pair<String, String>>()
    val seen = mutableSetOf<String>()
    val files = mutableListOf<String>()
    pending.add(DocumentsContract.getTreeDocumentId(tree) to "")
    while (pending.isNotEmpty()) {
        if (!AudioHost.folderActive(requestCode)) return emptyArray()
        val (id, prefix) = pending.removeFirst()
        if (!seen.add(id)) continue
        val children = DocumentsContract.buildChildDocumentsUriUsingTree(tree, id)
        val cursor = resolver.query(children, columns, null, null, null) ?: error("Unreadable directory")
        cursor.use {
            while (it.moveToNext()) {
                if (it.position % 128 == 0 && !AudioHost.folderActive(requestCode)) return emptyArray()
                val child = it.getString(0) ?: continue
                val name = it.getString(1) ?: continue
                if (name.isEmpty() || name == "." || name == ".." || '/' in name) continue
                val relative = prefix + name
                if (it.getString(2) == Document.MIME_TYPE_DIR) {
                    pending.add(child to "$relative/")
                } else if (name.substringAfterLast('.', "").lowercase() in musicTypes) {
                    files.add(relative)
                    files.add(DocumentsContract.buildDocumentUriUsingTree(tree, child).toString())
                }
            }
        }
    }
    return files.toTypedArray()
}

// Match AudioHost_deviceResult in folder.rs. No partial catalog is published
// when permission changes, a volume disappears, or the user cancels.
internal const val DEVICE_COMPLETE = 0
internal const val DEVICE_CANCELLED = 1
internal const val DEVICE_DENIED = 2
internal const val DEVICE_FAILED = 3
private const val DEVICE_UNCHANGED = 4

internal fun scanDeviceMusic(context: Context, requestCode: Int) {
    if (!AudioHost.folderActive(requestCode)) return
    Thread({
        val (status, stamp) = try {
            scanVolumes(context, requestCode)
        } catch (_: SecurityException) {
            DEVICE_DENIED to null
        } catch (_: Exception) {
            DEVICE_FAILED to null
        }
        AudioHost.deviceResult(requestCode, status, stamp)
    }, "Girabrani device music").start()
}

private fun mountedVolumes(context: Context): List<String> {
    if (context.checkSelfPermission(Manifest.permission.READ_MEDIA_AUDIO) != PackageManager.PERMISSION_GRANTED) {
        throw SecurityException()
    }
    return MediaStore.getExternalVolumeNames(context).sorted()
}

// A provider rebuild can reset generations. Pair each with the opaque
// version and its volume name, framing strings by length to avoid collisions.
private fun deviceStamp(context: Context, volumes: List<String>): ByteArray? {
    if (volumes.isEmpty()) return null
    val key = StringBuilder()
    try {
        for (volume in volumes) {
            val version = MediaStore.getVersion(context, volume)
            if (version.isNullOrBlank()) return null
            val generation = MediaStore.getGeneration(context, volume)
            if (generation <= 0L) return null
            key.append(volume.length).append(':').append(volume)
                .append(version.length).append(':').append(version)
                .append(generation).append(';')
        }
    } catch (e: SecurityException) {
        throw e
    } catch (_: RuntimeException) {
        return null // An unreliable stamp still permits an ordinary scan.
    }
    return key.toString().toByteArray()
}

private fun scanVolumes(context: Context, requestCode: Int): Pair<Int, ByteArray?> {
    var volumes = mountedVolumes(context)
    var before = deviceStamp(context, volumes)
    if (before != null && AudioHost.deviceMatches(before)) {
        volumes = mountedVolumes(context)
        val current = deviceStamp(context, volumes)
        if (current != null && before.contentEquals(current)) return DEVICE_UNCHANGED to null
        before = current
    }
    if (!readDeviceMusic(context, requestCode, volumes)) return DEVICE_CANCELLED to null
    val after = deviceStamp(context, volumes)
    if (mountedVolumes(context) != volumes) return DEVICE_FAILED to null
    // Let Rust cache only complete, stable queries and only after its commit.
    return DEVICE_COMPLETE to before?.takeIf { after != null && it.contentEquals(after) }
}

private fun readDeviceMusic(context: Context, requestCode: Int, volumes: List<String>): Boolean {
    val columns = arrayOf(
        MediaColumns._ID, MediaColumns.RELATIVE_PATH, MediaColumns.DISPLAY_NAME,
        AudioColumns.TITLE, AudioColumns.ARTIST, AudioColumns.ALBUM, AudioColumns.DURATION,
    )
    // Downloads may not be marked IS_MUSIC. Keep short songs too.
    val selection = listOf(
        AudioColumns.IS_RINGTONE, AudioColumns.IS_NOTIFICATION, AudioColumns.IS_ALARM,
        AudioColumns.IS_RECORDING, MediaColumns.IS_PENDING, MediaColumns.IS_TRASHED,
    ).joinToString(" AND ") { "($it IS NULL OR $it = 0)" }
    // Six NUL-terminated UTF-8 fields per row. Transfer bounded batches rather
    // than retaining a Java string array and calling JNI for every tag.
    val rows = StringBuilder()
    fun flush() {
        if (rows.isEmpty()) return
        check(AudioHost.deviceBatch(requestCode, rows.toString().toByteArray()))
        rows.setLength(0)
    }
    for (volume in volumes) {
        if (!AudioHost.folderActive(requestCode)) return false
        val uri = MediaStore.Audio.Media.getContentUri(volume)
        val cursor = context.contentResolver.query(uri, columns, selection, null, MediaColumns._ID)
            ?: error("Cannot read the audio index")
        cursor.use {
            while (it.moveToNext()) {
                if (it.position % 128 == 0) {
                    if (!AudioHost.folderActive(requestCode)) return false
                    flush()
                }
                val name = it.getString(2) ?: continue
                val extension = name.substringAfterLast('.', "").lowercase()
                if (extension !in musicTypes || extension == "m3u" || extension == "m3u8") continue
                if ('/' in name || '\\' in name || '\u0000' in name) continue
                val folder = it.getString(1).orEmpty().trimEnd('/')
                if (folder.isNotEmpty()) {
                    if ('\\' in folder || '\u0000' in folder ||
                        folder.split('/').any { part -> part.isEmpty() || part == "." || part == ".." }
                    ) continue
                    rows.append(folder).append('/')
                }
                rows.append(name).append('\u0000')
                rows.append(uri).append('/').append(it.getLong(0)).append('\u0000')
                for (column in 3..5) {
                    val value = it.getString(column)
                    if (value != null && value != MediaStore.UNKNOWN_STRING) {
                        rows.append(value.replace('\u0000', ' '))
                    }
                    rows.append('\u0000')
                }
                rows.append(it.getLong(6).coerceIn(0L, 0xffff_ffffL)).append('\u0000')
                if (rows.length >= 128 * 1024) flush()
            }
        }
    }
    flush()
    return true
}
