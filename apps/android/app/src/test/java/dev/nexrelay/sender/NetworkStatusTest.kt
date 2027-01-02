package dev.nexrelay.sender

import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class NetworkStatusTest {
    @Test
    fun ranksLocalInterfacesBeforeCarrierData() {
        val sorted = listOf(
            "rmnet_data1" to "10.201.192.80",
            "rndis0" to "10.249.110.100",
            "wlan0" to "192.168.1.24",
            "ap0" to "192.168.43.1",
            "tun0" to "10.8.0.2"
        ).sortedBy { NetworkStatus.rankInterface(it.first, it.second) }

        assertEquals(listOf("ap0", "wlan0", "rndis0"), sorted.take(3).map { it.first })
        assertTrue(NetworkStatus.rankInterface("rndis0", "10.249.110.100") < NetworkStatus.rankInterface("rmnet_data1", "10.201.192.80"))
        assertTrue(NetworkStatus.rankInterface("wlan0", "192.168.1.24") < NetworkStatus.rankInterface("tun0", "10.8.0.2"))
    }
}
