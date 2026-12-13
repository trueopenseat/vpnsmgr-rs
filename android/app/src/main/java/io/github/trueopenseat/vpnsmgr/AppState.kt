package io.github.trueopenseat.vpnsmgr

import androidx.compose.material3.SnackbarHostState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext
import uniffi.vpnsmgr_mobile.FileOut
import uniffi.vpnsmgr_mobile.FormView
import uniffi.vpnsmgr_mobile.Manager
import uniffi.vpnsmgr_mobile.PageEntry
import uniffi.vpnsmgr_mobile.Pair
import uniffi.vpnsmgr_mobile.ScopeView
import uniffi.vpnsmgr_mobile.Step
import uniffi.vpnsmgr_mobile.TableView

/** Where the user is. */
sealed class Screen {
    data object Servers : Screen()
    data object About : Screen()
    data class Scope(val view: ScopeView) : Screen()
    data class Page(val scope: ScopeView, val entry: PageEntry) : Screen()
}

/** The dialog on top, if any. */
sealed class Dialog {
    data class Confirm(val step: Step.Confirm) : Dialog()
    /** A form; `serial` changes when the model sends it again (with errors). */
    data class Form(val form: FormView, val serial: Int) : Dialog()
    data class Details(val title: String, val rows: List<Pair>) : Dialog()
    data class Table(val title: String, val table: TableView) : Dialog()
    data class Message(val title: String, val text: String) : Dialog()
}

/**
 * What the page a step came from does after it: reload from the server,
 * redraw local edits, or show a settings form's errors.
 */
interface StepHost {
    fun reload(fromServer: Boolean) {}
    fun showInvalid(form: FormView): Boolean = false
}

object NoHost : StepHost

class AppState(val m: Manager, private val scope: CoroutineScope) {
    val stack = mutableStateListOf<Screen>(Screen.Servers)
    var dialog by mutableStateOf<Dialog?>(null)
    /** A call to the model is running: buttons wait. */
    var busy by mutableStateOf(false)
    val snackbar = SnackbarHostState()
    /** Files waiting for the system "save as" picker. */
    val toSave = mutableStateListOf<FileOut>()
    /** Bumped to make the server list read again. */
    var serversVersion by mutableStateOf(0)
    /** Light, dark or as the phone is; saved by whoever changes it. */
    var theme by mutableStateOf(Theme.System)
    /** A newer server build, by server id. */
    val updates = mutableStateOf(mapOf<String, uniffi.vpnsmgr_mobile.UpdateView>())

    /** Where a form's "Load file…" result goes; kept across Activities. */
    var opening: ((android.net.Uri, ByteArray) -> Unit)? = null
    /** The first Activity has started (and read the load warning). */
    var started = false

    private var host: StepHost = NoHost
    private var formSerial = 0
    private val lock = Mutex()

    val screen: Screen get() = stack.last()

    fun push(s: Screen) {
        stack.add(s)
    }

    fun back(): Boolean {
        if (stack.size <= 1) return false
        stack.removeAt(stack.lastIndex)
        return true
    }

    /**
     * Runs `call` on the model off the main thread, one at a time, then shows
     * the step it returns. Ignored while another call runs (double taps).
     */
    fun run(from: StepHost = host, call: (Manager) -> Step) {
        if (busy) return
        busy = true
        scope.launch {
            val step = try {
                lock.withLock { withContext(Dispatchers.IO) { call(m) } }
            } catch (e: Exception) {
                Step.Failed(e.message ?: e.toString())
            }
            busy = false
            show(step, from)
        }
    }

    /** Runs `call` off the main thread without showing a step. */
    fun <T> load(call: (Manager) -> T, then: (T) -> Unit) {
        scope.launch {
            val r = try {
                lock.withLock { withContext(Dispatchers.IO) { call(m) } }
            } catch (e: Exception) {
                null
            }
            if (r != null) then(r)
        }
    }

    /**
     * For refresh loops: runs `call` and waits for it, or returns null at
     * once while another call is running, so refreshes never pile up.
     */
    suspend fun <T> refresh(call: (Manager) -> T): T? {
        if (busy || lock.isLocked) return null
        return try {
            lock.withLock { withContext(Dispatchers.IO) { call(m) } }
        } catch (e: Exception) {
            null
        }
    }

    fun show(step: Step, from: StepHost) {
        host = from
        when (step) {
            is Step.Idle -> dialog = null
            is Step.Confirm -> dialog = Dialog.Confirm(step)
            is Step.Form -> dialog = Dialog.Form(step.form, ++formSerial)
            is Step.Invalid -> {
                // A page's own settings form, when no dialog is up; else
                // the form comes back as a dialog (also after "Are you sure?").
                if (dialog == null && from.showInvalid(step.form)) return
                dialog = Dialog.Form(step.form, ++formSerial)
            }
            is Step.Details -> dialog = Dialog.Details(step.title, step.rows)
            is Step.Table -> dialog = Dialog.Table(step.title, step.table)
            is Step.SaveFiles -> {
                dialog = null
                toSave.addAll(step.files)
            }
            is Step.Open -> {
                dialog = null
                openScope(step.scope)
            }
            is Step.Done -> {
                dialog = null
                if (step.message.isNotEmpty()) message(step.message)
                serversVersion++
                step.open?.let { openScope(it) }
                step.goTo?.let { title ->
                    val s = (screen as? Screen.Scope)?.view
                    s?.pages?.firstOrNull { it.title == title }?.let { push(Screen.Page(s, it)) }
                }
                if (step.open == null) from.reload(step.reload)
            }
            is Step.Failed -> dialog = Dialog.Message("Error", step.message)
        }
    }

    /** A newly connected server: show it, then ask what the official manager asks. */
    fun openScope(view: ScopeView) {
        val wasConnected = stack.any { it is Screen.Scope && it.view.server == view.server }
        push(Screen.Scope(view))
        serversVersion++
        if (!wasConnected && view.scope is uniffi.vpnsmgr_mobile.ScopeKind.Server) {
            run(NoHost) { it.afterConnect(view.server) }
            load({ it.checkUpdate(view.server) }) { u ->
                if (u != null) updates.value = updates.value + (view.server to u)
            }
        }
    }

    fun message(text: String) {
        scope.launch { snackbar.showSnackbar(text) }
    }
}
