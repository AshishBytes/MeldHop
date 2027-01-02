package dev.nexrelay.sender

import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import java.net.Socket
import java.security.KeyPairGenerator
import java.security.KeyStore
import java.security.MessageDigest
import java.security.Principal
import java.security.PrivateKey
import java.security.cert.X509Certificate
import java.security.spec.ECGenParameterSpec
import javax.net.ssl.SSLContext
import javax.net.ssl.SSLServerSocketFactory
import javax.net.ssl.X509ExtendedKeyManager

/** Dedicated to LocalSend. Never offer MeldHop's paired identity to a LAN client. */
internal object LocalSendTls {
    private const val LEGACY_ALIAS = "meldhop.localsend.tls"
    private const val ALIAS = "meldhop.localsend.tls.v2"

    fun fingerprint(cert: X509Certificate): String =
        MessageDigest.getInstance("SHA-256").digest(cert.encoded).joinToString("") { "%02x".format(it) }

    @Synchronized
    fun server(): Pair<String, SSLServerSocketFactory> {
        val store = KeyStore.getInstance("AndroidKeyStore").apply { load(null) }
        // Rotate pre-v0.5.1 keys generated without DIGEST_NONE, which Conscrypt requires for TLS NONEwithECDSA.
        if (store.containsAlias(LEGACY_ALIAS)) {
            runCatching { store.deleteEntry(LEGACY_ALIAS) }
        }
        if (!store.containsAlias(ALIAS)) {
            val spec = KeyGenParameterSpec.Builder(ALIAS, KeyProperties.PURPOSE_SIGN)
                .setAlgorithmParameterSpec(ECGenParameterSpec("secp256r1"))
                .setDigests(
                    KeyProperties.DIGEST_NONE,
                    KeyProperties.DIGEST_SHA256,
                    KeyProperties.DIGEST_SHA384,
                    KeyProperties.DIGEST_SHA512
                )
                .build()
            KeyPairGenerator.getInstance(KeyProperties.KEY_ALGORITHM_EC, "AndroidKeyStore").apply {
                initialize(spec)
                generateKeyPair()
            }
        }
        val cert = store.getCertificate(ALIAS) as X509Certificate
        val key = store.getKey(ALIAS, null) as PrivateKey
        val manager = object : X509ExtendedKeyManager() {
            override fun getClientAliases(type: String?, issuers: Array<out Principal>?) = null
            override fun chooseClientAlias(types: Array<out String>?, issuers: Array<out Principal>?, socket: Socket?) = null
            override fun getServerAliases(type: String?, issuers: Array<out Principal>?) =
                if (type == "EC") arrayOf(ALIAS) else null
            override fun chooseServerAlias(type: String?, issuers: Array<out Principal>?, socket: Socket?) =
                if (type == "EC") ALIAS else null
            override fun chooseEngineServerAlias(type: String?, issuers: Array<out Principal>?, engine: javax.net.ssl.SSLEngine?) =
                if (type == "EC") ALIAS else null
            override fun getCertificateChain(alias: String?) = if (alias == ALIAS) arrayOf(cert) else null
            override fun getPrivateKey(alias: String?) = if (alias == ALIAS) key else null
        }
        val tls = SSLContext.getInstance("TLS")
        tls.init(arrayOf(manager), null, null)
        return fingerprint(cert) to tls.serverSocketFactory
    }
}
