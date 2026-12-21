package dev.prismaemu.app

import android.graphics.Bitmap
import java.io.File
import java.nio.ByteBuffer
import java.nio.ByteOrder
import java.util.concurrent.ArrayBlockingQueue

internal data class WineFrame(val hwnd: Int, val left: Int, val top: Int, val bitmap: Bitmap)

internal class WineDisplay(private val onFrame: (WineFrame) -> Unit) {
    private val pending = ArrayBlockingQueue<ByteArray>(16)
    private var shown = 0

    fun send(frame: WineFrame, x: Int = 0, y: Int = 0, close: Boolean = false) {
        val message = ByteBuffer.allocate(16).order(ByteOrder.LITTLE_ENDIAN)
            .putInt(frame.hwnd).putInt(if (close) 1 else 0)
            .putInt(x - frame.left).putInt(y - frame.top).array()
        if (close) pending.clear()
        pending.offer(message)
    }

    // All file access stays on WineRunner's I/O thread. Atomic renames publish complete frames.
    fun poll(prefix: File) {
        val input = File(prefix, "input")
        if (!input.exists()) pending.poll()?.let { event ->
            val tmp = File(prefix, "input.tmp")
            tmp.writeBytes(event)
            check(tmp.renameTo(input))
        }
        val ready = File(prefix, "frame")
        if (!ready.isFile) return
        val file = File(prefix, "current")
        if (!ready.renameTo(file)) return
        try {
            file.inputStream().use { stream ->
                val header = ByteArray(24)
                java.io.DataInputStream(stream).readFully(header)
                val fields = ByteBuffer.wrap(header).order(ByteOrder.LITTLE_ENDIAN)
                check(fields.int == 0x31494447)
                val hwnd = fields.int
                val width = fields.int
                val height = fields.int
                val left = fields.int
                val top = fields.int
                check(validSize(width, height, file.length()))
                val pixels = IntArray(width * height)
                val row = ByteArray(width * 4)
                val ints = ByteBuffer.wrap(row).order(ByteOrder.LITTLE_ENDIAN).asIntBuffer()
                val data = java.io.DataInputStream(stream.buffered(65536))
                for (y in 0 until height) {
                    data.readFully(row)
                    ints.rewind()
                    ints.get(pixels, y * width, width)
                }
                for (i in pixels.indices) pixels[i] = pixels[i] or (0xff shl 24)
                val image = Bitmap.createBitmap(pixels, width, height, Bitmap.Config.ARGB_8888)
                shown++
                onFrame(WineFrame(hwnd, left, top, image))
            }
        } finally {
            file.delete()
        }
    }

    fun reset() { pending.clear(); shown = 0 }
    fun frameCount() = shown

    companion object {
        fun validSize(w: Int, h: Int, bytes: Long) = w in 16..4096 && h in 16..4096 &&
            w * h <= 4194304 && bytes == 24L + w * h * 4L
    }
}
