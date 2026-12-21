package dev.prismaemu.app

import java.io.IOException
import java.io.InputStream
import java.util.concurrent.ArrayBlockingQueue

/** One cmd.exe, one input writer and a bounded in-memory transcript per session. */
internal class WineTerminal(
    private var listRoot: Boolean = false,
    private val update: (String) -> Unit,
) {
    private val input = ArrayBlockingQueue<String>(8)
    private val transcript = StringBuilder()
    private val buffer = ByteArray(8192)
    private val sent = ArrayBlockingQueue<String>(8)
    private var writer: Thread? = null
    @Volatile private var failed = false

    fun send(line: String): Boolean {
        if (line.length > 1024 || line.any { it < ' ' || (it.code > 126 && it !in EXTENDED) }) return false
        return input.offer(line)
    }

    fun start(process: Process) {
        val stream = process.outputStream
        writer = Thread({
            try {
                while (!Thread.currentThread().isInterrupted) {
                    val line = input.take()
                    sent.put(line)
                    stream.write(encode("$line\r\n"))
                    stream.flush()
                }
            } catch (_: InterruptedException) {
                Thread.currentThread().interrupt()
            } catch (_: IOException) {
                failed = true
            }
        }, "prisma-cmd-input").also { it.start() }
    }

    private fun read(stream: InputStream, done: Boolean): Boolean {
        var changed = false
        var remaining = if (done) Int.MAX_VALUE else 65536
        while (remaining > 0 && (done || stream.available() > 0)) {
            val n = stream.read(buffer)
            if (n <= 0) break
            changed = true
            transcript.append(decode(buffer, n))
            remaining -= n
            if (transcript.length > 65536) transcript.delete(0, transcript.length - 65536)
        }
        return changed
    }

    fun pump(process: Process, done: Boolean = false) {
        val length = transcript.length
        while (true) transcript.append(sent.poll() ?: break).append('\n')
        val echoed = length != transcript.length
        if (echoed) listRoot = false
        val stdout = read(process.inputStream, done)
        val stderr = read(process.errorStream, done)
        if (transcript.length > 65536) transcript.delete(0, transcript.length - 65536)
        if (listRoot && !done && transcript.endsWith("C:\\>", ignoreCase = true)) {
            listRoot = false
            if (input.isEmpty()) send("dir /a")
        }
        if (failed && !done && process.isAlive) error("Se cerró la entrada de la terminal")
        if (echoed || stdout || stderr || done) {
            val text = transcript.toString().replace("\r", "")
            update(if (done) text.substringBeforeLast("session guest=") else text)
        }
    }

    fun stop() {
        writer?.interrupt()
        writer?.join()
        writer = null
        input.clear()
        sent.clear()
    }

    fun serverClosed() = transcript.toString().trimEnd().endsWith("server=0")

    companion object {
        // Wine cmd uses OEM 437 for redirected handles in the bundled C locale.
        private const val EXTENDED = "ÇüéâäàåçêëèïîìÄÅÉæÆôöòûùÿÖÜ¢£¥₧ƒáíóúñÑªº¿⌐¬½¼¡«»░▒▓│┤╡╢╖╕╣║╗╝╜╛┐└┴┬├─┼╞╟╚╔╩╦╠═╬╧╨╤╥╙╘╒╓╫╪┘┌█▄▌▐▀αßΓπΣσµτΦΘΩδ∞φε∩≡±≥≤⌠⌡÷≈°∙·√ⁿ²■ "
        fun encode(line: String) = ByteArray(line.length) { index ->
            val c = line[index]
            (if (c.code < 128) c.code else 128 + EXTENDED.indexOf(c)).toByte()
        }
        fun decode(bytes: ByteArray, size: Int) = buildString(size) {
            repeat(size) {
                val n = bytes[it].toInt() and 255
                append(if (n < 128) n.toChar() else EXTENDED[n - 128])
            }
        }
    }
}
