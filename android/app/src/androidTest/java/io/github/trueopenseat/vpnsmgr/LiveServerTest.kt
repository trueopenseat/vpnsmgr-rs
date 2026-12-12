package io.github.trueopenseat.vpnsmgr

import androidx.compose.ui.test.ExperimentalTestApi
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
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

    @Test
    fun managesALiveServer() {
        val password = args.getString("password")
        assumeTrue("no -Pandroid.testInstrumentationRunnerArguments.password", password != null)
        val port = args.getString("port") ?: "5555"
        val hub = "LIVEANDROID"

        // Add the server.
        rule.onNodeWithTag("add-server").performClick()
        rule.waitUntilExactlyOneExists(hasTestTag("field-name"), wait)
        typeInto("field-name", "live")
        typeInto("field-host", "10.0.2.2")
        typeInto("field-port", port)
        rule.onNodeWithTag("form-ok").performClick()
        rule.waitUntilExactlyOneExists(hasTestTag("server-live"), wait)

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

        // A virtual hub, created and deleted.
        rule.onNodeWithTag("page-Hubs").performClick()
        rule.waitUntilExactlyOneExists(hasTestTag("action-Create"), wait)
        rule.onNodeWithTag("action-Create").performClick()
        rule.waitUntilExactlyOneExists(hasTestTag("field-HubName_str"), wait)
        typeInto("field-HubName_str", hub)
        rule.onNodeWithTag("form-ok").performClick()
        rule.waitUntilExactlyOneExists(hasTestTag("row-$hub"), wait)
        rule.onNodeWithTag("row-$hub").performClick()
        rule.waitUntilExactlyOneExists(hasTestTag("row-action-Delete"), wait)
        rule.onNodeWithTag("row-action-Delete").performClick()
        rule.waitUntilExactlyOneExists(hasTestTag("confirm-ok"), wait)
        rule.onNodeWithTag("confirm-ok").performClick()
        rule.waitUntilDoesNotExist(hasTestTag("row-$hub"), wait)
    }
}
