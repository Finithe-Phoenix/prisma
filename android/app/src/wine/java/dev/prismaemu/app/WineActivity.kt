package dev.prismaemu.app

import android.net.Uri
import androidx.compose.foundation.Image
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.ui.Alignment
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.input.pointer.pointerInput
import android.os.Bundle
import android.provider.OpenableColumns
import android.view.WindowManager
import androidx.activity.compose.BackHandler
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.unit.dp
import androidx.lifecycle.lifecycleScope
import java.util.concurrent.atomic.AtomicBoolean
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

class WineActivity : ComponentActivity() {
    private companion object {
        val acquired = AtomicBoolean(false)
    }

    private var frame by mutableStateOf<WineFrame?>(null)
    private var title by mutableStateOf("")
    private var busy by mutableStateOf(false)
    private val screen = WineDisplay { current ->
        runOnUiThread { if (busy) frame = current }
    }
    private var status by mutableStateOf("Listo para empezar")
    private var output by mutableStateOf("La primera apertura prepara Wine. Reserva 4 GB libres. En CMD puedes usar dir, cd y type.")
    private var selected by mutableStateOf("")
    private var argument by mutableStateOf("")
    private val daily by lazy { WineWorkspace(noBackupFilesDir, true) }
    private var programs by mutableStateOf(emptyList<String>())
    private var terminal by mutableStateOf<WineTerminal?>(null)
    private var transcript by mutableStateOf("")

    private fun refreshPrograms() {
        lifecycleScope.launch {
            programs = withContext(Dispatchers.IO) { daily.programs() }
            if (selected !in programs) selected = programs.firstOrNull().orEmpty()
        }
    }

    private fun openTerminal() {
        transcript = ""
        val session = WineTerminal(listRoot = true) { value -> runOnUiThread { transcript = value } }
        terminal = session
        execute("terminal")
    }

    private val picker = registerForActivityResult(ActivityResultContracts.OpenDocument()) { uri ->
        if (uri != null) {
            selected = ""
            argument = ""
            work("Comprobando archivo") {
                val name = importFile(uri)
                runOnUiThread { selected = name }
                "Guardado en C:\\Prisma\\Apps\\$name"
            }
        }
    }

    private fun importFile(uri: Uri): String {
        val column = OpenableColumns.DISPLAY_NAME
        val name = contentResolver.query(uri, arrayOf(column), null, null, null)?.use {
            if (it.moveToFirst()) it.getString(0) else null
        } ?: "program.exe"
        return requireNotNull(contentResolver.openInputStream(uri)).use { input ->
            daily.importProgram(input, name) { cancelled }
        }
    }

    @Volatile private var cancelled = false

    private fun work(label: String, task: () -> String) {
        if (!acquired.compareAndSet(false, true)) {
            status = "Espera a que termine el cierre anterior"
            return
        }
        cancelled = false
        busy = true
        status = label
        output = ""
        window.addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
        lifecycleScope.launch {
            try {
                output = withContext(Dispatchers.IO) { task() }
                status = "Completado"
            } catch (error: Exception) {
                status = if (cancelled) "Cancelado" else "No se pudo completar"
                output = error.message ?: error.javaClass.simpleName
            } finally {
                window.clearFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
                acquired.set(false)
                frame = null
                busy = false
                refreshPrograms()
            }
        }
    }

    private fun execute(action: String, cycles: Int = 1) {
        val arg = if (action == "run") argument else ""
        val name = selected
        val session = terminal
        title = if (action == "pixels") "Prisma Pixels" else selected
        work("Preparando el entorno") {
            screen.reset()
            WineRunner(applicationContext, { cancelled }) { text ->
                runOnUiThread { status = text }
            }.apply {
                if (action != "version") workspace = daily
                if (action == "terminal") terminal = session
                if (action == "pixels" || action == "run") display = screen
            }.run(action, cycles, if (action == "run") daily.file(name) else null, arg)
        }
    }

    @Composable
    private fun Desktop(current: WineFrame) {
        Column(Modifier.safeDrawingPadding().padding(12.dp)) {
            Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                Text(title, Modifier.weight(1f), maxLines = 1, style = MaterialTheme.typography.titleLarge)
                TextButton({ cancelled = true }) { Text("Detener") }
                Button({ screen.send(current, close = true) }) { Text("Cerrar ventana") }
            }
            val image = current.bitmap
            Box(Modifier.fillMaxWidth().weight(1f).padding(vertical = 8.dp), contentAlignment = Alignment.Center) {
                Image(
                    image.asImageBitmap(), "Ventana de Windows",
                    Modifier.aspectRatio(image.width.toFloat() / image.height).pointerInput(current) {
                        detectTapGestures { point ->
                            screen.send(current, (point.x * image.width / size.width).toInt(),
                                (point.y * image.height / size.height).toInt())
                        }
                    },
                )
            }
            Text("GDI   ·   ${image.width} × ${image.height}   ·   x64 en ARM64",
                color = MaterialTheme.colorScheme.primary)
        }
    }

    override fun onDestroy() {
        cancelled = true
        super.onDestroy()
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        refreshPrograms()
        setContent {
            val mint = Color(0xff75e6c2)
            MaterialTheme(darkColorScheme(primary = mint, background = Color(0xff0b1220))) {
                Surface(Modifier.fillMaxSize(), color = MaterialTheme.colorScheme.background) {
                    val current = frame
                    val shell = terminal
                    if (shell != null) {
                        BackHandler { if (busy) shell.send("exit") else terminal = null }
                        CommandScreen(shell, transcript, if (busy) status else "$status · $output", busy,
                            { cancelled = true }, { terminal = null })
                    } else if (current != null) Desktop(current) else Column(
                        Modifier.safeDrawingPadding().verticalScroll(rememberScrollState())
                            .widthIn(max = 880.dp).padding(24.dp),
                        verticalArrangement = Arrangement.spacedBy(14.dp),
                    ) {
                        Text("PRISMA   /   ARM64", color = mint, style = MaterialTheme.typography.labelLarge)
                        Text("Prisma Wine", style = MaterialTheme.typography.headlineLarge)
                        Text("Windows x64 en Android · Almacenamiento local")
                        Text("Unidad C: persistente", color = mint, style = MaterialTheme.typography.titleMedium)
                        Text("Los archivos, programas y ajustes de Wine se conservan al cerrar. Desinstalar o borrar los datos de Prisma los elimina.")
                        Button({ openTerminal() }, enabled = !busy) { Text("Abrir terminal CMD") }
                        Column(
                            Modifier.fillMaxWidth().background(Color(0xff172439), RoundedCornerShape(18.dp))
                                .padding(20.dp),
                            verticalArrangement = Arrangement.spacedBy(12.dp),
                        ) {
                            Text(status, color = mint, style = MaterialTheme.typography.titleMedium)
                            if (busy) {
                                LinearProgressIndicator(Modifier.fillMaxWidth())
                                OutlinedButton(onClick = { cancelled = true }) { Text("Cancelar") }
                            }
                            SelectionContainer {
                                Text(output, fontFamily = FontFamily.Monospace)
                            }
                        }
                        Text("Mis programas", style = MaterialTheme.typography.titleMedium)
                        Text("C:\\Prisma\\Apps", fontFamily = FontFamily.Monospace, color = mint)
                        Text("Importa solo EXE x64 de confianza, hasta 128 MiB. Comparten los permisos de Prisma.")
                        OutlinedButton({ picker.launch(arrayOf("*/*")) }, enabled = !busy) { Text("Elegir .exe") }
                        if (programs.isNotEmpty()) {
                            Row(Modifier.horizontalScroll(rememberScrollState()), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                                programs.forEach { name ->
                                    FilterChip(selected == name, { selected = name; argument = "" },
                                        label = { Text(name) }, enabled = !busy)
                                }
                            }
                            OutlinedTextField(argument, { argument = it.take(512) }, enabled = !busy,
                                singleLine = true, label = { Text("Un argumento opcional") })
                            Button({ execute("run") }, enabled = !busy && selected.isNotEmpty()) { Text("Ejecutar archivo") }
                        }
                        HorizontalDivider()
                        Text("Prisma Pixels", style = MaterialTheme.typography.titleMedium)
                        Text("El dibujo se guarda en C:\\Prisma\\Pixels.dat al pintar cada casilla.")
                        Button({ execute("pixels") }, enabled = !busy) { Text("Abrir Prisma Pixels") }
                        HorizontalDivider()
                        Text("Diagnóstico · Oh My Posh 30.6.3", style = MaterialTheme.typography.titleMedium)
                        Text("Las pruebas de versión usan unidades temporales independientes.")
                        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                            Button({ execute("version") }, enabled = !busy) { Text("Ejecutar versión") }
                            OutlinedButton({ execute("version", 3) }, enabled = !busy) { Text("3 ciclos") }
                        }
                        OutlinedButton({ execute("cmd") }, enabled = !busy) { Text("Ver versión de Windows") }
                    }
                }
            }
        }
    }
}
