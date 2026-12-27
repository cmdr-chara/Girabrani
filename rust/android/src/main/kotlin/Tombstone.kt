package dev.cmdrchara.girabrani

/** Field numbers from AOSP debuggerd/proto/tombstone.proto. */
internal object Tombstone {
    fun describe(bytes: ByteArray): String {
        val fields = fields(bytes, 0, bytes.size).toList()
        val crashed = fields.number(6)
        // threads is a map keyed by tid. Skip the other threads' registers and memory dumps.
        val thread = fields.messages(16).firstOrNull { it.number(1) == crashed }
            ?.messages(2)?.firstOrNull()
        return buildString {
            fields.text(14)?.let { appendLine("abort: ${it.take(2048)}") }
            fields.messages(10).firstOrNull()?.let {
                appendLine("${it.text(2)} (${it.text(4)}), uptime ${fields.number(20)} s")
            }
            appendLine("thread $crashed: ${thread?.text(2) ?: "unavailable"}")
            // Rune logs the Rust panic before a possible abort across JNI. Do not export
            // unrelated logcat messages, which can contain file names and URLs.
            fields.messages(18).flatMap { it.messages(2) }
                .filter { it.number(3) == crashed && it.text(5) == "Rune" }
                .mapNotNull { it.text(6) }
                .lastOrNull { it.startsWith("panic:") }
                ?.let { appendLine(it.take(2048)) }
            fields.messages(15).forEach { cause -> cause.text(1)?.let { appendLine("cause: $it") } }
            thread?.messages(4)?.forEachIndexed { index, frame ->
                appendLine("#$index ${frame(frame)}")
            }
        }
    }

    private fun frame(frame: List<Field>): String {
        val file = frame.text(6)?.substringAfterLast('/')
        val function = frame.text(4)?.let { " $it+${frame.number(5)}" }.orEmpty()
        val build = frame.text(8)?.let { " [${it.take(12)}]" }.orEmpty()
        return "$file 0x${frame.number(1).toString(16)}$function$build"
    }

    private class Field(
        val id: Int, val number: Long, val data: ByteArray, val start: Int, val end: Int,
    )

    private fun List<Field>.number(id: Int) = lastOrNull { it.id == id }?.number ?: 0
    private fun List<Field>.text(id: Int) =
        lastOrNull { it.id == id }?.let { String(it.data, it.start, it.end - it.start, Charsets.UTF_8) }
            ?.takeIf { it.isNotBlank() }
    private fun List<Field>.messages(id: Int) = asSequence().filter { it.id == id }
        .map { fields(it.data, it.start, it.end).toList() }

    /** One level of protobuf. A trace that was cut short keeps the fields before the cut. */
    private fun fields(data: ByteArray, start: Int, end: Int): Sequence<Field> = sequence {
        var at = start
        fun varint(): Long? {
            var value = 0L
            var shift = 0
            while (at < end && shift < 64) {
                val byte = data[at++].toLong()
                value = value or ((byte and 0x7f) shl shift)
                if (byte >= 0) return value
                shift += 7
            }
            return null
        }
        while (at < end) {
            val tag = varint() ?: break
            val id = (tag shr 3).toInt()
            when ((tag and 7).toInt()) {
                0 -> yield(Field(id, varint() ?: break, data, at, at))
                1 -> at += 8
                2 -> {
                    val length = varint() ?: break
                    if (length < 0 || length > end - at) break
                    yield(Field(id, 0, data, at, at + length.toInt()))
                    at += length.toInt()
                }
                5 -> at += 4
                else -> break
            }
        }
    }
}
