package dev.prismaemu.app

import android.content.Context
import android.os.SystemClock
import android.system.Os
import java.io.File
import java.util.concurrent.TimeUnit

internal class WineRunner(
    private val context: Context,
    private val cancelled: () -> Boolean,
    private val progress: (String) -> Unit,
) {
    var display: WineDisplay? = null
    private val root = File(context.noBackupFilesDir, "wine")
    private val prefix = File(context.noBackupFilesDir, "prefix")
    private val native = context.applicationInfo.nativeLibraryDir
    private val report = File(context.filesDir, "report.txt")
    private val guestHash = "770c11d133ce635f2412aeb0c1cdd6dd679021eda68beb51213848d8a5c863f6"
    private val dllHash = "138a77938597b43e1c305de598a2b3ccbfe735c5c492bdd02b6a83d1c1b94e86"

    private fun update(text: String) {
        check(!cancelled()) { "Cancelado" }
        File(context.filesDir, "progress.txt").writeText(text)
        progress(text)
    }

    private fun process(i: Int, action: String, arg: String = ""): String {
        val screen = if (action == "run") display else null
        val init = action == "init"
        val wait = action == "wait"
        val command = if (wait) {
            listOf("$native/libpw_ld.so", "$native/libpw_server.so", "-w")
        } else {
            listOf("$native/libpw_launch.so", action) + listOf(arg).filter { it.isNotEmpty() }
        }
        val builder = ProcessBuilder(command).directory(root)
        builder.environment().apply {
            clear()
            put("PATH", "/system/bin")
            put("HOME", "$root/home")
            put("TMPDIR", "$root/home")
            put("USER", "prisma")
            put("LOGNAME", "prisma")
            put("LC_ALL", "C")
            put("LD_LIBRARY_PATH", "$root/glibc:$root/lib/wine/aarch64-unix")
            if (screen != null) put("PRISMA_WINDOW", "1")
            put("PRISMA_ROOT", root.path)
            put("PRISMA_NLS", "$root/share/wine/nls")
            put("PRISMA_LD", "$native/libpw_ld.so")
            put("PRISMA_SERVER", "$native/libpw_server.so")
            put("PRISMA_WINE", "$native/libpw_wine.so")
            put("WINEPREFIX", prefix.path)
            put("WINELOADERNOEXEC", "1")
            put("PRISMA_WINE_NO_PRELOAD_RESERVE", "1")
            put("GOMAXPROCS", "1")
            put("GODEBUG", "asyncpreemptoff=1")
            put("WINEDEBUG", if (action == "version") "err+all,warn+all,trace+loaddll" else "err+all")
            if (!init && !wait) put("WINEDLLOVERRIDES", "xtajit64=n")
        }
        val out = File(context.filesDir, "$i.$action.stdout")
        val err = File(context.filesDir, "$i.$action.stderr")
        val start = SystemClock.elapsedRealtime()
        val limit = if (wait) 10000 else if (init) 150000 else 450000
        check(!cancelled()) { "Cancelado" }
        val child = builder.redirectOutput(out).redirectError(err).start()
        try {
            child.outputStream.close()
            while (!child.waitFor(if (screen != null) 40L else 200L, TimeUnit.MILLISECONDS)) {
                screen?.poll(prefix)
                check(!cancelled()) { "Cancelado" }
                check((screen != null && screen.frameCount() > 0) || SystemClock.elapsedRealtime() - start < limit) { "Tiempo agotado en $action" }
                check(out.length() + err.length() < 8388608) { "Salida demasiado grande" }
            }
        } finally {
            if (child.isAlive) {
                child.destroy()
                if (!child.waitFor(12, TimeUnit.SECONDS)) child.destroyForcibly().waitFor()
            }
            child.inputStream.close()
            child.errorStream.close()
            report.appendText("$i $action exit=${child.exitValue()} ms=${SystemClock.elapsedRealtime() - start}\n")
        }
        check(out.length() + err.length() < 8388608) { "Salida demasiado grande" }
        val stderr = err.readText()
        val stdout = out.readText()
        check(child.exitValue() == 0 && (wait || stderr.lineSequence().lastOrNull { it.isNotBlank() } == "session guest=0 server=0")) {
            "$action · código ${child.exitValue()}\n${stdout.take(400)}\n${stderr.takeLast(480)}"
        }
        if (action == "cmd") {
            check(stdout.contains("Microsoft Windows")) { "cmd.exe no informó la versión" }
        }
        if (action == "version") {
            check(stdout == "30.6.3\n") { "Versión inesperada" }
            check(Regex("""trace:loaddll:.*loaded.*xtajit64\.dll".*: native\s*$""", RegexOption.IGNORE_CASE)
                .let { trace -> stderr.lineSequence().any { trace.containsMatchIn(it) } }) { "Falta xtajit64 nativo" }
            check(!Regex("""prisma-(error:|trace:|progress|failure)|fatal error:|panic:|:err:|wine client error|must be installed""",
                RegexOption.IGNORE_CASE).containsMatchIn(stderr)) { "Error del motor en $i.$action.stderr" }
            report.appendText("$i stdout=30.6.3 LF provider=native guest=0 server=0\n")
        }
        return stdout.trim().take(4096)
    }

    fun run(action: String, cycles: Int, selected: File?, arg: String): String {
        report.writeText("source=apk uid=${Os.getuid()} action=$action cycles=$cycles\n")
        try {
            WineFiles.remove(prefix)
            WineFiles.install(context, root, ::update)
            check(root.usableSpace >= 1_000_000_000L) { "Se necesita 1 GB libre para ejecutar Wine" }
            val results = mutableListOf<String>()
            for (i in 1..cycles) {
                update("Ciclo $i de $cycles · verificando Prisma")
                check(OrchestratorJni.executionProbeAvailable &&
                    ProbeEvidence.single(OrchestratorJni.runExecutionProbe(), false).startsWith("REAL|")) {
                    "Falló la prueba de traducción x64"
                }
                report.appendText("$i control=42\n")
                val drive = File(prefix, "drive_c")
                val dll = File(drive, "windows/system32/xtajit64.dll")
                check(dll.parentFile!!.mkdirs() && File(prefix, "dosdevices").mkdir())
                Os.symlink("../drive_c", "$prefix/dosdevices/c:")
                Os.symlink(root.path, "$prefix/dosdevices/z:")
                File(root, "xtajit64.dll").copyTo(dll)
                val posh = File(root, "oh-my-posh.exe").copyTo(File(drive, "oh-my-posh.exe"))
                fun verify() {
                    WineFiles.verify(dll, dllHash)
                    WineFiles.verify(posh, guestHash)
                }
                verify()
                update("Ciclo $i de $cycles · iniciando Wine")
                process(i, "init")
                verify()
                val guest = File(drive, "program.exe")
                if (action == "pixels") {
                    context.assets.open("pixels.exe").use { input ->
                        guest.outputStream().use { input.copyTo(it) }
                    }
                } else if (action == "run") {
                    requireNotNull(selected).copyTo(guest)
                }
                val graphical = guest.isFile && WineFiles.graphical(guest)
                if (!graphical) display = null
                update("Ciclo $i de $cycles · ejecutando en la tableta")
                val text = process(i, if (action == "pixels") "run" else action, arg)
                if (graphical) {
                    val count = display?.frameCount() ?: 0
                    report.appendText("frames=$count\n")
                    check(count > 0) { "El programa terminó sin mostrar una ventana GDI" }
                }
                process(i, "wait")
                verify()
                WineFiles.remove(prefix)
                report.appendText("$i clean\n")
                results += "$i/$cycles  ·  ${text.ifEmpty { "Salida 0" }}"
            }
            report.appendText("PASS\n")
            return results.joinToString("\n")
        } catch (error: Exception) {
            report.appendText("FAIL ${error.message?.take(600)}\n")
            throw error
        } finally {
            WineFiles.remove(prefix)
        }
    }
}
