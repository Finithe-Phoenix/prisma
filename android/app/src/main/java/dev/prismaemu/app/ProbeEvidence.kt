package dev.prismaemu.app

internal object ProbeEvidence {
    private const val CONTROL_SHA = "25963fe7e707ad83baf3f51a98c1564361fd0518e742c415c9f71a9a971ae6c7"
    private const val POSH_SHA = "770c11d133ce635f2412aeb0c1cdd6dd679021eda68beb51213848d8a5c863f6"
    private const val POSH = "BOOTSTRAP|host=aarch64|instructions=18|stop=before-cpuid|sha256=$POSH_SHA"
    private val control = Regex(
        "REAL\\|guest=x86_64-pe\\|host=aarch64\\|entry=0x140001000\\|guest_bytes=12" +
            "\\|arm64_bytes=([1-9][0-9]{0,5})\\|exit=42\\|sha256=$CONTROL_SHA",
    )

    fun useWorker(debug: Boolean, probe: Boolean, abi: String?) =
        debug && !probe && abi == "x86_64"

    private fun validControl(report: String): Boolean {
        val size = control.matchEntire(report)?.groupValues?.get(1)?.toInt() ?: return false
        return size % 4 == 0
    }

    fun single(report: String, desktop: Boolean): String {
        val source = if (desktop) "desktop-qemu" else "android-jni"
        return when {
            validControl(report) -> "$report|source=$source"
            report.startsWith("UNAVAILABLE|") -> "UNAVAILABLE|source=$source"
            else -> "FAILED|source=$source|stage=control"
        }
    }

    fun cycles(runControl: () -> String, runPosh: () -> String): String {
        val source = "source=android-jni"
        repeat(3) { completed ->
            val check = runControl()
            if (!validControl(check)) return "FAILED|$source|cycles=$completed/3|stage=control"
            val result = runPosh()
            if (result != POSH) {
                val stage = result.substringAfter("FAILED|stage=", "")
                    .takeIf { it.matches(Regex("[a-z]{1,16}")) } ?: "bootstrap"
                return "FAILED|$source|cycles=$completed/3|stage=$stage"
            }
        }
        return "BOOTSTRAP|$source|cycles=3/3|control_exit=42|instructions=18|stop=before-cpuid" +
            "|version_command=pending|sha256=$POSH_SHA"
    }
}
