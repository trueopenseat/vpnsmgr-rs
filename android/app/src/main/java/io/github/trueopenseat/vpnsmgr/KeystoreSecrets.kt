package io.github.trueopenseat.vpnsmgr

import android.content.Context
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import android.util.Base64
import java.security.KeyStore
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec
import uniffi.vpnsmgr_mobile.SecretStorage

/**
 * Passwords encrypted with an AES key that never leaves the Android
 * Keystore, kept in the app's private preferences.
 */
class KeystoreSecrets(context: Context) : SecretStorage {
    private val prefs = context.getSharedPreferences("secrets", Context.MODE_PRIVATE)

    private fun key(): SecretKey {
        val ks = KeyStore.getInstance("AndroidKeyStore").apply { load(null) }
        (ks.getKey(ALIAS, null) as SecretKey?)?.let { return it }
        val gen = KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, "AndroidKeyStore")
        gen.init(
            KeyGenParameterSpec.Builder(
                ALIAS,
                KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT,
            )
                .setBlockModes(KeyProperties.BLOCK_MODE_GCM)
                .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
                .build(),
        )
        return gen.generateKey()
    }

    override fun get(id: String): String? = try {
        prefs.getString(id, null)?.let {
            val raw = Base64.decode(it, Base64.NO_WRAP)
            val c = Cipher.getInstance(TRANSFORM)
            c.init(Cipher.DECRYPT_MODE, key(), GCMParameterSpec(128, raw, 0, 12))
            String(c.doFinal(raw, 12, raw.size - 12), Charsets.UTF_8)
        }
    } catch (e: Exception) {
        null
    }

    override fun set(id: String, password: String): Boolean = try {
        val c = Cipher.getInstance(TRANSFORM)
        c.init(Cipher.ENCRYPT_MODE, key())
        val out = c.iv + c.doFinal(password.toByteArray(Charsets.UTF_8))
        prefs.edit().putString(id, Base64.encodeToString(out, Base64.NO_WRAP)).apply()
        true
    } catch (e: Exception) {
        false
    }

    override fun delete(id: String) {
        prefs.edit().remove(id).apply()
    }

    private companion object {
        const val ALIAS = "vpnsmgr"
        const val TRANSFORM = "AES/GCM/NoPadding"
    }
}
