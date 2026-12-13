package io.github.trueopenseat.vpnsmgr

import androidx.compose.ui.test.ExperimentalTestApi
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import androidx.compose.ui.test.performScrollToNode
import androidx.core.view.ViewCompat
import androidx.core.view.WindowInsetsCompat
import android.graphics.Bitmap
import android.view.KeyEvent
import org.junit.Assert.assertTrue
import java.io.File
import androidx.compose.ui.test.performTextClearance
import androidx.compose.ui.test.performTextInput
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import org.junit.Assume.assumeTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith

/**
 * The app against a real SoftEther VPN Server on the computer running the
 * emulator (10.0.2.2): add the server, trust it, connect, create a virtual
 * hub, then delete it after the confirmation.
 *
 * ./gradlew connectedDebugAndroidTest -Pandroid.testInstrumentationRunnerArguments.password=<password>
 * (and .port=<port> if not 5555)
 */
@OptIn(ExperimentalTestApi::class)
@RunWith(AndroidJUnit4::class)
class LiveServerTest {
    @get:Rule
    val rule = createAndroidComposeRule<MainActivity>()

    private val args = InstrumentationRegistry.getArguments()
    private val wait = 60_000L

    private fun typeInto(tag: String, text: String) {
        rule.onNodeWithTag(tag).performTextClearance()
        rule.onNodeWithTag(tag).performTextInput(text)
    }

    /** Saved for CI to upload: what the screens look like on the emulator. */
    private fun screenshot(name: String) {
        rule.waitForIdle()
        Thread.sleep(500)
        val bitmap = InstrumentationRegistry.getInstrumentation().uiAutomation.takeScreenshot() ?: return
        val dir = File(rule.activity.getExternalFilesDir(null), "screens").apply { mkdirs() }
        File(dir, "$name.png").outputStream().use { bitmap.compress(Bitmap.CompressFormat.PNG, 100, it) }
    }

    /** The whole button is above the navigation bar, so it can be tapped. */
    private fun assertAboveNavigationBar(tag: String) {
        rule.waitForIdle()
        val decor = rule.activity.window.decorView
        val nav = ViewCompat.getRootWindowInsets(decor)
            ?.getInsets(WindowInsetsCompat.Type.navigationBars())?.bottom ?: 0
        val bottom = rule.onNodeWithTag(tag).fetchSemanticsNode().boundsInWindow.bottom
        assertTrue("$tag ends at $bottom, under the navigation bar (${decor.height - nav})", bottom <= decor.height - nav + 1)
    }

    private fun pressBack() {
        InstrumentationRegistry.getInstrumentation().sendKeyDownUpSync(KeyEvent.KEYCODE_BACK)
        rule.waitForIdle()
    }

    private fun exists(tag: String) = rule.onAllNodes(hasTestTag(tag)).fetchSemanticsNodes().isNotEmpty()

    /** Back, again if the first only closed the keyboard, until `done`. */
    private fun backUntil(done: () -> Boolean) {
        repeat(3) {
            if (done()) return
            pressBack()
            Thread.sleep(300)
            rule.waitForIdle()
        }
        assertTrue("back did not get there", done())
    }

    @Test
    fun managesALiveServer() {
        val password = args.getString("password")
        assumeTrue("no -Pandroid.testInstrumentationRunnerArguments.password", password != null)
        val port = args.getString("port") ?: "5555"
        val hub = "LIVEANDROID"

        // A form: its buttons fully visible, and back closes it.
        rule.onNodeWithTag("add-server").performClick()
        rule.waitUntilExactlyOneExists(hasTestTag("field-name"), wait)
        screenshot("01-server-form")
        assertAboveNavigationBar("form-ok")
        assertAboveNavigationBar("form-cancel")
        backUntil { !exists("field-name") }

        // Add the server.
        rule.onNodeWithTag("add-server").performClick()
        rule.waitUntilExactlyOneExists(hasTestTag("field-name"), wait)
        typeInto("field-name", "live")
        typeInto("field-host", "10.0.2.2")
        typeInto("field-port", port)
        rule.onNodeWithTag("form-ok").performClick()
        rule.waitUntilExactlyOneExists(hasTestTag("server-live"), wait)
        screenshot("02-servers")

        // Dark colours, chosen in the app, then back to the phone's.
        fun pickTheme(t: Theme) {
            rule.onNodeWithContentDescription("More").performClick()
            rule.waitUntilExactlyOneExists(hasTestTag("menu-theme"), wait)
            rule.onNodeWithTag("menu-theme").performClick()
            rule.waitUntilExactlyOneExists(hasTestTag("theme-${t.name}"), wait)
            rule.onNodeWithTag("theme-${t.name}").performClick()
            rule.onNodeWithText("Close").performClick()
            rule.waitUntilDoesNotExist(hasTestTag("theme-${t.name}"), wait)
            assertTrue(rule.activity.application.let { (it as VpnsmgrApp).state.theme } == t)
        }
        pickTheme(Theme.Dark)
        screenshot("02-servers-dark")
        pickTheme(Theme.System)

        // Connect: the password, then the new certificate.
        rule.onNodeWithTag("server-live").performClick()
        rule.waitUntilExactlyOneExists(hasTestTag("field-password"), wait)
        typeInto("field-password", password!!)
        rule.onNodeWithTag("form-ok").performClick()
        rule.waitUntilExactlyOneExists(hasText("Trust this server?"), wait)
        rule.onNodeWithTag("confirm-ok").performClick()
        rule.waitUntilExactlyOneExists(hasTestTag("page-Hubs"), wait)
        // The official manager's IPsec question, once per server.
        rule.waitForIdle()
        Thread.sleep(2000)
        rule.onAllNodes(hasText("Not now")).fetchSemanticsNodes().firstOrNull()?.let {
            rule.onNodeWithText("Not now").performClick()
        }
        screenshot("03-server")

        // A settings page: Save pinned above the navigation bar; back returns.
        rule.onNodeWithTag("pages").performScrollToNode(hasTestTag("page-Keep-alive"))
        rule.onNodeWithTag("page-Keep-alive").performClick()
        rule.waitUntilExactlyOneExists(hasTestTag("save"), wait)
        screenshot("04-settings")
        assertAboveNavigationBar("save")
        backUntil { exists("pages") }

        // A field with the server's virtual hubs to choose from.
        rule.onNodeWithTag("pages").performScrollToNode(hasTestTag("page-IPsec / L2TP"))
        rule.onNodeWithTag("page-IPsec / L2TP").performClick()
        rule.waitUntilExactlyOneExists(hasTestTag("field-L2TP_DefaultHub_str"), wait)
        rule.onNodeWithTag("field-L2TP_DefaultHub_str").performScrollTo().performClick()
        rule.waitUntilExactlyOneExists(hasTestTag("pick-L2TP_DefaultHub_str-DEFAULT"), wait)
        screenshot("05-hub-choices")
        rule.onNodeWithTag("pick-L2TP_DefaultHub_str-DEFAULT").performClick()
        rule.waitUntilDoesNotExist(hasTestTag("pick-L2TP_DefaultHub_str-DEFAULT"), wait)
        backUntil { exists("pages") }
        rule.onNodeWithTag("pages").performScrollToNode(hasTestTag("page-Hubs"))

        // A virtual hub, created and deleted.
        rule.onNodeWithTag("page-Hubs").performClick()
        rule.waitUntilExactlyOneExists(hasTestTag("action-Create"), wait)
        screenshot("06-hubs")
        rule.onNodeWithTag("action-Create").performClick()
        rule.waitUntilExactlyOneExists(hasTestTag("field-HubName_str"), wait)
        screenshot("07-hub-form")
        typeInto("field-HubName_str", hub)
        rule.onNodeWithTag("form-ok").performClick()
        rule.waitUntilExactlyOneExists(hasTestTag("row-$hub"), wait)
        rule.onNodeWithTag("row-$hub").performClick()
        rule.waitUntilExactlyOneExists(hasTestTag("row-action-Delete"), wait)
        screenshot("08-row-actions")
        // Back closes the sheet; the row is still there.
        backUntil { !exists("row-action-Delete") }
        rule.onNodeWithTag("row-$hub").performClick()
        rule.waitUntilExactlyOneExists(hasTestTag("row-action-Delete"), wait)
        rule.onNodeWithTag("row-action-Delete").performClick()
        rule.waitUntilExactlyOneExists(hasTestTag("confirm-ok"), wait)
        screenshot("09-confirm")
        rule.onNodeWithTag("confirm-ok").performClick()
        rule.waitUntilDoesNotExist(hasTestTag("row-$hub"), wait)
    }
}
