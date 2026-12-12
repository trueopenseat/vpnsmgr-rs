package io.github.trueopenseat.vpnsmgr

import android.content.Intent
import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Add
import androidx.compose.material.icons.filled.MoreVert
import androidx.compose.material.icons.filled.Refresh
import androidx.compose.material3.Button
import androidx.compose.material3.Card
import androidx.compose.material3.CardDefaults
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.FloatingActionButton
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.ListItem
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.delay
import uniffi.vpnsmgr_mobile.DashboardView
import uniffi.vpnsmgr_mobile.FormView
import uniffi.vpnsmgr_mobile.ItemOp
import uniffi.vpnsmgr_mobile.PageEntry
import uniffi.vpnsmgr_mobile.PageKind
import uniffi.vpnsmgr_mobile.PageView
import uniffi.vpnsmgr_mobile.ScopeView
import uniffi.vpnsmgr_mobile.ServerItem

// ----- saved servers -----

@OptIn(ExperimentalFoundationApi::class)
@Composable
fun ServersScreen(state: AppState) {
    var servers by remember { mutableStateOf(listOf<ServerItem>()) }
    LaunchedEffect(state.serversVersion) { state.load({ it.servers() }) { servers = it } }
    var menu by remember { mutableStateOf(false) }
    Frame(state, "VPN Server Manager", actions = {
        IconButton(onClick = { menu = true }) { Icon(Icons.Default.MoreVert, "More") }
        DropdownMenu(expanded = menu, onDismissRequest = { menu = false }) {
            DropdownMenuItem(text = { Text("Create certificate…") }, onClick = {
                menu = false
                state.run { it.certgen() }
            })
            DropdownMenuItem(text = { Text("About") }, onClick = {
                menu = false
                state.push(Screen.About)
            })
        }
    }) { mod ->
        Scaffold(
            modifier = mod,
            floatingActionButton = {
                FloatingActionButton(
                    onClick = { state.run { it.editServer(null) } },
                    modifier = Modifier.testTag("add-server"),
                ) { Icon(Icons.Default.Add, "New server") }
            },
        ) { pad ->
            if (servers.isEmpty()) {
                Text(
                    "No servers yet. Add one with +.",
                    modifier = Modifier.padding(pad).padding(24.dp),
                )
            }
            LazyColumn(Modifier.padding(pad)) {
                items(servers, key = { it.id }) { s ->
                    var itemMenu by remember { mutableStateOf(false) }
                    ListItem(
                        headlineContent = { Text(s.name) },
                        supportingContent = {
                            val hub = s.hub?.let { " · hub $it" } ?: ""
                            Text("${s.host}:${s.port}$hub" + if (s.connected) " · connected" else "")
                        },
                        trailingContent = {
                            IconButton(onClick = { itemMenu = true }) { Icon(Icons.Default.MoreVert, "Server menu") }
                            DropdownMenu(expanded = itemMenu, onDismissRequest = { itemMenu = false }) {
                                DropdownMenuItem(text = { Text("Edit…") }, onClick = {
                                    itemMenu = false
                                    state.run { it.editServer(s.id) }
                                })
                                if (s.connected) {
                                    DropdownMenuItem(text = { Text("Disconnect") }, onClick = {
                                        itemMenu = false
                                        state.load({ it.disconnect(s.id) }) { state.serversVersion++ }
                                    })
                                }
                                DropdownMenuItem(text = { Text("Delete…") }, onClick = {
                                    itemMenu = false
                                    state.run { it.deleteServer(s.id) }
                                })
                            }
                        },
                        modifier = Modifier
                            .testTag("server-${s.name}")
                            .combinedClickable(onClick = { state.run { it.connect(s.id, null) } }),
                    )
                    HorizontalDivider()
                }
            }
        }
    }
}

@Composable
fun AboutScreen(state: AppState) {
    var about by remember { mutableStateOf<uniffi.vpnsmgr_mobile.AboutView?>(null) }
    LaunchedEffect(Unit) { state.load({ it.about() }) { about = it } }
    Frame(state, "About") { mod ->
        Column(mod.verticalScroll(rememberScrollState()).padding(16.dp)) {
            Text("SoftEther VPN Server Manager for Android", style = MaterialTheme.typography.titleMedium)
            Spacer(Modifier.padding(4.dp))
            about?.rows?.forEach { r ->
                Text(r.label, style = MaterialTheme.typography.labelMedium)
                Text(r.value, modifier = Modifier.padding(bottom = 10.dp))
            }
            about?.let { a ->
                Row(verticalAlignment = Alignment.CenterVertically) {
                    Text("Check connected servers for newer builds", modifier = Modifier.weight(1f))
                    Switch(checked = a.checkUpdates, onCheckedChange = { on ->
                        state.load({ it.setCheckUpdates(on); it.about() }) { about = it }
                    })
                }
            }
        }
    }
}

// ----- a server, hub or switch -----

@Composable
fun ScopeScreen(state: AppState, scope: ScopeView, files: FilePicker) {
    var dash by remember(scope) { mutableStateOf<DashboardView?>(null) }
    val host = remember(scope) {
        object : StepHost {
            override fun reload(fromServer: Boolean) {
                if (scope.dashboard) state.load({ it.dashboard(scope.server) }) { dash = it }
            }
        }
    }
    if (scope.dashboard) {
        LaunchedEffect(scope) {
            while (true) {
                if (state.dialog == null) {
                    state.refresh { it.dashboard(scope.server) }?.let { dash = it }
                }
                delay(5000)
            }
        }
    }
    val update = state.updates.value[scope.server]
    val context = LocalContext.current
    Frame(state, scope.title) { mod ->
        LazyColumn(mod) {
            if (update != null && scope.dashboard) {
                item {
                    Notice(update.text) {
                        TextButton(onClick = {
                            context.startActivity(Intent(Intent.ACTION_VIEW, android.net.Uri.parse(update.url)))
                        }) { Text("Download") }
                        TextButton(onClick = {
                            state.load({ it.dismissUpdate(scope.server, true) }) {
                                state.updates.value = state.updates.value - scope.server
                            }
                        }) { Text("Don't show again") }
                    }
                }
            }
            dash?.let { d -> item { Dashboard(state, scope, d, host) } }
            items(scope.pages, key = { it.index.toInt() }) { p ->
                ListItem(
                    headlineContent = { Text(p.title) },
                    modifier = Modifier
                        .testTag("page-${p.title}")
                        .combinedClickableCompat { state.push(Screen.Page(scope, p)) },
                )
                HorizontalDivider()
            }
        }
    }
}

@OptIn(ExperimentalFoundationApi::class)
private fun Modifier.combinedClickableCompat(onClick: () -> Unit) = this.combinedClickable(onClick = onClick)

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun Dashboard(state: AppState, scope: ScopeView, d: DashboardView, host: StepHost) {
    Column(Modifier.padding(12.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) {
        d.error?.let { Text(it, color = MaterialTheme.colorScheme.error) }
        if (d.message.isNotEmpty()) Notice(d.message) {}
        PairsCard(d.kind, d.info)
        PairsCard("Status", d.status)
        FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            if (d.easySetup) {
                Button(onClick = { state.run(host) { it.startSetup(scope.server) } }) { Text("Easy setup…") }
            }
            d.commands.forEach { a ->
                OutlinedButton(onClick = { state.run(host) { it.startAction(d.page, a.index, null, 0uL) } }) {
                    Text(a.label)
                }
            }
        }
    }
}

@Composable
private fun PairsCard(title: String, rows: List<uniffi.vpnsmgr_mobile.Pair>) {
    Card(Modifier.fillMaxWidth()) {
        Column(Modifier.padding(12.dp)) {
            Text(title, fontWeight = FontWeight.SemiBold, modifier = Modifier.padding(bottom = 6.dp))
            rows.forEach { r ->
                Row {
                    Text(r.label, style = MaterialTheme.typography.bodySmall, modifier = Modifier.width(130.dp))
                    Text(r.value, style = MaterialTheme.typography.bodySmall)
                }
            }
        }
    }
}

@Composable
private fun Notice(text: String, buttons: @Composable () -> Unit) {
    Card(
        colors = CardDefaults.cardColors(containerColor = MaterialTheme.colorScheme.tertiaryContainer),
        modifier = Modifier.fillMaxWidth().padding(8.dp).testTag("notice"),
    ) {
        Column(Modifier.padding(12.dp)) {
            Text(text)
            Row { buttons() }
        }
    }
}

/** One row of a table as a card: the first column as its title. */
@Composable
fun RowCard(columns: List<String>, cells: List<String>, selected: Boolean, onClick: () -> Unit) {
    Card(
        colors = if (selected) CardDefaults.cardColors(containerColor = MaterialTheme.colorScheme.secondaryContainer)
        else CardDefaults.cardColors(),
        modifier = Modifier.fillMaxWidth().padding(horizontal = 8.dp, vertical = 4.dp)
            .combinedClickableCompat(onClick),
    ) {
        Column(Modifier.padding(10.dp)) {
            Text(cells.firstOrNull() ?: "", fontWeight = FontWeight.SemiBold)
            columns.drop(1).zip(cells.drop(1)).filter { it.second.isNotEmpty() }.forEach { (h, v) ->
                Row {
                    Text(h, style = MaterialTheme.typography.bodySmall, modifier = Modifier.width(120.dp))
                    Text(v, style = MaterialTheme.typography.bodySmall)
                }
            }
        }
    }
}

// ----- a page -----

@OptIn(ExperimentalMaterial3Api::class, ExperimentalLayoutApi::class)
@Composable
fun PageScreen(state: AppState, scope: ScopeView, entry: PageEntry, files: FilePicker) {
    var id by remember(scope, entry) { mutableStateOf(0UL) }
    var view by remember(scope, entry) { mutableStateOf<PageView?>(null) }
    var selected by remember(scope, entry) { mutableStateOf<Int?>(null) }
    var settingsForm by remember(scope, entry) { mutableStateOf<FormView?>(null) }
    var serial by remember(scope, entry) { mutableStateOf(0) }
    var sheet by remember(scope, entry) { mutableStateOf(false) }

    fun loaded(v: PageView?) {
        if (v == null) return
        view = v
        settingsForm = v.form
        serial++
        if ((selected ?: -1) >= v.table.rows.size) selected = null
    }

    val host = remember(scope, entry) {
        object : StepHost {
            override fun reload(fromServer: Boolean) {
                if (fromServer) state.load({ it.loadPage(id) }) { loaded(it) }
                else state.load({ it.pageView(id) }) { loaded(it) }
            }

            override fun showInvalid(form: FormView): Boolean {
                if (view?.kind != PageKind.SETTINGS) return false
                settingsForm = form
                serial++
                return true
            }
        }
    }
    DisposableEffect(scope, entry) {
        var gone = false
        state.load({ it.openPage(scope.server, scope.scope, entry.index) }) { pid ->
            if (gone) {
                // Left before the page opened.
                state.load({ it.closePage(pid) }) {}
            } else {
                id = pid
                host.reload(true)
            }
        }
        onDispose {
            gone = true
            val closing = id
            if (closing != 0uL) state.load({ it.closePage(closing) }) {}
        }
    }
    LaunchedEffect(view?.live, id) {
        if (view?.live == true) {
            while (true) {
                delay(5000)
                if (state.dialog == null && !sheet) state.refresh { it.loadPage(id) }?.let { loaded(it) }
            }
        }
    }
    val context = LocalContext.current
    val v = view
    Frame(state, entry.title, actions = {
        IconButton(onClick = { host.reload(true) }, modifier = Modifier.testTag("reload")) {
            Icon(Icons.Default.Refresh, "Reload")
        }
    }) { mod ->
        Column(mod) {
            if (v == null) {
                Text("Loading…", modifier = Modifier.padding(16.dp))
                return@Column
            }
            v.error?.let { Text(it, color = MaterialTheme.colorScheme.error, modifier = Modifier.padding(12.dp).testTag("page-error")) }
            v.notice?.let { n ->
                Notice(n.text) {
                    if (n.linkLabel != null && n.linkUrl != null) {
                        TextButton(onClick = {
                            context.startActivity(Intent(Intent.ACTION_VIEW, android.net.Uri.parse(n.linkUrl)))
                        }) { Text(n.linkLabel!!) }
                    }
                    if (n.restart) {
                        TextButton(onClick = { state.run(host) { it.restart(id) } }) { Text("Restart the service…") }
                    }
                }
            }
            when (v.kind) {
                PageKind.SETTINGS, PageKind.READ_ONLY -> {
                    val f = settingsForm
                    Column(Modifier.weight(1f).verticalScroll(rememberScrollState()).padding(16.dp)) {
                        v.description?.let { Text(it, style = MaterialTheme.typography.bodySmall, modifier = Modifier.padding(bottom = 8.dp)) }
                        if (f != null) {
                            val values = rememberValues(f, serial)
                            FormEditor(f, values, files)
                            Spacer(Modifier.padding(6.dp))
                            FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                                if (v.kind == PageKind.SETTINGS) {
                                    Button(
                                        onClick = { state.run(host) { it.saveSettings(id, values.toList()) } },
                                        enabled = !state.busy,
                                        modifier = Modifier.testTag("save"),
                                    ) { Text("Save") }
                                }
                                v.actions.forEach { a ->
                                    OutlinedButton(onClick = { state.run(host) { it.startAction(id, a.index, null, 0uL) } }) {
                                        Text(a.label)
                                    }
                                }
                            }
                        }
                    }
                }
                PageKind.LIST, PageKind.ITEMS -> {
                    val items = v.items
                    FlowRow(
                        Modifier.padding(horizontal = 8.dp),
                        horizontalArrangement = Arrangement.spacedBy(6.dp),
                    ) {
                        if (items != null) {
                            val row = selected?.toUInt()
                            if (items.canAddDelete) {
                                OutlinedButton(onClick = { state.run(host) { it.item(id, ItemOp.ADD, null) } }) { Text("Add…") }
                            }
                            Button(
                                onClick = { state.run(host) { it.saveItems(id) } },
                                enabled = items.dirty && !state.busy,
                                modifier = Modifier.testTag("save"),
                            ) { Text("Save") }
                            if (items.dirty) {
                                TextButton(onClick = {
                                    state.load({ it.discardItems(id); it.loadPage(id) }) { loaded(it) }
                                }) { Text("Discard") }
                            }
                            if (items.addNow) {
                                OutlinedButton(onClick = { state.run(host) { it.item(id, ItemOp.ADD_NOW, null) } }) { Text("Add rule now…") }
                            }
                            if (row != null) {
                                OutlinedButton(onClick = { state.run(host) { it.item(id, ItemOp.EDIT, row) } }) { Text("Edit…") }
                                if (items.canAddDelete) {
                                    OutlinedButton(onClick = { state.run(host) { it.item(id, ItemOp.DUPLICATE, row) } }) { Text("Duplicate") }
                                    OutlinedButton(onClick = { state.run(host) { it.item(id, ItemOp.DELETE, row) } }) { Text("Delete") }
                                }
                                OutlinedButton(onClick = {
                                    selected = (selected!! - 1).coerceAtLeast(0)
                                    state.run(host) { it.item(id, ItemOp.UP, row) }
                                }) { Text("Up") }
                                OutlinedButton(onClick = {
                                    selected = (selected!! + 1).coerceAtMost(v.table.rows.size - 1)
                                    state.run(host) { it.item(id, ItemOp.DOWN, row) }
                                }) { Text("Down") }
                                if (items.deleteNow) {
                                    OutlinedButton(onClick = { state.run(host) { it.item(id, ItemOp.DELETE_NOW, row) } }) { Text("Delete rule now…") }
                                }
                            }
                        } else {
                            v.actions.filter { !it.needsRow }.forEach { a ->
                                OutlinedButton(
                                    onClick = { state.run(host) { it.startAction(id, a.index, null, 0uL) } },
                                    modifier = Modifier.testTag("action-${a.label}"),
                                ) { Text(a.label) }
                            }
                        }
                    }
                    LazyColumn(Modifier.weight(1f)) {
                        v.description?.let { d ->
                            item { Text(d, style = MaterialTheme.typography.bodySmall, modifier = Modifier.padding(12.dp)) }
                        }
                        if (v.table.rows.isEmpty()) item { Text("Nothing to show.", modifier = Modifier.padding(16.dp)) }
                        itemsIndexed(v.table.rows) { i, cells ->
                            Column(Modifier.testTag("row-${cells.firstOrNull() ?: i}")) {
                                RowCard(v.table.columns, cells, selected == i) {
                                    selected = i
                                    if (items == null && v.actions.any { it.needsRow }) sheet = true
                                }
                            }
                        }
                    }
                }
            }
        }
        val row = selected
        if (sheet && row != null) {
            ModalBottomSheet(onDismissRequest = { sheet = false }) {
                Text(
                    v?.table?.rows?.getOrNull(row)?.firstOrNull() ?: "",
                    style = MaterialTheme.typography.titleMedium,
                    modifier = Modifier.padding(horizontal = 16.dp),
                )
                v?.actions?.filter { it.needsRow }?.forEach { a ->
                    ListItem(
                        headlineContent = { Text(a.label) },
                        modifier = Modifier.testTag("row-action-${a.label}").combinedClickableCompat {
                            sheet = false
                            val version = v?.rowsVersion ?: 0uL
                            state.run(host) { it.startAction(id, a.index, row.toUInt(), version) }
                        },
                    )
                }
                Spacer(Modifier.padding(16.dp))
            }
        }
    }
}
