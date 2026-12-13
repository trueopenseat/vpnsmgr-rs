package io.github.trueopenseat.vpnsmgr

import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.Article
import androidx.compose.material.icons.automirrored.filled.ArrowForward
import androidx.compose.material.icons.automirrored.filled.CallSplit
import androidx.compose.material.icons.automirrored.filled.List
import androidx.compose.material.icons.automirrored.filled.OpenInNew
import androidx.compose.material.icons.automirrored.filled.PlaylistAdd
import androidx.compose.material.icons.automirrored.filled.Undo
import androidx.compose.material.icons.filled.AccountTree
import androidx.compose.material.icons.filled.Add
import androidx.compose.material.icons.filled.AdminPanelSettings
import androidx.compose.material.icons.filled.ArrowDownward
import androidx.compose.material.icons.filled.ArrowUpward
import androidx.compose.material.icons.filled.AutoFixHigh
import androidx.compose.material.icons.filled.Badge
import androidx.compose.material.icons.filled.Block
import androidx.compose.material.icons.filled.Cable
import androidx.compose.material.icons.filled.Check
import androidx.compose.material.icons.filled.Close
import androidx.compose.material.icons.filled.Cloud
import androidx.compose.material.icons.filled.ContentCopy
import androidx.compose.material.icons.filled.Delete
import androidx.compose.material.icons.filled.DeleteForever
import androidx.compose.material.icons.filled.Description
import androidx.compose.material.icons.filled.DeviceHub
import androidx.compose.material.icons.filled.Dns
import androidx.compose.material.icons.filled.Download
import androidx.compose.material.icons.filled.DriveFileRenameOutline
import androidx.compose.material.icons.filled.Edit
import androidx.compose.material.icons.filled.FileUpload
import androidx.compose.material.icons.filled.FilterAlt
import androidx.compose.material.icons.filled.Group
import androidx.compose.material.icons.filled.Hub
import androidx.compose.material.icons.filled.Info
import androidx.compose.material.icons.filled.Key
import androidx.compose.material.icons.filled.Lan
import androidx.compose.material.icons.filled.Language
import androidx.compose.material.icons.filled.LinkOff
import androidx.compose.material.icons.filled.Lock
import androidx.compose.material.icons.filled.Memory
import androidx.compose.material.icons.filled.Message
import androidx.compose.material.icons.filled.MonitorHeart
import androidx.compose.material.icons.filled.Password
import androidx.compose.material.icons.filled.People
import androidx.compose.material.icons.filled.Person
import androidx.compose.material.icons.filled.PlayArrow
import androidx.compose.material.icons.filled.PowerSettingsNew
import androidx.compose.material.icons.filled.Public
import androidx.compose.material.icons.filled.RestartAlt
import androidx.compose.material.icons.filled.Router
import androidx.compose.material.icons.filled.Save
import androidx.compose.material.icons.filled.Sensors
import androidx.compose.material.icons.filled.SettingsEthernet
import androidx.compose.material.icons.filled.SettingsInputComponent
import androidx.compose.material.icons.filled.Stop
import androidx.compose.material.icons.filled.SwapHoriz
import androidx.compose.material.icons.filled.Timer
import androidx.compose.material.icons.filled.Tune
import androidx.compose.material.icons.filled.VerifiedUser
import androidx.compose.material.icons.filled.Visibility
import androidx.compose.material.icons.filled.VpnKey
import androidx.compose.material.icons.filled.VpnLock
import androidx.compose.material.icons.filled.WorkspacePremium
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.Icon
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.unit.dp

/** An icon for a page, from its title (the catalog's titles, in English). */
fun pageIcon(title: String): ImageVector {
    val t = title.lowercase()
    return when {
        "hub" in t && "status" !in t -> Icons.Default.Hub
        "user" in t -> Icons.Default.Person
        "group" in t -> Icons.Default.People
        "session" in t || "connection" in t && "controller" !in t -> Icons.Default.SwapHoriz
        "listener" in t -> Icons.Default.Sensors
        "access list" in t -> Icons.Default.FilterAlt
        "ip access" in t || "source ip" in t -> Icons.Default.Block
        "certificate" in t || "trusted ca" in t -> Icons.Default.VerifiedUser
        "revoked" in t -> Icons.Default.Block
        "cascade" in t -> Icons.Default.Cable
        "bridge" in t -> Icons.Default.SettingsEthernet
        "adapter" in t -> Icons.Default.SettingsInputComponent
        "vlan" in t -> Icons.Default.Lan
        "layer 3" in t || "interface" in t -> Icons.Default.DeviceHub
        "routing" in t -> Icons.Default.Router
        "mac" in t || "ip table" in t || "ip address" in t || "nat table" in t || "dhcp" in t -> Icons.AutoMirrored.Filled.List
        "securenat" in t -> Icons.Default.Router
        "cluster" in t || "controller" in t -> Icons.Default.AccountTree
        "ipsec" in t || "l2tp" in t || "etherip" in t -> Icons.Default.VpnLock
        "openvpn" in t || "sstp" in t -> Icons.Default.VpnKey
        "azure" in t -> Icons.Default.Cloud
        "vpn gate" in t -> Icons.Default.Public
        "icmp" in t || "dns" in t -> Icons.Default.Language
        "radius" in t -> Icons.Default.Badge
        "encryption" in t -> Icons.Default.Lock
        "keep-alive" in t -> Icons.Default.Timer
        "syslog" in t || "log" in t -> Icons.AutoMirrored.Filled.Article
        "license" in t -> Icons.Default.WorkspacePremium
        "configuration" in t -> Icons.Default.Description
        "capabilit" in t -> Icons.Default.Memory
        "admin" in t -> Icons.Default.AdminPanelSettings
        "option" in t -> Icons.Default.Tune
        "message" in t -> Icons.Default.Message
        "status" in t -> Icons.Default.MonitorHeart
        "properties" in t -> Icons.Default.Tune
        else -> Icons.AutoMirrored.Filled.ArrowForward
    }
}

/** An icon for a button or menu entry, from its label. */
fun actionIcon(label: String): ImageVector {
    val t = label.lowercase()
    return when {
        t.startsWith("delete") && "now" in t -> Icons.Default.DeleteForever
        t.startsWith("delete") || t.startsWith("remove") -> Icons.Default.Delete
        "rule now" in t -> Icons.AutoMirrored.Filled.PlaylistAdd
        t.startsWith("create new cert") || t.startsWith("regenerate") -> Icons.Default.VerifiedUser
        t.startsWith("create") || t.startsWith("new") || t.startsWith("add") -> Icons.Default.Add
        t.startsWith("edit") || t == "properties" -> Icons.Default.Edit
        t.startsWith("duplicate") -> Icons.Default.ContentCopy
        t.startsWith("rename") || t.startsWith("change host") -> Icons.Default.DriveFileRenameOutline
        t.startsWith("change admin password") || "password" in t -> Icons.Default.Password
        t.startsWith("import") || t.startsWith("load") -> Icons.Default.FileUpload
        t.startsWith("export") || t.startsWith("save to file") || t.startsWith("download") -> Icons.Default.Download
        t.startsWith("save") -> Icons.Default.Save
        t.startsWith("disconnect") -> Icons.Default.LinkOff
        t.startsWith("enable") || t == "start" || t == "online" -> Icons.Default.PlayArrow
        t.startsWith("disable") || t == "stop" || t == "offline" -> Icons.Default.Stop
        t.startsWith("reboot") || t.startsWith("restart") -> Icons.Default.RestartAlt
        t.startsWith("easy setup") -> Icons.Default.AutoFixHigh
        "certificate" in t -> Icons.Default.VerifiedUser
        "license" in t -> Icons.Default.Key
        t == "members" -> Icons.Default.Group
        "mac addresses" in t || "ip addresses" in t -> Icons.AutoMirrored.Filled.List
        t == "manage" || t == "open" -> Icons.AutoMirrored.Filled.OpenInNew
        t.startsWith("view") || t == "details" || t == "info" || "status" in t || "support" in t -> Icons.Default.Visibility
        t == "discard" -> Icons.AutoMirrored.Filled.Undo
        t == "up" -> Icons.Default.ArrowUpward
        t == "down" -> Icons.Default.ArrowDownward
        t == "cancel" || t == "close" -> Icons.Default.Close
        t == "ok" || t == "apply" || t == "continue" || t == "connect" -> Icons.Default.Check
        "split" in t -> Icons.AutoMirrored.Filled.CallSplit
        else -> Icons.AutoMirrored.Filled.ArrowForward
    }
}

/** Icons for the servers list. */
val serverIcon: ImageVector get() = Icons.Default.Dns
val connectedIcon: ImageVector get() = Icons.Default.PowerSettingsNew
val infoIcon: ImageVector get() = Icons.Default.Info

@Composable
private fun IconText(icon: ImageVector, label: String) {
    Icon(icon, contentDescription = null, modifier = Modifier.size(ButtonDefaults.IconSize))
    Spacer(Modifier.width(ButtonDefaults.IconSpacing))
    Text(label)
}

/** A filled button with an icon before its label. */
@Composable
fun IconButtonFilled(
    label: String,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    icon: ImageVector = actionIcon(label),
    enabled: Boolean = true,
    colors: androidx.compose.material3.ButtonColors = ButtonDefaults.buttonColors(),
) {
    Button(onClick, modifier, enabled = enabled, colors = colors, contentPadding = ButtonDefaults.ButtonWithIconContentPadding) {
        IconText(icon, label)
    }
}

/** An outlined button with an icon before its label. */
@Composable
fun IconButtonOutlined(
    label: String,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    icon: ImageVector = actionIcon(label),
    enabled: Boolean = true,
) {
    OutlinedButton(onClick, modifier, enabled = enabled, contentPadding = ButtonDefaults.ButtonWithIconContentPadding) {
        IconText(icon, label)
    }
}

/** A text button with an icon before its label. */
@Composable
fun IconButtonText(
    label: String,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    icon: ImageVector = actionIcon(label),
    enabled: Boolean = true,
) {
    TextButton(onClick, modifier, enabled = enabled, contentPadding = ButtonDefaults.TextButtonWithIconContentPadding) {
        IconText(icon, label)
    }
}
