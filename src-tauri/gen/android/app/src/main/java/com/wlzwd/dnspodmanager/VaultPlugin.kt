package com.wlzwd.dnspodmanager

import android.app.Activity
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import android.util.Base64
import app.tauri.annotation.Command
import app.tauri.annotation.InvokeArg
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Invoke
import app.tauri.plugin.Plugin
import java.security.KeyStore
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec

@InvokeArg
class VaultArgs {
    lateinit var input: String
    var seal: Boolean = false
}

@TauriPlugin
class VaultPlugin(activity: Activity) : Plugin(activity) {
    private val alias = "com.wlzwd.dnspodmanager.local.v1"

    private fun key(create: Boolean): SecretKey {
        val store = KeyStore.getInstance("AndroidKeyStore").apply { load(null) }
        (store.getKey(alias, null) as? SecretKey)?.let { return it }
        check(create)
        val gen = KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, "AndroidKeyStore")
        gen.init(KeyGenParameterSpec.Builder(alias, KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT)
            .setKeySize(256).setBlockModes(KeyProperties.BLOCK_MODE_GCM)
            .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE).build())
        return gen.generateKey()
    }

    @Command
    fun transform(invoke: Invoke) {
        try {
            val args = invoke.parseArgs(VaultArgs::class.java)
            val bytes = Base64.decode(args.input, Base64.NO_WRAP)
            val cipher = Cipher.getInstance("AES/GCM/NoPadding")
            val result = if (args.seal) {
                cipher.init(Cipher.ENCRYPT_MODE, key(true))
                check(cipher.iv.size == 12)
                cipher.iv + cipher.doFinal(bytes)
            } else {
                require(bytes.size >= 28)
                cipher.init(Cipher.DECRYPT_MODE, key(false), GCMParameterSpec(128, bytes, 0, 12))
                cipher.doFinal(bytes, 12, bytes.size - 12)
            }
            invoke.resolveObject(Base64.encodeToString(result, Base64.NO_WRAP))
            bytes.fill(0)
            result.fill(0)
        } catch (_: Exception) {
            invoke.reject("Android Keystore unavailable")
        }
    }
}
