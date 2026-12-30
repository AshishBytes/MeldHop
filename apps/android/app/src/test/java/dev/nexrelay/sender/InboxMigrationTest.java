package dev.nexrelay.sender;

import java.io.File;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;

public class InboxMigrationTest {
    @org.junit.Test
    public void runChecks() throws Exception {
        main(new String[0]);
    }

    public static void main(String[] args) throws Exception {
        migratesLegacySqliteAndSidecarsIdempotently();
        downloadCategoryMapsToLink();
    }

    public static void migratesLegacySqliteAndSidecarsIdempotently() throws Exception {
        File dir = Files.createTempDirectory("meldhop-db-migrate").toFile();
        try {
            // A directory in place of the WAL makes the copy fail even as root.
            // No target may appear, and a second helper must use the same live DB.
            File original = new File(dir, "original.db");
            File candidate = new File(dir, "candidate.db");
            File blocked = new File(dir, "candidate.db-wal");
            Files.write(original.toPath(), new byte[] {1});
            Files.write(new File(dir, "original.db-wal").toPath(), new byte[] {2});
            Files.createDirectory(blocked.toPath());
            if (!original.getName().equals(InboxStore.Companion.databaseForOpen(original, candidate))
                    || candidate.exists()) {
                throw new AssertionError("failed copy must retain the legacy DB");
            }
            Files.delete(blocked.toPath());
            if (!original.getName().equals(InboxStore.Companion.databaseForOpen(original, candidate))
                    || candidate.exists()) {
                throw new AssertionError("do not copy an open DB during another profile switch");
            }

            File legacy = new File(dir, "nexrelay.sqlite3");
            File legacyWal = new File(dir, "nexrelay.sqlite3-wal");
            File target = new File(dir, "meldhop.sqlite3");
            File targetWal = new File(dir, "meldhop.sqlite3-wal");

            Files.write(legacy.toPath(), "legacy-db".getBytes(StandardCharsets.UTF_8));
            Files.write(legacyWal.toPath(), "legacy-wal".getBytes(StandardCharsets.UTF_8));

            if (!TestMigration.copy(legacy, target)) {
                throw new AssertionError("expected legacy SQLite migration to run");
            }
            if (!"legacy-db".equals(new String(Files.readAllBytes(target.toPath()), StandardCharsets.UTF_8))) {
                throw new AssertionError("migrated DB mismatch");
            }
            if (!"legacy-wal".equals(new String(Files.readAllBytes(targetWal.toPath()), StandardCharsets.UTF_8))) {
                throw new AssertionError("migrated WAL mismatch");
            }

            Files.write(target.toPath(), "modern-db".getBytes(StandardCharsets.UTF_8));
            if (TestMigration.copy(legacy, target)) {
                throw new AssertionError("migration must be idempotent once target exists");
            }
            if (!"modern-db".equals(new String(Files.readAllBytes(target.toPath()), StandardCharsets.UTF_8))) {
                throw new AssertionError("existing target DB must never be overwritten");
            }
        } finally {
            File[] children = dir.listFiles();
            if (children != null) {
                for (File child : children) {
                    child.delete();
                }
            }
            dir.delete();
        }
    }

    public static void downloadCategoryMapsToLink() {
        InboxStore.InboxItem item = new InboxStore.InboxItem(
                1L,
                "https://example.invalid/archive.zip",
                "My PC",
                "2026-12-16 12:00:00",
                null,
                "download",
                "received",
                128L,
                "delivered",
                null
        );
        if (!"Link".equals(item.getCategory())) {
            throw new AssertionError("expected category Link, got " + item.getCategory());
        }
    }
}
