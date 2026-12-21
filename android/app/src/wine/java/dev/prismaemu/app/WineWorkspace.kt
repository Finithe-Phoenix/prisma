package dev.prismaemu.app

import java.io.File
import java.io.InputStream
import java.nio.file.Files

internal class WineWorkspace(private val base: File, val persistent: Boolean) {
    val prefix = File(base, if (persistent) "windows" else "prefix")
    val drive = File(prefix, "drive_c")
    val home = File(prefix, "home")
    private val prisma = File(drive, "Prisma")
    private val apps = File(prisma, "Apps")
    private val appDirectories = listOf(prefix, drive, prisma, apps)
    private val stamp = File(prefix, ".initialized")

    fun prepare() {
        for (dir in appDirectories + listOf(home, File(prefix, "dosdevices"))) {
            check(!Files.isSymbolicLink(dir.toPath()) && (dir.isDirectory || dir.mkdir())) {
                "No se pudo abrir ${dir.name}. Se conservan los datos."
            }
        }
        clearExchange()
    }

    fun initialized(): Boolean = stamp.isFile && File(prefix, "system.reg").isFile &&
        File(prefix, "user.reg").isFile && File(drive, "windows/system32/cmd.exe").isFile

    fun markInitialized() {
        val tmp = File(prefix, ".initialized.tmp")
        Files.deleteIfExists(tmp.toPath())
        tmp.writeText("1")
        check(tmp.renameTo(stamp))
    }

    fun programs(): List<String> {
        // Android may normalize the app data path. Reject links below our private base.
        if (appDirectories.any { Files.isSymbolicLink(it.toPath()) || !it.isDirectory }) return emptyList()
        return apps.listFiles().orEmpty().filter {
            it.isFile && !Files.isSymbolicLink(it.toPath()) && it.extension.equals("exe", true)
        }.map { it.name }.sortedWith(String.CASE_INSENSITIVE_ORDER)
    }

    fun file(name: String): File {
        require(name in programs()) { "El programa ya no está disponible. Vuelve a importarlo." }
        return File(apps, name)
    }

    fun importProgram(input: InputStream, label: String, cancelled: () -> Boolean): String {
        prepare()
        val baseName = label.substringBeforeLast('.').replace(Regex("""[^a-zA-Z0-9 _.-]"""), "_")
            .trim(' ', '.').take(72).ifEmpty { "program" }
        val stem = if (Regex("(?i)(CON|PRN|AUX|NUL|COM[1-9]|LPT[1-9])").matches(baseName.substringBefore('.'))) {
            "_$baseName"
        } else baseName
        val existing = apps.list().orEmpty().map { it.lowercase() }.toSet()
        var name = "$stem.exe"
        var index = 1
        while (name.lowercase() in existing) name = "$stem-${++index}.exe"
        WineFiles.importConsole(input, File(apps, name), cancelled)
        return name
    }

    fun clearExchange() {
        for (name in listOf("current", "input", "input.tmp", "frame")) {
            Files.deleteIfExists(File(prefix, name).toPath())
        }
        prefix.listFiles()?.filter { it.name.matches(Regex("frame-[A-Za-z0-9]{6}")) }?.forEach {
            Files.deleteIfExists(it.toPath())
        }
    }

    fun finish() {
        if (persistent) clearExchange() else WineFiles.remove(prefix)
    }
}
