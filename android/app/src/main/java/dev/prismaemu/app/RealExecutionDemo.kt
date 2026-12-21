package dev.prismaemu.app

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

private data class ProbeCopy(
    val title: String,
    val ready: String,
    val description: String,
    val run: String,
    val running: String,
    val idle: String,
    val real: String,
    val unavailable: String,
    val failed: String,
    val evidence: String,
    val honestNote: String,
)

@Composable
private fun probeCopy(): ProbeCopy {
    val desktop = ExecutionProbeClient.desktop
    val probe = BuildConfig.PRISMA_PROBE
    return when (LocalPrismaLanguage.current.tag) {
        "es" -> ProbeCopy(
            title = if (probe) "Prisma ARM64" else "Ejecución real",
            ready = "PE x86-64 → ARM64",
            description = if (probe) {
                "Prueba local de Oh My Posh 30.6.3. Cada ciclo ejecuta un PE de control y las primeras 18 instrucciones del archivo oficial de Windows."
            } else "Ejecuta un PE32+ real mediante el loader, traductor, backend ARM64, memoria JIT y Session de Prisma.",
            run = if (probe) "Ejecutar 3 ciclos" else "Ejecutar PE real",
            running = if (desktop) "Ejecutando en QEMU…" else "Ejecutando en Android…",
            idle = "Aún no se ha ejecutado",
            real = if (probe) "ARRANQUE PARCIAL VERIFICADO" else "EJECUCIÓN CONFIRMADA",
            unavailable = "MOTOR NO DISPONIBLE",
            failed = "EJECUCIÓN FALLIDA",
            evidence = "Evidencia producida por el runtime",
            honestNote = when {
                probe -> "La prueba se detiene antes de CPUID. Queda pendiente ejecutar el comando version con Wine."
                desktop -> "El equipo de escritorio ejecuta el control con QEMU. El resultado corresponde al emulador."
                else -> "La prueba usa la biblioteca local de Prisma en Android."
            },
        )
        else -> ProbeCopy(
            title = if (probe) "Prisma ARM64" else "Real execution",
            ready = "x86-64 PE → ARM64",
            description = if (probe) {
                "Local Oh My Posh 30.6.3 test. Each cycle runs a control PE and the first 18 instructions of the official Windows executable."
            } else "Runs a real PE32+ through Prisma's loader, translator, ARM64 backend, JIT memory, and Session loop.",
            run = if (probe) "Run 3 cycles" else "Run real PE",
            running = if (desktop) "Running in QEMU…" else "Running on Android…",
            idle = "Not executed yet",
            real = if (probe) "STARTUP PREFIX VERIFIED" else "EXECUTION CONFIRMED",
            unavailable = "ENGINE UNAVAILABLE",
            failed = "EXECUTION FAILED",
            evidence = "Runtime-produced evidence",
            honestNote = when {
                probe -> "The test stops before CPUID. The version command under Wine is still pending."
                desktop -> "The desktop runs the control in QEMU. Results apply to the emulator."
                else -> "This test uses Prisma’s local Android library."
            },
        )
    }
}

@Composable
fun RealExecutionDemo(onDismiss: () -> Unit) {
    val copy = probeCopy()
    val context = LocalContext.current.applicationContext
    val scope = rememberCoroutineScope()
    var report by rememberSaveable { mutableStateOf<String?>(null) }
    var running by remember { mutableStateOf(false) }
    BackHandler(onBack = onDismiss)

    Column(
        modifier = Modifier
            .fillMaxSize()
            .background(PrismaBackground),
    ) {
        PrismaTopBar(
            title = copy.title,
            subtitle = copy.ready,
            statusColor = if (report.isVerified()) PrismaSuccess else PrismaPrimary,
            onBack = onDismiss,
        )
        LazyColumn(
            modifier = Modifier.fillMaxSize(),
            contentPadding = PaddingValues(PrismaSpacing.Lg),
            verticalArrangement = Arrangement.spacedBy(PrismaSpacing.Lg),
        ) {
            item {
                Surface(
                    color = PrismaSurface,
                    shape = RoundedCornerShape(PrismaRadii.Xl),
                    border = BorderStroke(PrismaComponents.Border, PrismaBorder),
                ) {
                    Column(
                        modifier = Modifier.padding(PrismaComponents.CardPadding),
                        verticalArrangement = Arrangement.spacedBy(PrismaSpacing.Lg),
                    ) {
                        Text(
                            text = if (ExecutionProbeClient.desktop) "PE x86-64 → ARM64 · QEMU" else "PE x86-64 → ARM64 · Android",
                            color = PrismaPrimary,
                            style = PrismaTypography.labelMedium,
                            fontFamily = FontFamily.Monospace,
                            fontWeight = FontWeight.Bold,
                        )
                        Text(
                            text = copy.description,
                            color = PrismaTextPrimary,
                            style = PrismaTypography.bodyLarge,
                        )
                        Button(
                            modifier = Modifier.fillMaxWidth(),
                            enabled = !running,
                            colors = ButtonDefaults.buttonColors(
                                containerColor = PrismaPrimary,
                                contentColor = PrismaInk1000,
                            ),
                            onClick = {
                                running = true
                                report = null
                                scope.launch {
                                    report = withContext(Dispatchers.IO) { ExecutionProbeClient.run(context) }
                                    running = false
                                }
                            },
                        ) {
                            if (running) {
                                Row(
                                    verticalAlignment = Alignment.CenterVertically,
                                    horizontalArrangement = Arrangement.spacedBy(PrismaSpacing.Sm),
                                ) {
                                    CircularProgressIndicator(color = PrismaInk1000)
                                    Text(copy.running)
                                }
                            } else {
                                Text(copy.run, fontWeight = FontWeight.Bold)
                            }
                        }
                    }
                }
            }
            item {
                ProbeEvidenceCard(report = report, copy = copy)
            }
            item {
                Surface(
                    color = PrismaWarning.copy(alpha = 0.08f),
                    shape = RoundedCornerShape(PrismaRadii.Lg),
                    border = BorderStroke(PrismaComponents.Border, PrismaWarning.copy(alpha = 0.35f)),
                ) {
                    Text(
                        text = copy.honestNote,
                        modifier = Modifier.padding(PrismaSpacing.Lg),
                        color = PrismaTextSecondary,
                        style = PrismaTypography.bodyMedium,
                    )
                }
            }
        }
    }
}

private fun String?.isVerified() = this != null && startsWith(if (BuildConfig.PRISMA_PROBE) "BOOTSTRAP|" else "REAL|")

@Composable
private fun ProbeEvidenceCard(report: String?, copy: ProbeCopy) {
    val status = when {
        report == null -> copy.idle
        report.isVerified() -> copy.real
        report.startsWith("UNAVAILABLE|") -> copy.unavailable
        else -> copy.failed
    }
    val statusColor = when {
        report == null -> PrismaTextMuted
        report.isVerified() -> PrismaSuccess
        report.startsWith("UNAVAILABLE|") -> PrismaWarning
        else -> PrismaError
    }
    val fields = report
        ?.split('|')
        ?.drop(1)
        ?.mapNotNull { field ->
            val separator = field.indexOf('=')
            if (separator <= 0) null else field.take(separator) to field.drop(separator + 1)
        }
        .orEmpty()

    Surface(
        color = PrismaSurfaceElevated,
        shape = RoundedCornerShape(PrismaRadii.Xl),
        border = BorderStroke(PrismaComponents.Border, statusColor.copy(alpha = 0.45f)),
    ) {
        Column(
            modifier = Modifier.padding(PrismaComponents.CardPadding),
            verticalArrangement = Arrangement.spacedBy(PrismaSpacing.Md),
        ) {
            Text(
                text = copy.evidence.uppercase(),
                color = PrismaTextMuted,
                style = PrismaTypography.labelSmall,
                fontFamily = FontFamily.Monospace,
            )
            Text(
                text = status,
                color = statusColor,
                style = PrismaTypography.titleLarge,
                fontWeight = FontWeight.Bold,
            )
            fields.forEach { (name, value) ->
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.SpaceBetween,
                ) {
                    Text(
                        text = name,
                        color = PrismaTextMuted,
                        style = PrismaTypography.labelMedium,
                        fontFamily = FontFamily.Monospace,
                    )
                    Text(
                        text = value,
                        color = PrismaTextPrimary,
                        style = PrismaTypography.labelMedium,
                        fontFamily = FontFamily.Monospace,
                    )
                }
            }
        }
    }
}
