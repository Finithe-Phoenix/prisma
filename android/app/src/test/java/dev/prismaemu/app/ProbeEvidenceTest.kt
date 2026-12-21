package dev.prismaemu.app

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class ProbeEvidenceTest {
    private val control = "REAL|guest=x86_64-pe|host=aarch64|entry=0x140001000|guest_bytes=12|" +
        "arm64_bytes=100|exit=42|sha256=25963fe7e707ad83baf3f51a98c1564361fd0518e742c415c9f71a9a971ae6c7"
    private val posh = "BOOTSTRAP|host=aarch64|instructions=18|stop=before-cpuid|" +
        "sha256=770c11d133ce635f2412aeb0c1cdd6dd679021eda68beb51213848d8a5c863f6"

    @Test fun onlyDebugDesktopMayUseWorker() {
        assertTrue(ProbeEvidence.useWorker(true, false, "x86_64"))
        assertFalse(ProbeEvidence.useWorker(true, true, "x86_64"))
        assertFalse(ProbeEvidence.useWorker(true, false, "arm64-v8a"))
        assertFalse(ProbeEvidence.useWorker(false, false, "x86_64"))
        assertFalse(ProbeEvidence.useWorker(true, false, null))
        assertTrue(ProbeEvidence.single(control, true).endsWith("source=desktop-qemu"))
    }

    @Test fun threePairsProveOnlyThePrefix() {
        val order = StringBuilder()
        val report = ProbeEvidence.cycles({ order.append('C'); control }, { order.append('P'); posh })
        assertEquals("CPCPCP", order.toString())
        assertTrue(report.startsWith("BOOTSTRAP|source=android-jni|cycles=3/3"))
        assertTrue(report.contains("version_command=pending"))
    }

    @Test fun rejectUnexpectedOrDesktopControlBeforeStartingPosh() {
        for (bad in listOf("REAL|", "UNAVAILABLE|stage=jni", control.dropLast(1), "$control|source=desktop-qemu",
            control.replace("exit=42", "exit=0"), control.replace("bytes=100", "bytes=0"))) {
            val report = ProbeEvidence.cycles({ bad }, { error("must not run") })
            assertTrue(report.startsWith("FAILED|"))
        }
    }

    @Test fun partialOrMismatchedPoshNeverCountsAsSuccess() {
        for (bad in listOf(control, posh.dropLast(1), posh.replace("18|", "17|"), "FAILED|stage=memory")) {
            var calls = 0
            val report = ProbeEvidence.cycles({ control }, { if (++calls == 2) bad else posh })
            assertEquals(2, calls)
            assertTrue(report.startsWith("FAILED|source=android-jni|cycles=1/3"))
        }
    }
}
