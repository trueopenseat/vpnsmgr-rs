package io.github.trueopenseat.vpnsmgr

import android.app.Application
import kotlinx.coroutines.MainScope
import uniffi.vpnsmgr_mobile.Manager

/**
 * Holds the one `Manager` (the Rust screen model) and the UI state for the
 * whole app, so both outlive an Activity that Android recreates.
 */
class VpnsmgrApp : Application() {
    val manager: Manager by lazy {
        Manager(java.io.File(filesDir, "servers.toml").path, KeystoreSecrets(this))
    }
    val state: AppState by lazy { AppState(manager, MainScope()).also { it.theme = Theme.load(this) } }
}
