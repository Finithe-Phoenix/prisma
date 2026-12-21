package dev.prismaemu.app

import android.content.Context
import android.os.Build
import android.util.AtomicFile
import java.io.DataInputStream
import java.io.File
import java.io.IOException
import java.net.HttpURLConnection
import java.net.URL

object ExecutionProbeClient {
    private const val EMULATOR_WORKER_URL = "http://10.0.2.2:8765/probe"
    private const val POSH_SIZE = 14_691_080

    val desktop = ProbeEvidence.useWorker(
        BuildConfig.DEBUG, BuildConfig.PRISMA_PROBE, Build.SUPPORTED_ABIS.firstOrNull(),
    )

    @Synchronized
    fun run(context: Context): String {
        if (desktop) return ProbeEvidence.single(worker(), desktop = true)
        val evidence = if (BuildConfig.PRISMA_PROBE) AtomicFile(File(context.filesDir, "probe-report.txt")) else null
        return try {
            evidence?.writeReport("PENDING|source=android-jni")
            val report = try {
                when {
                    !OrchestratorJni.executionProbeAvailable -> "UNAVAILABLE|stage=library"
                    !BuildConfig.PRISMA_PROBE -> ProbeEvidence.single(OrchestratorJni.runExecutionProbe(), false)
                    else -> {
                        val bytes = ByteArray(POSH_SIZE)
                        DataInputStream(context.assets.open("oh-my-posh.exe")).use {
                            it.readFully(bytes)
                            if (it.read() != -1) throw IOException("Oversized fixture")
                        }
                        ProbeEvidence.cycles(OrchestratorJni::runExecutionProbe) {
                            OrchestratorJni.runPoshProbe(bytes)
                        }
                    }
                }
            } catch (_: LinkageError) {
                "UNAVAILABLE|stage=jni"
            } catch (_: IOException) {
                "FAILED|stage=asset"
            }
            evidence?.writeReport(report)
            report
        } catch (_: IOException) {
            "FAILED|stage=report"
        }
    }

    private fun AtomicFile.writeReport(report: String) {
        val stream = startWrite()
        try {
            stream.write("$report\n".toByteArray())
            finishWrite(stream)
        } catch (failure: IOException) {
            failWrite(stream)
            throw failure
        }
    }

    private fun worker(): String {
        val connection = URL(EMULATOR_WORKER_URL).openConnection() as HttpURLConnection
        return try {
            connection.connectTimeout = 5_000
            connection.readTimeout = 180_000
            connection.instanceFollowRedirects = false
            if (connection.responseCode != 200) return "FAILED|stage=worker"
            val bytes = ByteArray(1024)
            connection.inputStream.use { input ->
                var used = 0
                while (used < bytes.size) {
                    val read = input.read(bytes, used, bytes.size - used)
                    if (read < 0) return bytes.decodeToString(0, used).trimEnd()
                    used += read
                }
                "FAILED|stage=worker"
            }
        } catch (_: IOException) {
            "UNAVAILABLE|stage=worker"
        } finally {
            connection.disconnect()
        }
    }
}
