package dev.nexrelay.sender;

final class RemoteInput {
    static boolean supported(String kind, String gesture, int dx, int dy) {
        switch (kind) {
            case "TypeText": return true;
            case "Scroll": return dx == 0 && dy != 0;
            case "Gesture": return "home".equals(gesture) || "back".equals(gesture);
            default: return false;
        }
    }
}
