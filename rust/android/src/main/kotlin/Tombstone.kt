package dev.cmdrchara.girabrani

/** Reads the parts of Android's binary tombstone that name a crash: its thread, its message and the last log. */
internal object Tombstone {
    private const val LOG_LINES = 40

    fun describe(bytes: ByteArray): String {
        val fields = fields(bytes)
        val crashed = fields.number(6)
        val threads = fields.messages(16).mapNotNull { it.messages(2).firstOrNull() }
        return buildString {
            fields.text(14)?.let { appendLine("abort: $it") }
            fields.messages(15).forEach { cause -> cause.text(1)?.let { appendLine("cause: $it") } }
            threads.firstOrNull { it.number(1) == crashed }?.let { thread ->
                appendLine("thread ${thread.text(2)}")
                thread.messages(4).forEachIndexed { index, frame -> appendLine("#$index ${frame(frame)}") }
            }
            fields.messages(18).forEach { log ->
                appendLine("log ${log.text(1)}")
                log.messages(2).takeLast(LOG_LINES).forEach { appendLine("${it.text(5)}: ${it.text(6)?.trim()}") }
            }
        }
    }

    private fun frame(frame: List<Field>): String {
        val file = frame.text(6)?.substringAfterLast('/')
        val function = frame.text(4)?.let { " $it+${frame.number(5)}" }.orEmpty()
        val build = frame.text(8)?.let { " [${it.take(12)}]" }.orEmpty()
        return "$file 0x${frame.number(1).toString(16)}$function$build"
    }

    private class Field(val id: Int, val number: Long, val bytes: ByteArray?)

    private fun List<Field>.number(id: Int) = lastOrNull { it.id == id }?.number ?: 0
    private fun List<Field>.text(id: Int) =
        lastOrNull { it.id == id }?.bytes?.let { String(it) }?.takeIf { it.isNotBlank() }
    private fun List<Field>.messages(id: Int) = filter { it.id == id }.mapNotNull { it.bytes }.map(::fields)

    /** One level of protobuf. A trace that was cut short keeps the fields before the cut. */
    private fun fields(data: ByteArray): List<Field> = buildList {
        var at = 0
        fun varint(): Long? {
            var value = 0L
            var shift = 0
            while (at < data.size && shift < 64) {
                val byte = data[at++].toLong()
                value = value or ((byte and 0x7f) shl shift)
                if (byte >= 0) return value
                shift += 7
            }
            return null
        }
        while (at < data.size) {
            val tag = varint() ?: break
            val id = (tag shr 3).toInt()
            when ((tag and 7).toInt()) {
                0 -> add(Field(id, varint() ?: break, null))
                1 -> at += 8
                2 -> {
                    val length = varint() ?: break
                    if (length < 0 || length > data.size - at) break
                    add(Field(id, 0, data.copyOfRange(at, at + length.toInt())))
                    at += length.toInt()
                }
                5 -> at += 4
                else -> break
            }
        }
    }
}
