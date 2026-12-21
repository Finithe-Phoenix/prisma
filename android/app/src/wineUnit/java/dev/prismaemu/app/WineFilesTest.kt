package dev.prismaemu.app

import java.io.File
import java.nio.ByteBuffer
import java.nio.ByteOrder
import java.nio.file.Files
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder

class WineFilesTest {
    @Test fun persistentDriveSurvivesCleanupAndDiagnostics() {
        val base = temp.newFolder()
        val daily = WineWorkspace(base, true)
        daily.prepare()
        val doc = File(daily.drive, "prueba.txt")
        doc.writeText("saved")
        File(daily.prefix, "frame").writeText("old")
        daily.finish()
        val test = WineWorkspace(base, false)
        test.prepare()
        test.finish()
        assertFalse(test.prefix.exists())
        assertFalse(File(daily.prefix, "frame").exists())
        assertTrue(doc.readText() == "saved")
        assertFalse(daily.initialized())
        daily.markInitialized()
        assertFalse(daily.initialized())
    }

    @Test fun restoresProgramsThroughPrivateBaseAliasButRejectsGuestDirectoryLinks() {
        val storage = temp.newFolder()
        val alias = File(temp.newFolder(), "private")
        Files.createSymbolicLink(alias.toPath(), storage.toPath())
        val daily = WineWorkspace(alias, true)
        daily.prepare()
        File(daily.drive, "Prisma/Apps/app.exe").writeText("sample")
        val reopened = WineWorkspace(alias, true)
        assertTrue(reopened.programs() == listOf("app.exe"))
        assertTrue(reopened.file("app.exe").readText() == "sample")
        val parent = File(daily.drive, "Prisma")
        val outside = File(storage, "other")
        assertTrue(parent.renameTo(outside))
        Files.createSymbolicLink(parent.toPath(), outside.toPath())
        assertTrue(reopened.programs().isEmpty())
        assertTrue(runCatching { reopened.file("app.exe") }.isFailure)
    }

    @Test fun shortcutRejectsMissingOrLinkedPrograms() {
        val daily = WineWorkspace(temp.newFolder(), true)
        daily.prepare()
        val file = File(daily.drive, "Prisma/Apps/Program.exe")
        file.writeText("test")
        assertTrue(daily.file(file.name) == file)
        assertTrue(file.delete())
        assertTrue(runCatching { daily.file(file.name) }.isFailure)
        Files.createSymbolicLink(file.toPath(), temp.newFile().toPath())
        assertTrue(runCatching { daily.file(file.name) }.isFailure)
    }

    @Test fun explicitSyncProtectsDivergentFiles() {
        assertTrue(SharedDocuments.change(null, "b", null) == SharedDocuments.Change.RECEIVE)
        assertTrue(SharedDocuments.change("a", null, "b") == SharedDocuments.Change.SEND)
        assertTrue(SharedDocuments.change("a", "a", null) == SharedDocuments.Change.SAME)
        assertTrue(SharedDocuments.change("a", "b", "a") == SharedDocuments.Change.RECEIVE)
        assertTrue(SharedDocuments.change("a", "b", "b") == SharedDocuments.Change.SEND)
        assertTrue(SharedDocuments.change("a", "b", null) == SharedDocuments.Change.CONFLICT)
        assertTrue(SharedDocuments.change("a", "b", "old") == SharedDocuments.Change.CONFLICT)
    }

    @Test fun terminalEncodingAndLimits() {
        val value = "dir C:\\México\\año\r\n"
        assertTrue(WineTerminal.decode(WineTerminal.encode(value), value.length) == value)
        val shell = WineTerminal {}
        assertFalse(shell.send("a\nb"))
        assertFalse(shell.send("a".repeat(1025)))
        assertFalse(shell.send("東京"))
        repeat(8) { assertTrue(shell.send("dir")) }
        assertFalse(shell.send("overflow"))
    }

    @Test fun importNamesAreIsolated() {
        val space = WineWorkspace(temp.newFolder(), true)
        val data = ByteBuffer.allocate(512).order(ByteOrder.LITTLE_ENDIAN)
            .putShort(0, 0x5a4d).putInt(60, 64).putInt(64, 0x4550)
            .putShort(68, 0x8664.toShort()).putShort(84, 240).putShort(86, 2)
            .putShort(88, 0x20b).putShort(156, 2).array()
        fun add(name: String) = space.importProgram(data.inputStream(), name) { false }
        assertTrue(add("Paint.exe") == "Paint.exe")
        assertTrue(add("paint.exe") == "paint-2.exe")
        assertTrue(add("NUL.exe") == "_NUL.exe")
        assertFalse(add("../test.exe").contains('/'))
        assertTrue(space.programs().size == 4)
        assertTrue(runCatching { space.file("../Paint.exe") }.isFailure)
    }
    @get:Rule val temp = TemporaryFolder()

    @Test fun removesPrefixWithoutWalkingDriveLinks() {
        val root = temp.newFolder()
        val external = temp.newFile()
        Files.createSymbolicLink(File(root, "z:").toPath(), external.parentFile.toPath())
        Files.createSymbolicLink(File(root, "c:").toPath(), root.toPath())
        WineFiles.remove(root)
        WineFiles.remove(root)
        assertFalse(root.exists())
        assertTrue(external.exists())
    }

    @Test fun invalidImportDoesNotReplaceAnEarlierSelection() {
        val file = temp.newFile()
        file.writeText("existing")
        for (stop in listOf(true, false)) {
            val attempt = runCatching {
                "invalid".byteInputStream().use { WineFiles.importConsole(it, file) { stop } }
            }
            assertTrue(attempt.isFailure)
            assertTrue(file.readText() == "existing")
            assertFalse(File(file.parent, "import.tmp").exists())
        }
    }

    @Test fun frameLimits() {
        assertTrue(WineDisplay.validSize(640, 384, 983064))
        assertFalse(WineDisplay.validSize(640, 384, 983063))
        assertFalse(WineDisplay.validSize(4096, 4096, 67108888))
        assertFalse(WineDisplay.validSize(-1, -1, 28))
    }

    @Test fun acceptsOnlyExecutableX64Headers() {
        val file = temp.newFile()
        val data = ByteBuffer.allocate(512).order(ByteOrder.LITTLE_ENDIAN)
            .putShort(0, 0x5a4d).putInt(60, 64).putInt(64, 0x4550)
            .putShort(68, 0x8664.toShort()).putShort(84, 240).putShort(86, 2)
            .putShort(88, 0x20b).putShort(156, 3).array()
        file.writeBytes(data)
        assertTrue(WineFiles.console(file))
        assertFalse(WineFiles.graphical(file))
        file.writeBytes(data.clone().also { it[156] = 2 })
        assertTrue(WineFiles.graphical(file))
        assertFalse(WineFiles.console(file))
        for (index in listOf(0, 60, 64, 68, 84, 86, 88, 156)) {
            file.writeBytes(data.clone().also { it[index] = 0 })
            assertFalse(WineFiles.console(file))
        }
        file.writeBytes(data.clone().also { it[87] = 0x20 })
        assertFalse(WineFiles.console(file))
        for (n in 0..327) {
            file.writeBytes(data.copyOf(n))
            assertFalse(WineFiles.console(file))
        }
    }
}
