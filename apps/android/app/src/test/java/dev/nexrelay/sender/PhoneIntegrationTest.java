package dev.nexrelay.sender;

import java.util.HashSet;
import java.util.Set;

public final class PhoneIntegrationTest {
    public static void main(String[] args) {
        Set<String> blocked = new HashSet<>();
        blocked.add("com.blocked.spam");

        // 1. Filtered app package is excluded cleanly
        if (NotificationMasker.filterAndMask("com.blocked.spam", "Hi", "Message", blocked, false) != null) {
            throw new AssertionError("Blocked package should return null");
        }

        // 2. OTP and verification codes are masked and NEVER permitted temporary preview
        String[] otpSamples = {
            "Your OTP is 492817",
            "Verification code: 123-456",
            "Use one-time passcode 883109",
            "Password: example"
        };
        for (String sample : otpSamples) {
            NotificationMasker.MaskResult r = NotificationMasker.filterAndMask("com.chat.app", "Alert", sample, blocked, false);
            if (r == null || !r.isSensitive || r.allowTemporaryPreview || r.maskedPreview.contains("492817") || r.maskedPreview.contains("883109")) {
                throw new AssertionError("OTP sample leaked or permitted preview: " + sample);
            }
        }

        // 3. Non-OTP sensitive content is masked by default, eligible ONLY for explicit per-item phone approval
        NotificationMasker.MaskResult bank = NotificationMasker.filterAndMask("com.bank.app", "Alert", "Your account balance changed", blocked, false);
        if (bank == null || !bank.isSensitive || !bank.allowTemporaryPreview || bank.maskedPreview.contains("balance")) {
            throw new AssertionError("Sensitive bank notification should be masked and require approval");
        }

        // 4. Ordinary benign message passes cleanly
        NotificationMasker.MaskResult normal = NotificationMasker.filterAndMask("com.chat.app", "Alex", "See you at 5pm", blocked, false);
        if (normal == null || normal.isSensitive || !"See you at 5pm".equals(normal.maskedPreview)) {
            throw new AssertionError("Benign notification mismatch");
        }

        System.out.println("Passed: NotificationMasker app filter, OTP blocking, sensitive masking and benign preview");
    }
}
