package dev.nexrelay.sender

import android.content.Context
import android.net.ConnectivityManager
import android.net.NetworkCapabilities
import java.net.Inet4Address
import java.net.NetworkInterface

object NetworkStatus {
    data class LocalNetInfo(
        val ipv4Addresses: List<String>,
        val hotspotLikely: Boolean,
        val wifiConnected: Boolean
    )

    fun rankInterface(name: String, host: String): Int {
        val n = name.lowercase()
        val isPrivate = host.startsWith("192.168.") || host.startsWith("10.") ||
            Regex("""^172\.(1[6-9]|2\d|3[0-1])\.""").containsMatchIn(host)
        if (n.startsWith("rmnet") || n.startsWith("ccmni") || n.startsWith("pdp") ||
            n.startsWith("tun") || n.startsWith("ppp")
        ) return 4
        if (n.startsWith("ap") || n.startsWith("swlan") || n.startsWith("softap") ||
            n.contains("wlan1") || host.startsWith("192.168.43.") || host.startsWith("192.168.137.")
        ) return 0
        if (n.startsWith("wlan")) return 1
        if (n.startsWith("rndis") || n.startsWith("eth") || n.startsWith("usb")) return 2
        if (isPrivate) return 3
        return 5
    }

    fun inspect(context: Context): LocalNetInfo {
        val raw = mutableListOf<Triple<Int, String, String>>()
        var hotspotLikely = false
        try {
            val ifaces = NetworkInterface.getNetworkInterfaces()
            while (ifaces != null && ifaces.hasMoreElements()) {
                val iface = ifaces.nextElement()
                if (!iface.isUp || iface.isLoopback) continue
                val name = iface.name.lowercase()
                val addrs = iface.inetAddresses
                while (addrs.hasMoreElements()) {
                    val addr = addrs.nextElement()
                    if (addr is Inet4Address && !addr.isLoopbackAddress) {
                        val host = addr.hostAddress ?: continue
                        val rank = rankInterface(name, host)
                        raw.add(Triple(rank, host, iface.name))
                        if (rank == 0) hotspotLikely = true
                    }
                }
            }
        } catch (_: Exception) {
        }

        val ips = raw.sortedWith(compareBy({ it.first }, { it.third.lowercase() }, { it.second }))
            .map { "${it.second} (${it.third})" }
        val cm = context.getSystemService(ConnectivityManager::class.java)
        val caps = cm?.getNetworkCapabilities(cm.activeNetwork)
        val wifiConnected = caps?.hasTransport(NetworkCapabilities.TRANSPORT_WIFI) == true
        return LocalNetInfo(ips, hotspotLikely, wifiConnected)
    }

    fun classifyPeerTransport(context: Context, peerIp: String?): String {
        val info = inspect(context)
        if (peerIp != null && (peerIp.startsWith("192.168.43.") || peerIp.startsWith("192.168.137."))) {
            return "Hotspot"
        }
        if (info.hotspotLikely) return "Hotspot"
        if (info.wifiConnected) return "Local Wi-Fi"
        return "Local network"
    }
}
