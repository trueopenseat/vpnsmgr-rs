package io.github.trueopenseat.vpnsmgr

import android.net.Uri
import android.util.Base64
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.ExposedDropdownMenuBox
import androidx.compose.material3.ExposedDropdownMenuDefaults
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.MenuAnchorType
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshots.SnapshotStateList
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.unit.dp
import uniffi.vpnsmgr_mobile.FieldKind
import uniffi.vpnsmgr_mobile.FieldView
import uniffi.vpnsmgr_mobile.FormView
import uniffi.vpnsmgr_mobile.InputValue

/** The values being edited, one per field, starting from the form's. */
@Composable
fun rememberValues(form: FormView, key: Any): SnapshotStateList<InputValue> =
    remember(key) { mutableStateListOf<InputValue>().apply { addAll(form.fields.map { it.value }) } }

/** Asks the activity for a file and hands back its bytes. */
fun interface FilePicker {
    fun pick(then: (Uri, ByteArray) -> Unit)
}

@Composable
fun FormEditor(form: FormView, values: SnapshotStateList<InputValue>, files: FilePicker) {
    Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
        form.error?.let {
            Text(it, color = MaterialTheme.colorScheme.error, modifier = Modifier.testTag("form-error"))
        }
        form.fields.forEachIndexed { i, f ->
            if (f.visible && i < values.size) {
                FieldEditor(f, values[i], files) { values[i] = it }
            }
        }
    }
}

private fun text(v: InputValue): String = (v as? InputValue.Text)?.text ?: ""

@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun FieldEditor(f: FieldView, value: InputValue, files: FilePicker, set: (InputValue) -> Unit) {
    val label = if (f.required) "${f.label} *" else f.label
    val support: @Composable (() -> Unit)? = (f.error ?: f.help)?.let { { Text(it) } }
    val tag = Modifier.fillMaxWidth().testTag("field-${f.key}")
    when (val k = f.kind) {
        is FieldKind.Section -> Text(
            f.label,
            style = MaterialTheme.typography.titleSmall,
            color = MaterialTheme.colorScheme.primary,
            modifier = Modifier.padding(top = 8.dp),
        )
        is FieldKind.Bool -> Row(verticalAlignment = Alignment.CenterVertically, modifier = Modifier.fillMaxWidth()) {
            Column(Modifier.weight(1f)) {
                Text(f.label)
                f.help?.let { Text(it, style = MaterialTheme.typography.bodySmall) }
            }
            Switch(
                checked = (value as? InputValue.Bool)?.value ?: false,
                onCheckedChange = { set(InputValue.Bool(it)) },
                enabled = f.editable,
                modifier = Modifier.testTag("field-${f.key}"),
            )
        }
        is FieldKind.Choice -> {
            var open by remember { mutableStateOf(false) }
            val current = (value as? InputValue.Choice)?.value
            val shown = k.options.firstOrNull { it.value == current }?.label ?: ""
            ExposedDropdownMenuBox(expanded = open, onExpandedChange = { if (f.editable) open = it }) {
                OutlinedTextField(
                    value = shown,
                    onValueChange = {},
                    readOnly = true,
                    enabled = f.editable,
                    label = { Text(label) },
                    supportingText = support,
                    isError = f.error != null,
                    trailingIcon = { ExposedDropdownMenuDefaults.TrailingIcon(open) },
                    modifier = tag.menuAnchor(MenuAnchorType.PrimaryNotEditable),
                )
                ExposedDropdownMenu(expanded = open, onDismissRequest = { open = false }) {
                    k.options.forEach { o ->
                        DropdownMenuItem(text = { Text(o.label) }, onClick = {
                            set(InputValue.Choice(o.value))
                            open = false
                        })
                    }
                }
            }
        }
        is FieldKind.ReadOnly -> Column(Modifier.fillMaxWidth()) {
            Text(f.label, style = MaterialTheme.typography.labelMedium)
            Text(text(value))
        }
        is FieldKind.File -> Column(Modifier.fillMaxWidth()) {
            Text(label, style = MaterialTheme.typography.labelMedium)
            val size = text(value).let { if (it.isEmpty()) 0 else Base64.decode(it, Base64.DEFAULT).size }
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                Text(if (size == 0) "No file" else "$size bytes", modifier = Modifier.weight(1f))
                OutlinedButton(
                    enabled = f.editable,
                    onClick = {
                        files.pick { _, bytes -> set(InputValue.Text(Base64.encodeToString(bytes, Base64.NO_WRAP))) }
                    },
                    modifier = Modifier.testTag("field-${f.key}"),
                ) { Text("Load file…") }
            }
            support?.invoke()
        }
        else -> {
            val multi = k is FieldKind.Multiline || k is FieldKind.TextBin
            val keyboard = when (k) {
                is FieldKind.Number -> KeyboardType.Number
                is FieldKind.Password -> KeyboardType.Password
                is FieldKind.Ipv4, is FieldKind.Ip, is FieldKind.Ipv6 -> KeyboardType.Uri
                else -> KeyboardType.Text
            }
            if (f.picks.isNotEmpty() && f.editable) {
                // An editable combo box: tap to list the server's choices,
                // type to filter them, or type a new name.
                var open by remember { mutableStateOf(false) }
                val typed = text(value)
                val matching = f.picks.filter {
                    typed.isEmpty() || it.label.contains(typed, true) || it.value.contains(typed, true)
                }
                val shown = if (matching.isEmpty() || f.picks.any { it.value == typed }) f.picks else matching
                ExposedDropdownMenuBox(expanded = open, onExpandedChange = { open = it }) {
                    OutlinedTextField(
                        value = typed,
                        onValueChange = { set(InputValue.Text(it)); open = true },
                        label = { Text(label) },
                        supportingText = support,
                        isError = f.error != null,
                        singleLine = true,
                        trailingIcon = { ExposedDropdownMenuDefaults.TrailingIcon(open) },
                        modifier = tag.menuAnchor(MenuAnchorType.PrimaryEditable),
                    )
                    ExposedDropdownMenu(expanded = open, onDismissRequest = { open = false }) {
                        shown.forEach { p ->
                            DropdownMenuItem(
                                text = { Text(p.label) },
                                onClick = {
                                    set(InputValue.Text(p.value))
                                    open = false
                                },
                                contentPadding = ExposedDropdownMenuDefaults.ItemContentPadding,
                                modifier = Modifier.testTag("pick-${f.key}-${p.value}"),
                            )
                        }
                    }
                }
                return
            }
            OutlinedTextField(
                value = text(value),
                onValueChange = { set(InputValue.Text(it)) },
                enabled = f.editable,
                label = { Text(label) },
                supportingText = support,
                isError = f.error != null,
                singleLine = !multi,
                minLines = if (multi) 4 else 1,
                keyboardOptions = KeyboardOptions(keyboardType = keyboard),
                visualTransformation = if (k is FieldKind.Password) PasswordVisualTransformation() else
                    androidx.compose.ui.text.input.VisualTransformation.None,
                modifier = tag,
            )
        }
    }
}
