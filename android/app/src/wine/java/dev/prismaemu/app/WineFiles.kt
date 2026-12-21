package dev.prismaemu.app

import android.content.Context
import android.system.Os
import java.io.File
import java.io.RandomAccessFile
import java.nio.file.Files
import java.nio.file.FileVisitResult
import java.nio.file.Path
import java.nio.file.SimpleFileVisitor
import java.nio.file.attribute.BasicFileAttributes
import java.security.MessageDigest
import java.util.zip.ZipInputStream

internal object WineFiles {
    // A Wine prefix contains drive links. Never descend into their targets.
    fun remove(file: File) {
        if (!Files.exists(file.toPath(), java.nio.file.LinkOption.NOFOLLOW_LINKS)) return
        Files.walkFileTree(file.toPath(), object : SimpleFileVisitor<Path>() {
            override fun visitFile(path: Path, attrs: BasicFileAttributes): FileVisitResult {
                Files.delete(path)
                return FileVisitResult.CONTINUE
            }

            override fun postVisitDirectory(path: Path, exc: java.io.IOException?): FileVisitResult {
                if (exc != null) throw exc
                Files.delete(path)
                return FileVisitResult.CONTINUE
            }
        })
    }

    fun verify(file: File, expected: String) {
        val hash = MessageDigest.getInstance("SHA-256")
        file.inputStream().use {
            val buf = ByteArray(131072)
            while (true) {
                val n = it.read(buf)
                if (n < 0) break
                hash.update(buf, 0, n)
            }
        }
        check(hash.digest().joinToString("") { "%02x".format(it) } == expected) {
            "Contenido inesperado en ${file.name}"
        }
    }

    fun importConsole(input: java.io.InputStream, program: File, cancelled: () -> Boolean) {
        val tmp = File.createTempFile("import-", ".tmp", program.parentFile)
        try {
            tmp.outputStream().use { out ->
                val buf = ByteArray(65536)
                var size = 0L
                while (true) {
                    check(!cancelled()) { "Cancelado" }
                    val n = input.read(buf)
                    if (n < 0) break
                    size += n
                    require(size <= 128L * 1024 * 1024) { "Máximo 128 MiB" }
                    out.write(buf, 0, n)
                }
            }
            require(console(tmp) || graphical(tmp)) { "Elige un EXE x64 de Windows, gráfico o de consola" }
            check(tmp.renameTo(program))
        } finally {
            tmp.delete()
        }
    }

    fun console(file: File) = peSubsystem(file, 3)
    fun graphical(file: File) = peSubsystem(file, 2)

    private fun peSubsystem(file: File, subsystem: Int): Boolean = RandomAccessFile(file, "r").use { input ->
        if (input.length() < 160 || input.readUnsignedShort() != 0x4d5a) return false
        input.seek(60)
        val pe = Integer.reverseBytes(input.readInt()).toLong()
        if (pe < 64 || pe + 94 > input.length()) return false
        input.seek(pe)
        if (input.readInt() != 0x50450000 || input.readUnsignedShort() != 0x6486) return false
        input.seek(pe + 20)
        fun word() = java.lang.Short.reverseBytes(input.readShort()).toInt() and 65535
        val optional = word()
        if (optional < 70 || pe + 24 + optional > input.length()) return false
        if (word() and 0x2002 != 2 || word() != 0x20b) return false
        input.seek(pe + 92)
        word() == subsystem
    }

    fun install(context: Context, root: File, update: (String) -> Unit) {
        val version = context.assets.open("wine-id.txt").bufferedReader().use { it.readLine() }
        val stamp = File(root, ".version")
        if (!stamp.isFile || stamp.readText() != version) {
            remove(root)
            check(root.mkdirs())
            check(root.usableSpace > 4_000_000_000L) { "Se necesitan 4 GB libres para preparar Wine" }
            ZipInputStream(context.assets.open("wine.zip").buffered(262144)).use { zip ->
                var total = 0L
                var count = 0
                val buf = ByteArray(131072)
                while (true) {
                    val entry = zip.nextEntry ?: break
                    check(entry.name.split('/').none { it == "" || it == "." || it == ".." })
                    val dest = File(root, entry.name)
                    dest.parentFile!!.mkdirs()
                    check(dest.createNewFile())
                    dest.outputStream().use { out ->
                        while (true) {
                            val n = zip.read(buf)
                            if (n < 0) break
                            total += n
                            check(total <= 3_000_000_000L)
                            out.write(buf, 0, n)
                        }
                    }
                    if (count++ % 32 == 0) update("Preparando Wine · ${total / 1048576} MiB")
                }
                check(count > 0 && File(root, "share/wine/wine.inf").isFile)
            }
            stamp.writeText(version)
        }
        File(root, "home").mkdirs()
        // Android moves the native library directory on every APK replacement.
        context.assets.open("wine-libs.txt").bufferedReader().useLines { lines ->
            lines.forEach { line ->
                val (sub, name) = line.split(' ')
                val link = File(root, sub)
                link.parentFile!!.mkdirs()
                Files.deleteIfExists(link.toPath())
                val library = File(context.applicationInfo.nativeLibraryDir, name)
                check(library.isFile) { "Falta $name" }
                Os.symlink(library.path, link.path)
            }
        }
    }
}
