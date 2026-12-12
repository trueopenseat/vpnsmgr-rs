package io.github.trueopenseat.vpnsmgr

import android.app.Application
import uniffi.vpnsmgr_mobile.Manager

/** Holds the one `Manager` (the Rust screen model) for the whole app. */
class VpnsmgrApp : Application() {
    val manager: Manager by lazy {
        Manager(java.io.File(filesDir, "servers.toml").path, KeystoreSecrets(this))
    }
}
