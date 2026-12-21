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
    var workspace = WineWorkspace(context.noBackupFilesDir, false)
    var terminal: WineTerminal? = null
    private val prefix get() = workspace.prefix
    private var executable: String? = null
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
        val shell = if (action == "terminal") requireNotNull(terminal) else null
        val init = action == "init"
        val wait = action == "wait"
        val command = if (wait) {
            listOf("$native/libpw_ld.so", "$native/libpw_server.so", "-w")
        } else {
            listOf("$native/libpw_launch.so", action) + listOf(arg).filter { it.isNotEmpty() }
        }
        val builder = ProcessBuilder(command).directory(if (shell != null || action == "run") workspace.drive else root)
        builder.environment().apply {
            clear()
            put("PATH", "/system/bin")
            put("HOME", workspace.home.path)
            put("TMPDIR", "$root/home")
            put("USER", "prisma")
            put("LOGNAME", "prisma")
            put("LC_ALL", "C")
            put("LD_LIBRARY_PATH", "$root/glibc:$root/lib/wine/aarch64-unix")
            if (screen != null) put("PRISMA_WINDOW", "1")
            if (action == "run") executable?.let { put("PRISMA_EXE", it) }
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
            put("WINEDEBUG", if (action == "version") "err+all,warn+all,trace+loaddll" else if (shell != null) "-all" else "err+all")
            if (!init && !wait) put("WINEDLLOVERRIDES", "xtajit64=n")
        }
        val out = File(context.filesDir, "$i.$action.stdout")
        val err = File(context.filesDir, "$i.$action.stderr")
        val start = SystemClock.elapsedRealtime()
        val limit = if (wait) 10000 else if (init) 150000 else 450000
        check(!cancelled()) { "Cancelado" }
        if (shell == null) builder.redirectOutput(out).redirectError(err)
        val child = builder.start()
        try {
            if (shell == null) child.outputStream.close() else shell.start(child)
            while (!child.waitFor(if (screen != null || shell != null) 40L else 200L, TimeUnit.MILLISECONDS)) {
                shell?.pump(child)
                screen?.poll(prefix)
                check(!cancelled()) { "Cancelado" }
                check(shell != null || (screen != null && screen.frameCount() > 0) || SystemClock.elapsedRealtime() - start < limit) { "Tiempo agotado en $action" }
                if (shell == null) check(out.length() + err.length() < 8388608) { "Salida demasiado grande" }
            }
            shell?.pump(child, true)
        } finally {
            if (child.isAlive) {
                child.destroy()
                if (!child.waitFor(12, TimeUnit.SECONDS)) child.destroyForcibly().waitFor()
            }
            shell?.stop()
            child.outputStream.close()
            child.inputStream.close()
            child.errorStream.close()
            report.appendText("$i $action exit=${child.exitValue()} ms=${SystemClock.elapsedRealtime() - start}\n")
        }
        if (shell != null) {
            check(shell.serverClosed()) { "El servidor de Wine no confirmó el cierre" }
            return "Terminal cerrada · código ${child.exitValue()}"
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

    private fun ensureDrive(i: Int) {
        workspace.prepare()
        val drive = workspace.drive
        val dll = File(drive, "windows/system32/xtajit64.dll")
        check(dll.parentFile!!.isDirectory || dll.parentFile!!.mkdirs())
        fun link(target: String, letter: String) {
            val path = File(prefix, "dosdevices/$letter:")
            if (java.nio.file.Files.isSymbolicLink(path.toPath())) {
                check(path.canonicalFile == File(path.parentFile, target).let {
                    if (File(target).isAbsolute) File(target) else it
                }.canonicalFile) { "Unidad $letter inesperada" }
            } else {
                Os.symlink(target, path.path)
            }
        }
        link("../drive_c", "c")
        link(root.path, "z")
        fun provision(source: File, dest: File) {
            if (!dest.exists()) {
                val tmp = File.createTempFile("setup-", ".tmp", dest.parentFile)
                try {
                    source.copyTo(tmp, overwrite = true)
                    check(tmp.renameTo(dest))
                } finally {
                    tmp.delete()
                }
            }
        }
        provision(File(root, "xtajit64.dll"), dll)
        val posh = File(drive, "oh-my-posh.exe")
        provision(File(root, "oh-my-posh.exe"), posh)
        WineFiles.verify(dll, dllHash)
        if (!workspace.persistent) WineFiles.verify(posh, guestHash)
        if (!workspace.initialized()) {
            update("Ciclo $i · iniciando Wine")
            process(i, "init")
            WineFiles.verify(dll, dllHash)
            if (workspace.persistent) {
                process(i, "wait")
                workspace.markInitialized()
            }
        } else report.appendText("$i reused\n")
        if (!workspace.persistent) WineFiles.verify(posh, guestHash)
    }

    fun run(action: String, cycles: Int, selected: File?, arg: String): String {
        require(!workspace.persistent || (cycles == 1 && action != "version"))
        report.writeText("source=apk uid=${Os.getuid()} action=$action cycles=$cycles\n")
        try {
            if (!workspace.persistent) WineFiles.remove(prefix)
            WineFiles.install(context, root, ::update)
            check(root.usableSpace >= 1_000_000_000L) { "Se necesita 1 GB libre para ejecutar Wine" }
            val results = mutableListOf<String>()
            for (i in 1..cycles) {
                update("Verificando Prisma · $i/$cycles")
                check(OrchestratorJni.executionProbeAvailable &&
                    ProbeEvidence.single(OrchestratorJni.runExecutionProbe(), false).startsWith("REAL|")) {
                    "Falló la prueba de traducción x64"
                }
                report.appendText("$i control=42\n")
                ensureDrive(i)
                val drive = workspace.drive
                val guest = when (action) {
                    "pixels" -> {
                        val file = File(drive, "Prisma/Pixels.exe")
                        if (!file.exists()) {
                            val tmp = File.createTempFile("pixels-", ".tmp", file.parentFile)
                            try {
                                context.assets.open("pixels.exe").use { input ->
                                    tmp.outputStream().use { input.copyTo(it) }
                                }
                                check(tmp.renameTo(file))
                            } finally {
                                tmp.delete()
                            }
                        }
                        WineFiles.verify(file, "8c57c5b10d3867b4ebfdf23695c786424a50c89f94a2b9dee9d8d040733de303")
                        file
                    }
                    "run" -> {
                        val file = requireNotNull(selected)
                        if (workspace.persistent) workspace.file(file.name) else file.copyTo(File(drive, "program.exe"))
                    }
                    else -> null
                }
                executable = guest?.let { "C:\\" + it.relativeTo(drive).path.replace('/', '\\') }
                val graphical = guest != null && WineFiles.graphical(guest)
                if (!graphical) display = null
                update(if (action == "terminal") "Terminal de Windows" else "Ejecutando en la tableta · $i/$cycles")
                val text = process(i, if (action == "pixels") "run" else action, arg)
                if (graphical) {
                    val count = display?.frameCount() ?: 0
                    report.appendText("frames=$count\n")
                    check(count > 0) { "El programa terminó sin mostrar una ventana GDI" }
                }
                process(i, "wait")
                WineFiles.verify(File(drive, "windows/system32/xtajit64.dll"), dllHash)
                if (!workspace.persistent) WineFiles.verify(File(drive, "oh-my-posh.exe"), guestHash)
                workspace.finish()
                report.appendText("$i clean\n")
                results += "$i/$cycles  ·  ${text.ifEmpty { "Salida 0" }}"
            }
            report.appendText("PASS\n")
            return results.joinToString("\n")
        } catch (error: Exception) {
            report.appendText("FAIL ${error.message?.take(600)}\n")
            throw error
        } finally {
            workspace.finish()
        }
    }
}
