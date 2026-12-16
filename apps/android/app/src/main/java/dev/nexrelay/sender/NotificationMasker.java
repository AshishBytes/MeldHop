package dev.nexrelay.sender;

import java.util.Locale;
import java.util.Set;

/**
 * Pure JVM privacy filter & notification content masker.
 * Blocks OTP/verification codes from caching, forwarding, or logging.
 */
public final class NotificationMasker {
    public static final class MaskResult {
        public final String maskedPreview;
        public final boolean isSensitive;
        public final boolean allowTemporaryPreview;

        public MaskResult(String maskedPreview, boolean isSensitive, boolean allowTemporaryPreview) {
            this.maskedPreview = maskedPreview;
            this.isSensitive = isSensitive;
            this.allowTemporaryPreview = allowTemporaryPreview;
        }
    }

    private NotificationMasker() {}

    public static boolean containsOtpOrSecret(String text) {
        if (text == null || text.isEmpty()) return false;
        String lower = text.toLowerCase(Locale.ROOT);
        String[] markers = {
            "otp", "verification code", "one time", "one-time",
            "passcode", "password", "security code", "secret key",
            "auth code", "private key", "bearer ", "cvv", "pin:"
        };
        for (String m : markers) {
            if (lower.contains(m)) return true;
        }
        int digitCount = 0;
        boolean allDigitsOrDashOrSpace = true;
        int run = 0;
        for (int i = 0; i < text.length(); i++) {
            char c = text.charAt(i);
            if (Character.isDigit(c)) {
                digitCount++;
                run++;
                if (run >= 5 && run <= 8) return true;
            } else {
                run = 0;
                if (!Character.isWhitespace(c) && c != '-') {
                    allDigitsOrDashOrSpace = false;
                }
            }
        }
        return digitCount >= 4 && digitCount <= 8 && allDigitsOrDashOrSpace;
    }

    public static boolean isSensitiveKeyword(String text) {
        if (text == null || text.isEmpty()) return false;
        String lower = text.toLowerCase(Locale.ROOT);
        String[] markers = {"2fa", "bank", "balance", "private", "confidential", "ssn", "account"};
        for (String m : markers) {
            if (lower.contains(m)) return true;
        }
        return false;
    }

    public static MaskResult filterAndMask(
        String packageName,
        String title,
        String body,
        Set<String> blockedPackages,
        boolean systemSensitiveFlag
    ) {
        if (packageName != null && blockedPackages != null && blockedPackages.contains(packageName)) {
            return null;
        }
        String combined = ((title == null ? "" : title) + " " + (body == null ? "" : body)).trim();
        if (containsOtpOrSecret(combined)) {
            return new MaskResult("Filtered sensitive verification / OTP code", true, false);
        }
        if (systemSensitiveFlag || isSensitiveKeyword(combined)) {
            return new MaskResult("Hidden sensitive content (requires phone approval to preview)", true, true);
        }
        String snippet = body == null ? "" : body.trim();
        if (snippet.length() > 140) {
            snippet = snippet.substring(0, 137) + "...";
        }
        return new MaskResult(snippet.isEmpty() ? "(no preview text)" : snippet, false, false);
    }
}
