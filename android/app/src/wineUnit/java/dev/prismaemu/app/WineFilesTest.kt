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
