package dev.nexrelay.sender

import java.io.File

// Kotlin internal member names vary between Core and Full. Compile the
// call from Kotlin so the Java test can use a stable name in both variants.
object TestMigration {
    @JvmStatic
    fun copy(source: File, target: File) = InboxStore.migrateDatabaseFiles(source, target)
}
