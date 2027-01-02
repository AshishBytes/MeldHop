package dev.meldhop.app

import android.app.Application

class MeldHopApp : Application() {
    lateinit var engine: RelayEngine
        private set

    override fun onCreate() {
        super.onCreate()
        engine = RelayEngine(this)
        if (engine.peerJson != null) {
            engine.ensureListenerStarted()
            engine.probePeer()
        }
    }
}
