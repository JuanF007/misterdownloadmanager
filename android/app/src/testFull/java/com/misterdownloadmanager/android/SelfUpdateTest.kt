package com.misterdownloadmanager.android

import android.content.pm.PackageInstaller
import com.misterdownloadmanager.android.SelfUpdate.About
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** What the full edition's updater accepts, and what it makes of the installer's answers. */
class SelfUpdateTest {
    private val here = About("com.misterdownloadmanager.android", 500, "full", setOf("aa"), 26)
    private val next = here.copy(code = 501)

    private fun refusal(file: About?) = SelfUpdate.refusal(here, file, 34)

    @Test
    fun `a newer version of the same app, edition and signer is good`() {
        assertNull(refusal(next))
    }

    @Test
    fun `the same or an older version is refused`() {
        assertEquals("version", refusal(here))
        assertEquals("version", refusal(here.copy(code = 499)))
    }

    @Test
    fun `another package is refused`() {
        assertEquals("package", refusal(next.copy(name = "com.example.other")))
        assertEquals("package", refusal(next.copy(name = "com.misterdownloadmanager.android.debug")))
    }

    @Test
    fun `another certificate, one more, or none is refused`() {
        assertEquals("signer", refusal(next.copy(signers = setOf("bb"))))
        assertEquals("signer", refusal(next.copy(signers = setOf("aa", "bb"))))
        assertEquals("signer", refusal(next.copy(signers = emptySet())))
        // Two apps without a readable certificate aren't the same signer.
        assertEquals("signer", SelfUpdate.refusal(here.copy(signers = emptySet()), next.copy(signers = emptySet()), 34))
    }

    @Test
    fun `the other edition is refused`() {
        assertEquals("edition", refusal(next.copy(edition = null)))
        assertEquals("edition", refusal(next.copy(edition = "play")))
    }

    @Test
    fun `a file that can't be read, or needs a newer Android, is refused`() {
        assertEquals("unreadable", refusal(null))
        assertEquals("incompatible", refusal(next.copy(minSdk = 35)))
        assertNull(refusal(next.copy(minSdk = 34)))
    }

    @Test
    fun `every status has its word`() {
        assertNull(SelfUpdate.outcome(PackageInstaller.STATUS_SUCCESS, null))
        val words = mapOf(
            PackageInstaller.STATUS_FAILURE to "failed",
            PackageInstaller.STATUS_FAILURE_BLOCKED to "blocked",
            PackageInstaller.STATUS_FAILURE_ABORTED to "cancelled",
            PackageInstaller.STATUS_FAILURE_INVALID to "invalid",
            PackageInstaller.STATUS_FAILURE_CONFLICT to "conflict",
            PackageInstaller.STATUS_FAILURE_STORAGE to "storage",
            PackageInstaller.STATUS_FAILURE_INCOMPATIBLE to "incompatible",
            PackageInstaller.STATUS_FAILURE_TIMEOUT to "timeout",
            99 to "failed",
        )
        for ((status, word) in words) assertEquals("$word\t", SelfUpdate.outcome(status, null))
    }

    @Test
    fun `a refusal by Play Protect or the phone's maker isn't the person's no`() {
        val aborted = PackageInstaller.STATUS_FAILURE_ABORTED
        assertTrue(SelfUpdate.outcome(aborted, "INSTALL_FAILED_VERIFICATION_FAILURE: Install not allowed")!!.startsWith("blocked\t"))
        assertTrue(SelfUpdate.outcome(aborted, "INSTALL_FAILED_USER_RESTRICTED: Install canceled by user")!!.startsWith("blocked\t"))
        assertTrue(SelfUpdate.outcome(aborted, "INSTALL_FAILED_ABORTED: User rejected permissions")!!.startsWith("cancelled\t"))
        assertTrue(SelfUpdate.outcome(PackageInstaller.STATUS_FAILURE_INVALID, "INSTALL_FAILED_VERSION_DOWNGRADE")!!.startsWith("version\t"))
    }

    @Test
    fun `the installer's message is one short line`() {
        assertEquals("failed\ta b c", SelfUpdate.outcome(1, "a\nb\tc\n"))
        assertEquals(200 + "failed\t".length, SelfUpdate.outcome(1, "x".repeat(5000))!!.length)
    }

    @Test
    fun `Android's installer, adb and MDM itself are no store`() {
        val own = "com.misterdownloadmanager.android"
        for (i in listOf("", own, "com.android.shell", "com.google.android.packageinstaller", "com.miui.packageinstaller")) {
            assertFalse(i, SelfUpdate.isStore(i, own))
        }
        for (i in listOf("com.android.vending", "org.fdroid.fdroid", "in.sunilpaulmathew.izzyondroid")) {
            assertTrue(i, SelfUpdate.isStore(i, own))
        }
    }
}
