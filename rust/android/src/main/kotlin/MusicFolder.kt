package dev.cmdrchara.girabrani

import android.content.ContentResolver
import android.net.Uri
import android.provider.DocumentsContract
import android.provider.DocumentsContract.Document

internal const val FOLDER_REQUEST = 0x4712

// Return relative path / content URI pairs. Open one stream at a time during import.
internal fun scanTree(resolver: ContentResolver, tree: Uri): Array<String> {
    val columns = arrayOf(Document.COLUMN_DOCUMENT_ID, Document.COLUMN_DISPLAY_NAME, Document.COLUMN_MIME_TYPE)
    val pending = ArrayDeque<Pair<String, String>>()
    val seen = mutableSetOf<String>()
    val files = mutableListOf<String>()
    pending.add(DocumentsContract.getTreeDocumentId(tree) to "")
    while (pending.isNotEmpty()) {
        val (id, prefix) = pending.removeFirst()
        if (!seen.add(id)) continue
        val children = DocumentsContract.buildChildDocumentsUriUsingTree(tree, id)
        val cursor = resolver.query(children, columns, null, null, null) ?: error("Unreadable directory")
        cursor.use {
            while (it.moveToNext()) {
                val child = it.getString(0) ?: continue
                val name = it.getString(1) ?: continue
                if (name.isEmpty() || name == "." || name == ".." || '/' in name) continue
                val relative = prefix + name
                if (it.getString(2) == Document.MIME_TYPE_DIR) {
                    pending.add(child to "$relative/")
                } else {
                    files.add(relative)
                    files.add(DocumentsContract.buildDocumentUriUsingTree(tree, child).toString())
                }
            }
        }
    }
    return files.toTypedArray()
}
