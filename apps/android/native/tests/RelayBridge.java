package dev.nexrelay.sender;

import java.io.IOException;

// Runs the actual exported JNI symbols in a separate host JVM. Does not
// depend on an emulator or modify the Android application's classpath.
public final class RelayBridge {
    private native String createIdentity(String name) throws IOException;
    private native String peerFingerprint(String peer) throws IOException;
    private native String pair(String identity, String ticket) throws IOException;
    private native boolean safeClip(String text);

    private interface Call { void run() throws IOException; }

    private static void mustReject(Call call) {
        try {
            call.run();
            throw new AssertionError("invalid input was accepted");
        } catch (IOException expected) {
            // A Java exception is the bridge contract.
        }
    }

    public static void main(String[] args) throws IOException {
        System.loadLibrary("meldhop_android");
        RelayBridge relay = new RelayBridge();
        String valid = relay.createIdentity("Temporary test device");
        mustReject(() -> relay.createIdentity(""));
        for (String invalid : new String[] {null, "", "null", "[", "{}", "x".repeat(300_000)}) {
            mustReject(() -> relay.peerFingerprint(invalid));
            mustReject(() -> relay.pair(valid, invalid));
            mustReject(() -> relay.pair(invalid, "{}"));
        }
        if (relay.safeClip(null) || relay.safeClip("") || !relay.safeClip("ordinary note")) {
            throw new AssertionError("predicate or JNI exception state did not recover");
        }
        if (relay.createIdentity("Second fixture").isEmpty()) {
            throw new AssertionError("native library did not recover");
        }
    }
}
