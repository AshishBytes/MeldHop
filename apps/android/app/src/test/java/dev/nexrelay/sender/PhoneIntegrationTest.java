package dev.nexrelay.sender;

import java.util.HashSet;
import java.util.Set;

public final class PhoneIntegrationTest {
    @org.junit.Test
    public void runChecks() throws Exception {
        main(new String[0]);
    }

    public static void main(String[] args) {
        for (int mask = 0; mask < 16; mask++) {
            PhoneAccess a = new PhoneAccess((mask&1)!=0, (mask&2)!=0, (mask&4)!=0, (mask&8)!=0);
            if (a.any() != (mask != 0)) throw new AssertionError("empty grants");
            for (int other = 0; other < 16; other++) {
                PhoneAccess b = new PhoneAccess((other&1)!=0, (other&2)!=0, (other&4)!=0, (other&8)!=0);
                if (a.stillAllowed(b) != ((mask & ~other) == 0)) throw new AssertionError("revoked grant");
            }
        }
        if (RemoteInput.supported("PointerTap", "", 0, 0)
                || RemoteInput.supported("Gesture", "recents", 0, 0)
                || RemoteInput.supported("Scroll", "", 1, 0)
                || !RemoteInput.supported("Gesture", "back", 0, 0)
                || !RemoteInput.supported("Scroll", "", 0, 2)) throw new AssertionError("unsupported input");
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
