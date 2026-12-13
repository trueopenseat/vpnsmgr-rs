package io.github.trueopenseat.vpnsmgr

import android.content.Context
import android.graphics.Color
import androidx.activity.ComponentActivity
import androidx.activity.SystemBarStyle
import androidx.activity.enableEdgeToEdge
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.layout.padding
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.DarkMode
import androidx.compose.material.icons.filled.LightMode
import androidx.compose.material.icons.filled.SettingsBrightness
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.RadioButton
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.unit.dp

/** Light or dark colours: as the phone is set, or always one of them. */
enum class Theme(val label: String, val icon: ImageVector) {
    System("Same as the phone", Icons.Default.SettingsBrightness),
    Light("Light", Icons.Default.LightMode),
    Dark("Dark", Icons.Default.DarkMode);

    companion object {
        private const val KEY = "theme"
        private fun prefs(c: Context) = c.getSharedPreferences("ui", Context.MODE_PRIVATE)
        fun load(c: Context): Theme =
            entries.firstOrNull { it.name == prefs(c).getString(KEY, null) } ?: System
        fun save(c: Context, t: Theme) = prefs(c).edit().putString(KEY, t.name).apply()
    }
}

/**
 * The app's colours for the chosen theme. The system bars follow, so their
 * icons stay readable when the app is dark and the phone light, or the
 * other way round.
 */
@Composable
fun AppTheme(activity: ComponentActivity, theme: Theme, content: @Composable () -> Unit) {
    val dark = when (theme) {
        Theme.System -> isSystemInDarkTheme()
        Theme.Light -> false
        Theme.Dark -> true
    }
    DisposableEffect(dark) {
        activity.enableEdgeToEdge(
            statusBarStyle = SystemBarStyle.auto(Color.TRANSPARENT, Color.TRANSPARENT) { dark },
            navigationBarStyle = SystemBarStyle.auto(
                Color.argb(0xe6, 0xff, 0xff, 0xff),
                Color.argb(0x80, 0x1b, 0x1b, 0x1b),
            ) { dark },
        )
        onDispose {}
    }
    MaterialTheme(colorScheme = if (dark) darkColorScheme() else lightColorScheme(), content = content)
}

@Composable
fun ThemeDialog(current: Theme, onPick: (Theme) -> Unit, onDismiss: () -> Unit) {
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text("Theme") },
        text = {
            Column(Modifier.selectableGroup()) {
                Theme.entries.forEach { t ->
                    Row(
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(12.dp),
                        modifier = Modifier
                            .fillMaxWidth()
                            .selectable(selected = t == current, role = Role.RadioButton) { onPick(t) }
                            .padding(vertical = 10.dp)
                            .testTag("theme-${t.name}"),
                    ) {
                        RadioButton(selected = t == current, onClick = null)
                        Icon(t.icon, null)
                        Text(t.label)
                    }
                }
            }
        },
        confirmButton = { TextButton(onClick = onDismiss) { Text("Close") } },
    )
}
