package io.github.trueopenseat.vpnsmgr

import android.net.Uri
import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.BackHandler
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowBack
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.TopAppBar
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.dp
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.material.icons.filled.Close
import androidx.compose.material.icons.filled.Check
import androidx.compose.foundation.isSystemInDarkTheme

class MainActivity : ComponentActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        // The same layout on every Android version (15 and newer force it):
        // the app draws behind the system bars and pads for them itself.
        enableEdgeToEdge()
        super.onCreate(savedInstanceState)
        val state = (application as VpnsmgrApp).state
        setContent {
            val dark = isSystemInDarkTheme()
            MaterialTheme(colorScheme = if (dark) darkColorScheme() else lightColorScheme()) {
                Surface(Modifier.fillMaxSize()) {
                    Root(state)
                }
            }
        }
    }
}

@Composable
fun Root(state: AppState) {
    val context = LocalContext.current
    // Files the model made: one "save as" picker after another.
    val saver = rememberLauncherForActivityResult(ActivityResultContracts.CreateDocument("application/octet-stream")) { uri ->
        val file = state.toSave.removeFirstOrNull() ?: return@rememberLauncherForActivityResult
        if (uri != null) {
            try {
                context.contentResolver.openOutputStream(uri)?.use { it.write(file.data) }
                state.message("Saved ${file.name}")
            } catch (e: Exception) {
                state.show(uniffi.vpnsmgr_mobile.Step.Failed("${file.name}: ${e.message}"), NoHost)
            }
        }
    }
    val first = state.toSave.firstOrNull()
    LaunchedEffect(first) {
        if (first != null) saver.launch(first.name)
    }
    // Files for a form's "Load file…".
    val opener = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument()) { uri ->
        val then = state.opening
        state.opening = null
        if (uri != null && then != null) {
            try {
                val bytes = context.contentResolver.openInputStream(uri)?.use { it.readBytes() } ?: ByteArray(0)
                then(uri, bytes)
            } catch (e: Exception) {
                state.message("Could not read the file: ${e.message}")
            }
        }
    }
    val files = remember {
        FilePicker { then ->
            state.opening = then
            opener.launch(arrayOf("*/*"))
        }
    }

    BackHandler(enabled = state.stack.size > 1) { state.back() }
    LaunchedEffect(Unit) {
        if (state.started) return@LaunchedEffect
        state.started = true
        state.load({ it.takeLoadWarning() }) { w -> if (w != null) state.show(uniffi.vpnsmgr_mobile.Step.Failed(w), NoHost) }
    }

    when (val s = state.screen) {
        is Screen.Servers -> ServersScreen(state)
        is Screen.About -> AboutScreen(state)
        is Screen.Scope -> ScopeScreen(state, s.view, files)
        is Screen.Page -> PageScreen(state, s.scope, s.entry, files)
    }
    DialogHost(state, files)
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun Frame(
    state: AppState,
    title: String,
    actions: @Composable () -> Unit = {},
    bottomBar: @Composable () -> Unit = {},
    content: @Composable (Modifier) -> Unit,
) {
    Scaffold(
        bottomBar = bottomBar,
        topBar = {
            TopAppBar(
                title = { Text(title, maxLines = 1) },
                navigationIcon = {
                    if (state.stack.size > 1) {
                        IconButton(onClick = { state.back() }, modifier = Modifier.testTag("back")) {
                            Icon(Icons.AutoMirrored.Filled.ArrowBack, "Back")
                        }
                    }
                },
                actions = {
                    if (state.busy) CircularProgressIndicator(Modifier.padding(12.dp).heightIn(max = 24.dp))
                    actions()
                },
            )
        },
        snackbarHost = { androidx.compose.material3.SnackbarHost(state.snackbar) },
    ) { pad -> content(Modifier.padding(pad).fillMaxSize()) }
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun DialogHost(state: AppState, files: FilePicker) {
    when (val d = state.dialog) {
        null -> {}
        is Dialog.Confirm -> AlertDialog(
            // Back answers like the cancel button.
            onDismissRequest = { if (!state.busy) state.run { it.answer(false) } },
            title = { Text(d.step.title) },
            text = { Text(d.step.text, modifier = Modifier.verticalScroll(rememberScrollState())) },
            confirmButton = {
                IconButtonFilled(
                    label = d.step.okLabel,
                    onClick = { state.run { it.answer(true) } },
                    enabled = !state.busy,
                    icon = if (d.step.dangerous) actionIcon("delete") else Icons.Default.Check,
                    colors = if (d.step.dangerous) ButtonDefaults.buttonColors(
                        containerColor = MaterialTheme.colorScheme.error,
                    ) else ButtonDefaults.buttonColors(),
                    modifier = Modifier.testTag("confirm-ok"),
                )
            },
            dismissButton = {
                IconButtonText(
                    label = d.step.cancelLabel,
                    onClick = { state.run { it.answer(false) } },
                    enabled = !state.busy,
                    icon = Icons.Default.Close,
                )
            },
        )
        is Dialog.Form -> {
            val values = rememberValues(d.form, d.serial)
            val cancel = {
                if (!state.busy) {
                    state.load({ it.cancel() }) {}
                    state.dialog = null
                }
            }
            // Drawn over the screen in the app's own window, not as a separate
            // dialog window: some phones don't give dialog windows the size of
            // the navigation bar, which left Cancel/OK under it.
            // Back (button or gesture) cancels the form.
            BackHandler(onBack = cancel)
            Surface(Modifier.fillMaxSize().testTag("form")) {
                Scaffold(
                    topBar = {
                        TopAppBar(
                            title = { Text(d.form.title, maxLines = 2) },
                            navigationIcon = {
                                IconButton(onClick = cancel, modifier = Modifier.testTag("form-close")) {
                                    Icon(Icons.Default.Close, "Cancel")
                                }
                            },
                            actions = {
                                if (state.busy) CircularProgressIndicator(Modifier.padding(12.dp).heightIn(max = 24.dp))
                            },
                        )
                    },
                    bottomBar = {
                        // Above the navigation bar and the keyboard, always fully visible.
                        Surface(tonalElevation = 3.dp) {
                            Column(Modifier.navigationBarsPadding().imePadding()) {
                                HorizontalDivider()
                                Row(
                                    Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 10.dp),
                                    horizontalArrangement = Arrangement.spacedBy(12.dp, androidx.compose.ui.Alignment.End),
                                ) {
                                    IconButtonOutlined(
                                        label = "Cancel",
                                        onClick = cancel,
                                        enabled = !state.busy,
                                        icon = Icons.Default.Close,
                                        modifier = Modifier.heightIn(min = 48.dp).testTag("form-cancel"),
                                    )
                                    IconButtonFilled(
                                        label = d.form.okLabel,
                                        onClick = { state.run { it.submit(values.toList()) } },
                                        enabled = !state.busy,
                                        icon = Icons.Default.Check,
                                        modifier = Modifier.heightIn(min = 48.dp).testTag("form-ok"),
                                    )
                                }
                            }
                        }
                    },
                ) { pad ->
                    Column(
                        Modifier.padding(pad).fillMaxSize().verticalScroll(rememberScrollState()).padding(16.dp),
                    ) { FormEditor(d.form, values, files) }
                }
            }
        }
        is Dialog.Details -> AlertDialog(
            onDismissRequest = { state.dialog = null },
            title = { Text(d.title) },
            text = {
                SelectionContainer {
                    Column(Modifier.verticalScroll(rememberScrollState())) {
                        d.rows.forEach { r ->
                            Text(r.label, style = MaterialTheme.typography.labelMedium)
                            Text(r.value, modifier = Modifier.padding(bottom = 6.dp))
                        }
                    }
                }
            },
            confirmButton = { TextButton(onClick = { state.dialog = null }) { Text("Close") } },
        )
        is Dialog.Table -> AlertDialog(
            onDismissRequest = { state.dialog = null },
            title = { Text(d.title) },
            text = {
                Column(Modifier.verticalScroll(rememberScrollState())) {
                    if (d.table.rows.isEmpty()) Text("Nothing to show.")
                    d.table.rows.forEach { row -> RowCard(d.table.columns, row, selected = false) {} }
                }
            },
            confirmButton = { TextButton(onClick = { state.dialog = null }) { Text("Close") } },
        )
        is Dialog.Message -> AlertDialog(
            onDismissRequest = { state.dialog = null },
            title = { Text(d.title) },
            text = { SelectionContainer { Text(d.text, modifier = Modifier.testTag("message")) } },
            confirmButton = { TextButton(onClick = { state.dialog = null }) { Text("OK") } },
        )
    }
}
