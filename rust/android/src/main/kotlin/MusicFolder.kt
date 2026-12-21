package dev.cmdrchara.girabrani

import android.content.ContentResolver
import android.net.Uri
import android.provider.DocumentsContract
import android.provider.DocumentsContract.Document

// Match folder.rs and leave RuneActivity's document picker (0x5255) to Rune.
internal val FOLDER_REQUESTS = 0x6000..0x6fff
private val musicTypes = setOf("mp3", "m4a", "flac", "wav", "aac", "ogg", "oga", "opus", "m3u", "m3u8")

// Return relative path / content URI pairs. Open one stream at a time during import.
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
