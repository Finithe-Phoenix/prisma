package dev.prismaemu.app

import android.app.Activity
import android.app.Instrumentation
import android.os.Bundle
import java.io.File

/** Runs only the bundled guests, using the same entry point as the buttons. */
class WineTest : Instrumentation() {
    private var mode = "version"

    override fun onCreate(arguments: Bundle?) {
        super.onCreate(arguments)
        mode = arguments?.getString("mode") ?: "version"
        start()
    }

    override fun onStart() {
        val data = Bundle()
        try {
            val context = targetContext
            val runner = WineRunner(context, { false }) { }
            val result = when (mode) {
                "persistent" -> {
                    val base = java.nio.file.Files.createTempDirectory(context.noBackupFilesDir.toPath(), "qa-").toFile()
                    try {
                        fun commands(vararg lines: String): String {
                            val deadline = android.os.SystemClock.elapsedRealtime() + 80000
                            val session = WineRunner(context, { android.os.SystemClock.elapsedRealtime() > deadline }) { }
                            session.workspace = WineWorkspace(base, true)
                            var text = ""
                            val shell = WineTerminal { text = it }
                            session.terminal = shell
                            for (line in lines) check(shell.send(line))
                            check(shell.send("exit"))
                            session.run("terminal", 1, null, "")
                            return text
                        }
                        commands("cd /d C:\\Prisma", "echo México>prueba.txt",
                            "reg add HKCU\\Software\\PrismaTest /v Prueba /d confirmado /f")
                        val workspace = WineWorkspace(base, true)
                        check(workspace.initialized()) { "Missing persistent prefix" }
                        check(File(workspace.drive, "Prisma/prueba.txt").isFile)
                        val document = File(workspace.drive, "Prisma/prueba.txt")
                        check(WineTerminal.decode(document.readBytes(), document.length().toInt()).trim() == "México")
                        context.assets.open("pixels.exe").use { workspace.importProgram(it, "Pix.exe") { false } }
                        val reopened = WineWorkspace(base, true)
                        check(reopened.programs() == listOf("Pix.exe"))
                        check(WineFiles.graphical(reopened.file("Pix.exe")))
                        val text = commands("cd /d C:\\", "dir /b", "cd Prisma", "type prueba.txt",
                            "dir /b Apps", "reg query HKCU\\Software\\PrismaTest /v Prueba")
                        for (expected in listOf("windows", "México", "Pix.exe", "confirmado")) {
                            check(text.contains(expected, true)) { "Missing $expected in ${text.takeLast(500)}" }
                        }
                        check(File(context.filesDir, "report.txt").readText().contains("1 reused"))
                        "Windows, file, app and registry survived two cmd.exe sessions"
                    } finally {
                        WineFiles.remove(base)
                    }
                }
                "window" -> {
                    val imported = File(context.noBackupFilesDir, "test-window.exe")
                    var clicked = false
                    var painted = false
                    val deadline = android.os.SystemClock.elapsedRealtime() + 90000
                    val session = WineRunner(context, { android.os.SystemClock.elapsedRealtime() > deadline }) { }
                    val display = WineDisplay { frame ->
                        val image = frame.bitmap
                        check(image.width == 640 && image.height == 384)
                        val rgb = image.getPixel(34, 32) and 0xffffff
                        if (!clicked && rgb == 0x74bff3) {
                            clicked = true
                            session.display!!.send(frame, 34, 32)
                        } else if (clicked && !painted && rgb == 0xfa6373) {
                            painted = true
                            session.display!!.send(frame, close = true)
                        }
                    }
                    session.display = display
                    try {
                        context.assets.open("pixels.exe").use { input ->
                            WineFiles.importConsole(input, imported) { false }
                        }
                        session.run("run", 1, imported, "")
                        check(clicked && painted && display.frameCount() >= 2)
                        check(!File(context.noBackupFilesDir, "prefix").exists())
                        "GDI paint, click, repaint and close OK"
                    } finally {
                        imported.delete()
                    }
                }
                "version" -> runner.run("version", 1, null, "")
                "cycles" -> runner.run("version", 3, null, "")
                "cmd" -> runner.run("cmd", 1, null, "").also {
                    check(it.contains("Windows", ignoreCase = true))
                }
                "file" -> {
                    val file = File(context.noBackupFilesDir, "wine/oh-my-posh.exe")
                    val imported = File(context.noBackupFilesDir, "test-import.exe")
                    try {
                        file.inputStream().use { input -> WineFiles.importConsole(input, imported) { false } }
                        runner.run("run", 1, imported, "version").also { check(it.endsWith("30.6.3")) }
                    } finally {
                        imported.delete()
                    }
                }
                "console", "failure" -> {
                    val imported = File(context.noBackupFilesDir, "test-console.exe")
                    try {
                        getContext().assets.open("console.exe").use { input ->
                            WineFiles.importConsole(input, imported) { false }
                        }
                        WineFiles.verify(imported, "daa063e96496c8446e5335848d2dab1b26c882cccd6cb680aafc5214b1bd31be")
                        if (mode == "failure") {
                            val error = runCatching { runner.run("run", 1, imported, "!") }.exceptionOrNull()
                            check(error?.message?.contains("session guest=7 server=0") == true) { error.toString() }
                            check(error?.message?.contains("PRISMA FAIL") == true)
                            check(!File(context.noBackupFilesDir, "prefix").exists())
                            "exit=7 stderr OK"
                        } else {
                            runner.run("run", 1, imported, "").also { check(it.endsWith("PRISMA X64!")) }
                        }
                    } finally {
                        imported.delete()
                    }
                }
                "cancel" -> {
                    var start = 0L
                    val cancellable = WineRunner(context, {
                        start > 0 && android.os.SystemClock.elapsedRealtime() - start > 800
                    }) { if (it.contains("iniciando Wine")) start = android.os.SystemClock.elapsedRealtime() }
                    val failure = runCatching { cancellable.run("version", 1, null, "") }.exceptionOrNull()
                    check(failure?.message == "Cancelado")
                    check(!File(context.noBackupFilesDir, "prefix").exists())
                    "cancelled and closed"
                }
                else -> error("Unsupported mode")
            }
            data.putString("result", result)
            finish(Activity.RESULT_OK, data)
        } catch (error: Throwable) {
            data.putString("failure", error.toString().take(700))
            finish(Activity.RESULT_CANCELED, data)
        }
    }
}
