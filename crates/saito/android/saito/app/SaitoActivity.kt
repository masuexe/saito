package saito.app

import android.Manifest
import android.app.AlertDialog
import android.content.Context
import android.content.pm.ActivityInfo
import android.content.pm.PackageManager
import android.content.res.Configuration
import android.graphics.Color
import android.os.Build
import android.os.Bundle
import android.system.Os
import android.text.Editable
import android.text.InputType
import android.text.Selection
import android.view.KeyEvent
import android.view.MotionEvent
import android.view.View
import android.view.WindowManager
import android.view.inputmethod.BaseInputConnection
import android.view.inputmethod.CompletionInfo
import android.view.inputmethod.EditorInfo
import android.view.inputmethod.ExtractedText
import android.view.inputmethod.ExtractedTextRequest
import android.view.inputmethod.InputMethodManager
import android.view.inputmethod.SurroundingText
import androidx.annotation.RequiresApi
import androidx.activity.OnBackPressedCallback
import androidx.activity.SystemBarStyle
import androidx.activity.enableEdgeToEdge
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat
import androidx.core.view.WindowInsetsControllerCompat
import com.google.androidgamesdk.GameActivity
import com.google.androidgamesdk.gametextinput.InputConnection
import com.google.androidgamesdk.gametextinput.Settings
import java.util.Locale
import saito.gamepad.SaitoGamepads

/**
 * The app's activity: Android's GameActivity, which loads the library (the manifest's android.app.lib_name) and runs
 * its android_main (crates/saito/src/activity.rs). A GameActivity's Java side sees input before native code (a
 * NativeActivity's doesn't), so a gamepad's events go to saito-gamepad first ([SaitoGamepads]), and winit, the
 * app's window, never makes touches of a stick's motion.
 */
class SaitoActivity : GameActivity() {
    companion object {
        const val NETTAI_PACKAGE = "net.n1gp.nettai"
        private const val REQ_RECORD_AUDIO = 1001

        @JvmStatic
        fun isNettaiInstalled(context: Context): Boolean =
            try {
                val pm = context.packageManager
                if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
                    pm.getPackageInfo(NETTAI_PACKAGE, PackageManager.PackageInfoFlags.of(0))
                } else {
                    @Suppress("DEPRECATION")
                    pm.getPackageInfo(NETTAI_PACKAGE, 0)
                }
                true
            } catch (_: PackageManager.NameNotFoundException) {
                false
            }
    }

    @Volatile
    private var hideStatusBarInLandscape: Boolean = false

    @Volatile
    private var readyForNative: Boolean = false

    /** Active Slint TextInput snapshot synced from Rust (UTF-16 offsets) for IME cursor drag (`S-316`). */
    private var fieldText: String = ""
    private var fieldSelStart: Int = 0
    private var fieldSelEnd: Int = 0
    private var activeTyping: Typing? = null
    private var keySurfaceView: View? = null

    fun isNettaiInstalled(): Boolean = isNettaiInstalled(this)

    override fun onCreate(savedInstanceState: Bundle?) {
        // Slint drops its window's OpenGL surface whenever the window is hidden, which the app does while it is in
        // the background, where Android takes the surface's window away (crates/saito/src/activity.rs). (Before the
        // library is loaded: none of its threads reads the environment yet.)
        Os.setenv("SLINT_DESTROY_WINDOW_ON_HIDE", "1", true)
        if (!isNettaiInstalled(this)) {
            SaitoStableSync.syncIfNeeded(this)
        }
        super.onCreate(savedInstanceState)
        if (isNettaiInstalled(this)) {
            val (title, message, exitLabel) = when (Locale.getDefault().language) {
                "ja" -> Triple(
                    "saito を起動できません",
                    "この端末で nettai アプリ（$NETTAI_PACKAGE）が検出されたため、saito の起動を拒否しました。先にアンインストールしてからもう一度お試しください。",
                    "終了",
                )
                "ko" -> Triple(
                    "saito를 실행할 수 없습니다",
                    "이 기기에서 nettai 앱($NETTAI_PACKAGE)이 감지되어 saito 실행이 거부되었습니다. 먼저 삭제한 후 다시 시도하세요.",
                    "종료",
                )
                else -> Triple(
                    "saito 拒绝启动",
                    "检测到设备中安装了 nettai 应用（$NETTAI_PACKAGE），saito 已拒绝启动。请先卸载后再试。",
                    "退出",
                )
            }
            AlertDialog.Builder(this)
                .setTitle(title)
                .setMessage(message)
                .setCancelable(false)
                .setPositiveButton(exitLabel) { _, _ -> finishAndRemoveTask() }
                .show()
            return
        }
        // The app draws under the bars, which are see-through, their icons light on its dark colors; its screens
        // keep out of them (onApplyWindowInsets).
        enableEdgeToEdge(SystemBarStyle.dark(Color.TRANSPARENT), SystemBarStyle.dark(Color.TRANSPARENT))
        // The keyboard comes up over the app, which keeps its size: shrunk to what the keyboard leaves, a phone's
        // layout would turn to the desktop's.
        window.setSoftInputMode(WindowManager.LayoutParams.SOFT_INPUT_ADJUST_NOTHING)
        applyStatusBarVisibility()
        readyForNative = true
        onBackPressedDispatcher.addCallback(this, object : OnBackPressedCallback(true) {
            override fun handleOnBackPressed() {
                if (readyForNative) {
                    systemBack()
                }
            }
        })
    }

    override fun onConfigurationChanged(newConfig: Configuration) {
        super.onConfigurationChanged(newConfig)
        applyStatusBarVisibility(newConfig.orientation)
    }

    override fun onWindowFocusChanged(hasFocus: Boolean) {
        super.onWindowFocusChanged(hasFocus)
        if (hasFocus) {
            applyStatusBarVisibility()
        }
    }

    fun setHideLandscapeStatusBar(hide: Boolean) {
        hideStatusBarInLandscape = hide
        runOnUiThread { applyStatusBarVisibility() }
    }

    /**
     * Lock or unlock the activity's screen orientation from Rust (`activity.rs`):
     * 0 = Auto (UNSPECIFIED), 1 = Portrait (PORTRAIT), 2 = Landscape (SENSOR_LANDSCAPE).
     */
    fun setScreenOrientation(mode: Int) {
        val target = when (mode) {
            1 -> ActivityInfo.SCREEN_ORIENTATION_PORTRAIT
            2 -> ActivityInfo.SCREEN_ORIENTATION_SENSOR_LANDSCAPE
            else -> ActivityInfo.SCREEN_ORIENTATION_UNSPECIFIED
        }
        runOnUiThread {
            if (requestedOrientation != target) {
                requestedOrientation = target
            }
        }
    }

    private fun applyStatusBarVisibility(orientation: Int = resources.configuration.orientation) {
        val controller = WindowCompat.getInsetsController(window, window.decorView)
        controller.systemBarsBehavior = WindowInsetsControllerCompat.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE
        if (hideStatusBarInLandscape && orientation == Configuration.ORIENTATION_LANDSCAPE) {
            controller.hide(WindowInsetsCompat.Type.statusBars())
        } else {
            controller.show(WindowInsetsCompat.Type.statusBars())
        }
    }

    /**
     * How far the bars and the cutouts reach into the window, handed to the app as its safe area
     * (crates/saito/src/activity.rs: `safe_area`). The surface is the whole window, so its content rect, which the
     * app read under a NativeActivity, says nothing of them.
     */
    override fun onApplyWindowInsets(view: View, insets: WindowInsetsCompat): WindowInsetsCompat {
        val safe = insets.getInsets(WindowInsetsCompat.Type.systemBars() or WindowInsetsCompat.Type.displayCutout())
        safeArea(safe.left, safe.top, safe.right, safe.bottom)
        return super.onApplyWindowInsets(view, insets)
    }

    private external fun safeArea(left: Int, top: Int, right: Int, bottom: Int)

    /** System back (Android 3-button nav bar Back or edge swipe back): handled on the app thread (`activity.rs`). */
    private external fun systemBack()

    /** Move the app task to the background when Back is pressed at the root menu. */
    fun moveToBackground() {
        runOnUiThread { moveTaskToBack(true) }
    }

    /** Whether Android's runtime RECORD_AUDIO permission is currently granted. */
    fun hasMicrophonePermission(): Boolean =
        checkSelfPermission(Manifest.permission.RECORD_AUDIO) == PackageManager.PERMISSION_GRANTED

    /** Request Android's runtime RECORD_AUDIO permission (delivering the outcome via [microphonePermissionResult]). */
    fun requestMicrophonePermission() {
        runOnUiThread {
            if (hasMicrophonePermission()) {
                microphonePermissionResult(true)
            } else {
                requestPermissions(arrayOf(Manifest.permission.RECORD_AUDIO), REQ_RECORD_AUDIO)
            }
        }
    }

    override fun onRequestPermissionsResult(requestCode: Int, permissions: Array<out String>, grantResults: IntArray) {
        super.onRequestPermissionsResult(requestCode, permissions, grantResults)
        if (requestCode == REQ_RECORD_AUDIO) {
            val granted = grantResults.isNotEmpty() && grantResults[0] == PackageManager.PERMISSION_GRANTED
            microphonePermissionResult(granted)
        }
    }

    private external fun microphonePermissionResult(granted: Boolean)

    override fun dispatchKeyEvent(event: KeyEvent): Boolean {
        if (SaitoGamepads.take(event)) return true
        if (readyForNative && event.keyCode == KeyEvent.KEYCODE_BACK) {
            if (event.action == KeyEvent.ACTION_UP && !event.isCanceled) {
                onBackPressedDispatcher.onBackPressed()
            }
            return true
        }
        return super.dispatchKeyEvent(event)
    }

    override fun dispatchGenericMotionEvent(event: MotionEvent): Boolean =
        SaitoGamepads.take(event) || super.dispatchGenericMotionEvent(event)

    /**
     * What the soft keyboard typed, to the field being typed in (crates/saito/src/activity.rs: `typed`): [before]
     * letters before the cursor and [after] after it erased, then [text] typed (a line break is Enter).
     */
    private external fun typed(before: Int, text: String, after: Int)

    /** Relative cursor movement (`-1` left, `+1` right, `Int.MIN_VALUE` Home, `Int.MAX_VALUE` End) (`S-316`). */
    private external fun moveCursor(delta: Int)

    /** Direct UTF-16 selection update from `InputConnection.setSelection(start, end)` (`S-316`). */
    private external fun selectRange(start: Int, end: Int)

    /** Called from Rust (`activity.rs`) whenever the focused Slint TextInput's text or cursor changes (`S-316`). */
    fun syncInputState(text: String, selStart: Int, selEnd: Int) {
        runOnUiThread {
            val s = selStart.coerceIn(0, text.length)
            val e = selEnd.coerceIn(0, text.length)
            if (text == fieldText && s == fieldSelStart && e == fieldSelEnd) {
                return@runOnUiThread
            }
            fieldText = text
            fieldSelStart = s
            fieldSelEnd = e
            val view = keySurfaceView ?: return@runOnUiThread
            val typing = activeTyping
            if (typing == null || !typing.isComposingNow()) {
                val imm = getSystemService(INPUT_METHOD_SERVICE) as? InputMethodManager
                imm?.updateSelection(view, s, e, -1, -1)
            }
        }
    }

    /**
     * The surface the app draws on, and what the soft keyboard types into it ([Typing]). GameTextInput's key
     * listener is taken off it, so a key (a hardware keyboard's) reaches GameActivity's `onKeyDown`, and so winit,
     * which makes them the app's keys and text, as a NativeActivity's did.
     */
    override fun createSurfaceView(): InputEnabledSurfaceView = KeySurface()

    private inner class KeySurface : InputEnabledSurfaceView(this@SaitoActivity) {
        init {
            setOnKeyListener(null)
            keySurfaceView = this
        }

        override fun onCreateInputConnection(outAttrs: EditorInfo): InputConnection {
            val field = textField()
            outAttrs.inputType = field.inputType
            outAttrs.imeOptions = field.imeOptions
            val s = fieldSelStart.coerceIn(0, fieldText.length)
            val e = fieldSelEnd.coerceIn(0, fieldText.length)
            outAttrs.initialSelStart = s
            outAttrs.initialSelEnd = e
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
                outAttrs.setInitialSurroundingText(fieldText)
            }
            return Typing(this).also { activeTyping = it }
        }
    }

    /**
     * What the keyboard is told it types into: a text field, so it composes as in any app (pinyin, kana and the rest
     * type no keys of their own); no editor of the keyboard's own over the app in landscape; the action key is Done
     * (Enter). (GameTextInput's connection, told no type, would be Android's fallback, which turns its text back
     * into keys.)
     */
    private fun textField() = EditorInfo().apply {
        inputType = InputType.TYPE_CLASS_TEXT
        imeOptions = EditorInfo.IME_ACTION_DONE or EditorInfo.IME_FLAG_NO_FULLSCREEN or EditorInfo.IME_FLAG_NO_EXTRACT_UI
    }

    /**
     * The soft keyboard's connection: its edits, said to the app ([typed]) in the order they come. The keyboard
     * edits a text of its own here (GameTextInput's, which says nothing to native code here: no listener), and the
     * field shows it as it goes: what is being composed (pinyin before its characters are chosen, a word before it
     * is done) is typed into the field, and typed over as it changes. Once nothing is being composed, what was
     * typed is the field's, and the keyboard's text is empty again: so the keyboard sees an empty field, and a
     * delete past its own text erases the field's letters. A key the keyboard sends that types or deletes is said
     * the same way, in order with the rest; any other (the arrows) is the activity's, as a hardware keyboard's.
     * (Winit 0.30 reads none of GameTextInput's state, which is why the app hears it this way.)
     */
    private inner class Typing(private val targetView: View) : InputConnection(this@SaitoActivity, targetView, Settings(textField(), false)) {
        /** The keyboard's text (GameTextInput's, the same throughout). */
        private val own: Editable = editable!!

        /** The keyboard's text, as the field shows it now. */
        private var shown = ""

        init {
            // (GameTextInput's connection takes the view's keys as it is made: they stay the activity's.)
            targetView.setOnKeyListener(null)
        }

        fun isComposingNow(): Boolean = own.isNotEmpty() || BaseInputConnection.getComposingSpanStart(own) >= 0

        override fun closeConnection() {
            if (activeTyping === this) activeTyping = null
            super.closeConnection()
        }

        private fun fieldSelectionBounds(): Pair<Int, Int> {
            val len = fieldText.length
            val a = fieldSelStart.coerceIn(0, len)
            val b = fieldSelEnd.coerceIn(0, len)
            return minOf(a, b) to maxOf(a, b)
        }

        override fun getTextBeforeCursor(length: Int, flags: Int): CharSequence? {
            if (isComposingNow()) return super.getTextBeforeCursor(length, flags)
            if (length <= 0) return ""
            val (start, _) = fieldSelectionBounds()
            val from = (start - length).coerceAtLeast(0)
            return fieldText.substring(from, start)
        }

        override fun getTextAfterCursor(length: Int, flags: Int): CharSequence? {
            if (isComposingNow()) return super.getTextAfterCursor(length, flags)
            if (length <= 0) return ""
            val (_, end) = fieldSelectionBounds()
            val to = (end + length).coerceAtMost(fieldText.length)
            return fieldText.substring(end, to)
        }

        override fun getSelectedText(flags: Int): CharSequence? {
            if (isComposingNow()) return super.getSelectedText(flags)
            val (start, end) = fieldSelectionBounds()
            return if (start < end) fieldText.substring(start, end) else null
        }

        @RequiresApi(Build.VERSION_CODES.S)
        override fun getSurroundingText(beforeLength: Int, afterLength: Int, flags: Int): SurroundingText? {
            if (isComposingNow()) return super.getSurroundingText(beforeLength, afterLength, flags)
            val (start, end) = fieldSelectionBounds()
            val from = (start - beforeLength.coerceAtLeast(0)).coerceAtLeast(0)
            val to = (end + afterLength.coerceAtLeast(0)).coerceAtMost(fieldText.length)
            return SurroundingText(fieldText.substring(from, to), start - from, end - from, from)
        }

        override fun getExtractedText(request: ExtractedTextRequest?, flags: Int): ExtractedText? {
            if (isComposingNow()) return super.getExtractedText(request, flags)
            val s = fieldSelStart.coerceIn(0, fieldText.length)
            val e = fieldSelEnd.coerceIn(0, fieldText.length)
            return ExtractedText().apply {
                text = fieldText
                startOffset = 0
                selectionStart = s
                selectionEnd = e
            }
        }

        override fun setSelection(start: Int, end: Int): Boolean {
            if (isComposingNow()) return edited { super.setSelection(start, end) }
            val s = start.coerceIn(0, fieldText.length)
            val e = end.coerceIn(0, fieldText.length)
            fieldSelStart = s
            fieldSelEnd = e
            val imm = getSystemService(INPUT_METHOD_SERVICE) as? InputMethodManager
            imm?.updateSelection(targetView, s, e, -1, -1)
            selectRange(s, e)
            return true
        }

        private fun stepCursor(delta: Int) {
            if (isComposingNow()) {
                edited { super.finishComposingText() }
            }
            val (start, end) = fieldSelectionBounds()
            val next = when (delta) {
                Int.MIN_VALUE -> 0
                Int.MAX_VALUE -> fieldText.length
                else -> {
                    val base = if (start != end) {
                        if (delta < 0) start else end
                    } else {
                        end
                    }
                    if (delta < 0) {
                        var pos = base
                        repeat((-delta).coerceAtMost(256)) {
                            if (pos > 0) pos = fieldText.offsetByCodePoints(pos, -1)
                        }
                        pos
                    } else {
                        var pos = base
                        repeat(delta.coerceAtMost(256)) {
                            if (pos < fieldText.length) pos = fieldText.offsetByCodePoints(pos, 1)
                        }
                        pos
                    }
                }
            }
            fieldSelStart = next
            fieldSelEnd = next
            val imm = getSystemService(INPUT_METHOD_SERVICE) as? InputMethodManager
            imm?.updateSelection(targetView, next, next, -1, -1)
            moveCursor(delta)
        }

        override fun commitText(text: CharSequence, newCursorPosition: Int): Boolean {
            // (A line break, which a single line's text drops, is Enter.)
            val lines = text.split('\n')
            edited { super.commitText(lines[0], newCursorPosition) }
            for (line in lines.drop(1)) {
                typed(0, "\n", 0)
                if (line.isNotEmpty()) edited { super.commitText(line, newCursorPosition) }
            }
            return true
        }

        override fun setComposingText(text: CharSequence, newCursorPosition: Int): Boolean =
            edited { super.setComposingText(text, newCursorPosition) }

        override fun setComposingRegion(start: Int, end: Int): Boolean = edited { super.setComposingRegion(start, end) }

        override fun finishComposingText(): Boolean = edited { super.finishComposingText() }

        override fun commitCompletion(text: CompletionInfo): Boolean = edited { super.commitCompletion(text) }

        override fun deleteSurroundingText(before: Int, after: Int): Boolean {
            val (start, end) = cursor()
            val length = own.length
            edited { super.deleteSurroundingText(before, after) }
            val pastBefore = before - start
            val pastAfter = after - (length - end)
            val cpBefore = if (pastBefore > 0 && !isComposingNow() && fieldText.isNotEmpty()) {
                val (s, _) = fieldSelectionBounds()
                val from = (s - pastBefore).coerceAtLeast(0)
                fieldText.codePointCount(from, s).coerceAtLeast(1)
            } else {
                pastBefore
            }
            val cpAfter = if (pastAfter > 0 && !isComposingNow() && fieldText.isNotEmpty()) {
                val (_, e) = fieldSelectionBounds()
                val to = (e + pastAfter).coerceAtMost(fieldText.length)
                fieldText.codePointCount(e, to).coerceAtLeast(1)
            } else {
                pastAfter
            }
            erasePast(cpBefore, cpAfter)
            return true
        }

        override fun deleteSurroundingTextInCodePoints(before: Int, after: Int): Boolean {
            val (start, end) = cursor()
            val text = own.toString()
            edited { super.deleteSurroundingTextInCodePoints(before, after) }
            erasePast(before - text.codePointCount(0, start), after - text.codePointCount(end, text.length))
            return true
        }

        override fun performEditorAction(action: Int): Boolean {
            edited { super.finishComposingText() }
            typed(0, "\n", 0)
            return true
        }

        override fun sendKeyEvent(event: KeyEvent): Boolean {
            val down = event.action == KeyEvent.ACTION_DOWN
            val char = event.getUnicodeChar(event.metaState)
            when {
                event.keyCode == KeyEvent.KEYCODE_DEL -> if (down) deleteSurroundingText(1, 0)
                event.keyCode == KeyEvent.KEYCODE_FORWARD_DEL -> if (down) deleteSurroundingText(0, 1)
                event.keyCode == KeyEvent.KEYCODE_ENTER || event.keyCode == KeyEvent.KEYCODE_NUMPAD_ENTER ->
                    if (down) performEditorAction(EditorInfo.IME_ACTION_DONE)
                event.keyCode == KeyEvent.KEYCODE_DPAD_LEFT -> if (down) stepCursor(-1)
                event.keyCode == KeyEvent.KEYCODE_DPAD_RIGHT -> if (down) stepCursor(1)
                event.keyCode == KeyEvent.KEYCODE_MOVE_HOME -> if (down) stepCursor(Int.MIN_VALUE)
                event.keyCode == KeyEvent.KEYCODE_MOVE_END -> if (down) stepCursor(Int.MAX_VALUE)
                // (A letter's key: its letter, after what was being composed. A dead key's accent, flagged in the
                // top bit, is no letter.)
                char > 0 && !Character.isISOControl(char) -> if (down) {
                    edited { super.finishComposingText() }
                    commitText(String(Character.toChars(char)), 1)
                }
                else -> return this@SaitoActivity.dispatchKeyEvent(event)
            }
            return true
        }

        /** The selection in the keyboard's text: where its cursor is (none: its end). */
        private fun cursor(): Pair<Int, Int> {
            val (start, end) = Selection.getSelectionStart(own) to Selection.getSelectionEnd(own)
            return if (start < 0 || end < 0) own.length to own.length else minOf(start, end) to maxOf(start, end)
        }

        /** Letters the keyboard deletes past its own text: the field's, erased. */
        private fun erasePast(before: Int, after: Int) {
            if (before > 0 || after > 0) typed(maxOf(before, 0), "", maxOf(after, 0))
        }

        /** [edit] made to the keyboard's text, and the field brought to it. */
        private inline fun edited(edit: () -> Boolean): Boolean {
            val done = edit()
            show()
            return done
        }

        /**
         * The field brought to the keyboard's text: what it shows of it erased back to where they differ, and the
         * rest typed. Once nothing is being composed, the text is the field's alone, and the keyboard's is emptied
         * (told it, so its cursor is where the field's text ends: its start).
         */
        private fun show() {
            val text = own.toString()
            var same = 0
            while (same < shown.length && same < text.length && shown[same] == text[same]) same++
            // (Not half of a letter of two units.)
            if (same > 0 && Character.isHighSurrogate(text[same - 1])) same--
            val erase = shown.codePointCount(same, shown.length)
            val put = text.substring(same)
            if (erase > 0 || put.isNotEmpty()) typed(erase, put, 0)
            if (BaseInputConnection.getComposingSpanStart(own) >= 0) {
                shown = text
            } else {
                shown = ""
                if (own.isNotEmpty()) {
                    own.clear()
                    endBatchEdit()
                }
            }
        }
    }
}
