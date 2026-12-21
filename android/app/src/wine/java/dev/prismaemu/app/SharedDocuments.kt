package dev.prismaemu.app

import android.content.Context
import android.net.Uri
import android.os.Bundle
import java.io.File
import java.nio.file.Files
import java.nio.file.LinkOption
import java.security.MessageDigest

internal object SharedDocuments {
    enum class Change { SAME, SEND, RECEIVE, CONFLICT }

    fun change(local: String?, remote: String?, previous: String?): Change = when {
        local == remote -> Change.SAME
        local == null -> Change.RECEIVE
        remote == null -> Change.SEND
        previous == local -> Change.RECEIVE
        previous == remote -> Change.SEND
        else -> Change.CONFLICT
    }

    private fun hash(bytes: ByteArray?) = bytes?.let { MessageDigest.getInstance("SHA-256").digest(it) }
    private fun key(bytes: ByteArray?) = hash(bytes)?.joinToString("") { "%02x".format(it) }

    private fun read(file: File): ByteArray? {
        val path = file.toPath()
        if (!Files.exists(path, LinkOption.NOFOLLOW_LINKS)) return null
        check(Files.isRegularFile(path, LinkOption.NOFOLLOW_LINKS) && file.length() <= 131072)
        return Files.newInputStream(path, LinkOption.NOFOLLOW_LINKS).use {
            val buf = ByteArray(131073)
            var count = 0
            while (count < buf.size) {
                val n = it.read(buf, count, buf.size - count)
                if (n < 0) break
                count += n
            }
            check(count <= 131072)
            buf.copyOf(count)
        }
    }

    fun sync(context: Context, workspace: WineWorkspace, stopped: () -> Boolean): String {
        val authority = Uri.parse("content://dev.prismaemu.linux.documents")
        val pm = context.packageManager
        check(pm.resolveContentProvider(requireNotNull(authority.authority), 0)?.packageName == "dev.prismaemu.linux" &&
            pm.checkSignatures(context.packageName, "dev.prismaemu.linux") == android.content.pm.PackageManager.SIGNATURE_MATCH) {
            "Instala la versión correspondiente de Prisma Linux."
        }
        fun call(method: String, name: String? = null, args: Bundle? = null): Bundle {
            val reply = requireNotNull(context.contentResolver.call(authority, method, name, args))
            reply.getString("error")?.let { error(it) }
            return reply
        }
        workspace.prepare()
        val dir = File(workspace.drive, "Compartido")
        check(!Files.isSymbolicLink(dir.toPath()) && (dir.isDirectory || dir.mkdir()))
        val prefs = context.getSharedPreferences("documents", Context.MODE_PRIVATE)
        val names = (dir.list().orEmpty().toSet() + requireNotNull(call("list").getStringArrayList("names")))
        check(names.size <= 128) { "Máximo 128 documentos" }
        val collisions = names.groupingBy { it.lowercase() }.eachCount()
        var sent = 0
        var received = 0
        val skipped = mutableListOf<String>()
        for (name in names.sorted()) {
            check(!stopped()) { "Cancelado" }
            try {
                check(name.matches(Regex("""[\p{L}\p{N} _.-]{1,96}""")) &&
                    !name.startsWith('.') && !name.endsWith('.') && !name.endsWith(' ') &&
                    collisions[name.lowercase()] == 1)
                val file = File(dir, name)
                val local = read(file)
                val remote = call("get", name).getByteArray("data")
                val id = key(name.toByteArray())!!
                val a = key(local)
                val b = key(remote)
                val version = when (change(a, b, prefs.getString(id, null))) {
                    Change.SAME -> a
                    Change.CONFLICT -> error("Dos cambios")
                    Change.SEND -> {
                        call("put", name, Bundle().apply {
                            putByteArray("data", requireNotNull(local))
                            putByteArray("previous", hash(remote))
                        })
                        sent++
                        a
                    }
                    Change.RECEIVE -> {
                        val tmp = File.createTempFile(".incoming-", ".tmp", dir)
                        try {
                            tmp.outputStream().use { out -> out.write(requireNotNull(remote)); out.fd.sync() }
                            check(key(read(file)) == a && tmp.renameTo(file))
                        } finally { tmp.delete() }
                        received++
                        b
                    }
                }
                check(prefs.edit().putString(id, version).commit())
            } catch (_: Exception) {
                skipped += name
            }
        }
        val extra = if (skipped.isEmpty()) "" else "\nRevisar cambios, nombres o tamaño · " + skipped.take(5).joinToString()
        return "A Linux · $sent    A Windows · $received    Omitidos · ${skipped.size}$extra"
    }
}
