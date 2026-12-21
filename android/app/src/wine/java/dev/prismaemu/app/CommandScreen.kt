package dev.prismaemu.app

import androidx.compose.foundation.background
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.dp

@Composable
internal fun CommandScreen(
    shell: WineTerminal,
    text: String,
    status: String,
    busy: Boolean,
    cancel: () -> Unit,
    back: () -> Unit,
) {
    var line by remember { mutableStateOf("") }
    var warning by remember { mutableStateOf("") }
    var previous by remember { mutableStateOf("") }
    val scroll = rememberScrollState()
    LaunchedEffect(text, scroll.maxValue) { scroll.scrollTo(scroll.maxValue) }
    fun submit(command: String) {
        if (shell.send(command)) {
            previous = command
            warning = ""
            if (command == line) line = ""
        } else warning = "Usa caracteres de consola y hasta 1024 caracteres. Si está ocupada, espera."
    }

    Column(Modifier.fillMaxSize().safeDrawingPadding().imePadding().padding(horizontal = 14.dp)) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Text("CMD", Modifier.weight(1f), style = MaterialTheme.typography.titleLarge)
            if (busy) {
                TextButton(cancel) { Text("Detener") }
                OutlinedButton({ submit("exit") }) { Text("Cerrar") }
            } else Button(back) { Text("Volver") }
        }
        if (busy && text.isEmpty()) LinearProgressIndicator(Modifier.fillMaxWidth())
        Box(Modifier.fillMaxWidth().weight(1f).background(Color(0xff080e17)).padding(12.dp)) {
            SelectionContainer {
                Text(
                    text.ifEmpty { status },
                    Modifier.fillMaxWidth().verticalScroll(scroll),
                    color = Color(0xffdaeceb),
                    fontFamily = FontFamily.Monospace,
                    style = MaterialTheme.typography.bodyMedium,
                )
            }
        }
        if (busy) {
            Row(Modifier.horizontalScroll(rememberScrollState())) {
                for ((name, cmd) in listOf(
                    "Listar" to "dir /a", "Subir" to "cd ..", "C:\\" to "cd /d C:\\",
                    "Windows" to "cd /d C:\\windows", "System32" to "cd /d C:\\windows\\system32",
                    "Mis apps" to "cd /d C:\\Prisma\\Apps",
                )) {
                    TextButton({ submit(cmd) }) { Text(name) }
                }
                TextButton({ line = previous }, enabled = previous.isNotEmpty()) { Text("Anterior") }
            }
            if (warning.isNotEmpty()) Text(warning, color = MaterialTheme.colorScheme.error)
            Row(Modifier.padding(bottom = 8.dp), verticalAlignment = Alignment.CenterVertically) {
                OutlinedTextField(
                    value = line,
                    onValueChange = { line = it },
                    modifier = Modifier.weight(1f),
                    singleLine = true,
                    placeholder = { Text("Escribe un comando") },
                    keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Ascii, imeAction = ImeAction.Send),
                    keyboardActions = KeyboardActions(onSend = { submit(line) }),
                )
                Spacer(Modifier.width(8.dp))
                Button({ submit(line) }) { Text("Enviar") }
            }
        } else {
            Text(status, Modifier.padding(12.dp), color = MaterialTheme.colorScheme.primary)
        }
    }
}
