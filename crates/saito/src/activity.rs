//! The app on Android (docs/app.md §7): the library the APK's activity loads (`libsaito.so`, this crate's library
//! built as one: packaging/android/package.sh; the manifest's `android.app.lib_name`; the activity is a
//! GameActivity: android/saito/app/SaitoActivity.kt), whose [`android_main`] android-activity calls on a thread of
//! its own once the activity is made; the activity, kept for the app's calls into Java ([`java`]); the safe area it
//! hands over; and the app's window on it. android-activity puts what the app writes to stdout and stderr on logcat
//! (tagged RustStdoutStderr), and a panic of this thread too (RustPanic).
//!
//! Slint's selector offers Android its own android-activity backend alone, which reads the activity's input itself
//! and lets the app hear none of it; so the app sets Slint's winit backend itself, its event loop the activity's
//! (kept first: [`android_main`]), with femtovg on the activity's OpenGL ES.
//!
//! The activity has a window to draw on only from winit's `resumed` to its `suspended`: Android takes it away while
//! the app is in the background, and gives a new one when it is back. Slint's winit backend makes its windows as soon
//! as its loop runs, and keeps them. So the app's window waits for the activity's (made at the loop's first wait,
//! before the activity's window is up, it would find nothing to draw on, and Slint would drop it for good), and goes
//! with it: hidden at each suspend, which drops Slint's winit window with its OpenGL surface (Slint does that on a
//! hide when `SLINT_DESTROY_WINDOW_ON_HIDE` is set, which the activity sets before the library starts), and shown at
//! each resume, made anew on the new window.

use i_slint_backend_winit::winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use i_slint_backend_winit::winit::platform::android::EventLoopBuilderExtAndroid;
use i_slint_backend_winit::winit::platform::android::activity::AndroidApp;
use i_slint_backend_winit::{CustomApplicationHandler, EventResult, SlintEvent, WinitWindowAccessor};
use saito_ui::AppWindow;
use slint::ComponentHandle;
use jni::EnvUnowned;
use jni::objects::{JObject, JString, JValue};
use jni::sys::jint;
use jni::{jni_sig, jni_str};
use slint::platform::{Key, WindowEvent};
use std::cell::OnceCell;
use std::sync::{Mutex, OnceLock};

/// The app's activity, as android-activity hands it over ([`android_main`]).
static ACTIVITY: OnceLock<AndroidApp> = OnceLock::new();

/// The safe area's insets in the window's pixels (left, top, right, bottom), as the activity last handed them over
/// ([`safe_area`]): none till it first has.
static SAFE_AREA: Mutex<Option<[i32; 4]>> = Mutex::new(None);

/// What the soft keyboard sent (`SaitoActivity.typed`, `moveCursor`, `selectRange`, on Android's main thread),
/// kept in strict FIFO order till the app's thread applies it ([`type_in`]).
static IME_ACTIONS: Mutex<Vec<ImeAction>> = Mutex::new(Vec::new());

/// An edit or cursor movement from Android's soft keyboard (`S-316`).
enum ImeAction {
    /// `before` letters before the cursor and `after` after it erased, then `text` typed.
    Typed { before: u32, after: u32, text: String },
    /// Relative arrow/home/end cursor movement (`i32::MIN` = Home, `i32::MAX` = End, else delta steps).
    MoveCursor(i32),
    /// Direct UTF-16 selection range from `InputConnection.setSelection(start, end)`.
    SelectRange(i32, i32),
}

thread_local! {
    /// The app's window, once made.
    static WINDOW: OnceCell<slint::Weak<AppWindow>> = const { OnceCell::new() };
}

/// The app, under tokio as the desktop's `main` runs it (main.rs), on this thread, which runs the activity's event
/// loop (winit's, through Slint) till the activity is gone. First the activity is kept (the window's loop is made on
/// it, and the app's calls into Java go through it), made ndk-context's context, and the certificate verifier given
/// it.
#[unsafe(no_mangle)]
fn android_main(activity: AndroidApp) {
    // The crates' JNI (saito-dialogs' pickers and clipboard, saito-nearby, saito-files) is on ndk-context's
    // context, and their Kotlin takes it as an `android.app.Activity`: android-activity 0.6.1 sets the Application
    // there (0.6.0 set the activity), on which the Kotlin's calls of an Activity's methods do nothing (a debuggable
    // app's JNI checks stop it at the first; a release build's pickers opened nothing).
    // SAFETY: android-activity set ndk-context before this thread began, and no other thread of the app's reads it
    // yet; the VM is the process's, and the activity a global reference GameActivity holds for the activity's life.
    unsafe {
        ndk_context::release_android_context();
        ndk_context::initialize_android_context(activity.vm_as_ptr(), activity.activity_as_ptr());
    }
    let _ = ACTIVITY.set(activity);
    let verifier = java(|env, activity| {
        let context = env.new_local_ref(activity)?;
        rustls_platform_verifier::android::init_with_env(env, context)
    });
    if let Err(why) = verifier {
        eprintln!("saito: setting up the certificate verifier: {why}");
    }
    let runtime = match tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build() {
        Ok(runtime) => runtime,
        Err(why) => return eprintln!("saito: starting tokio: {why}"),
    };
    if let Err(why) = runtime.block_on(async { tokio::task::block_in_place(crate::run) }) {
        eprintln!("saito: the app stopped: {why}");
    }
}

/// The app's activity, as [`android_main`] kept it.
fn activity() -> Result<&'static AndroidApp, String> {
    ACTIVITY.get().ok_or_else(|| "the app's activity wasn't handed over (android_main)".to_string())
}

/// `call` run with Java's environment (this thread attached to the VM, for as long as it lives) and the activity (an
/// `android.app.Activity`, which is a `Context`). What Java threw, or what went wrong, is the error, said.
pub(crate) fn java<T>(call: impl FnOnce(&mut jni::Env, &JObject) -> jni::errors::Result<T>) -> Result<T, String> {
    let app = activity()?;
    // SAFETY: the VM is the process's, valid for its life.
    let vm = unsafe { jni::JavaVM::from_raw(app.vm_as_ptr().cast()) };
    vm.attach_current_thread(|env| {
        // SAFETY: android-activity holds the activity as a global reference for the app's life.
        let activity = unsafe { JObject::from_raw(env, app.activity_as_ptr().cast()) };
        call(env, &activity)
    })
    .map_err(|e: jni::errors::Error| e.to_string())
}

/// Sync the active Slint `TextInput`'s text and UTF-16 selection offsets to `SaitoActivity` (`S-316`).
pub(crate) fn sync_input_state(text: &str, sel_start: i32, sel_end: i32) {
    let result = java(|env, activity| {
        let jtext = env.new_string(text)?;
        env.call_method(
            activity,
            jni_str!("syncInputState"),
            jni_sig!("(Ljava/lang/String;II)V"),
            &[JValue::Object(&jtext), JValue::Int(sel_start), JValue::Int(sel_end)],
        )?;
        Ok(())
    });
    if let Err(why) = result {
        crate::errors::log("syncing Android IME input state", &why);
    }
}

/// Ask Android's activity to hide or show the top status bar when in landscape orientation.
pub(crate) fn set_hide_landscape_status_bar(hide: bool) {
    let result = java(|env, activity| {
        env.call_method(activity, jni_str!("setHideLandscapeStatusBar"), jni_sig!("(Z)V"), &[JValue::Bool(hide)])?;
        Ok(())
    });
    if let Err(why) = result {
        crate::errors::log("setting landscape status bar visibility", &why);
    }
}

/// Ask Android's activity to lock or unlock screen orientation.
pub(crate) fn set_screen_orientation(lock: crate::settings::OrientationLock) {
    let mode = lock.as_android_mode();
    let result = java(|env, activity| {
        env.call_method(activity, jni_str!("setScreenOrientation"), jni_sig!("(I)V"), &[JValue::Int(mode)])?;
        Ok(())
    });
    if let Err(why) = result {
        crate::errors::log("setting Android screen orientation", &why);
    }
}

/// Move the Android task to the background when Back is pressed at the root menu.
pub(crate) fn move_to_background() {
    let result = java(|env, activity| {
        env.call_method(activity, jni_str!("moveToBackground"), jni_sig!("()V"), &[])?;
        Ok(())
    });
    if let Err(why) = result {
        crate::errors::log("moving Android task to background", &why);
    }
}

/// Whether Android's runtime `RECORD_AUDIO` permission is currently granted.
pub(crate) fn has_microphone_permission() -> bool {
    match java(|env, activity| {
        env.call_method(activity, jni_str!("hasMicrophonePermission"), jni_sig!("()Z"), &[])?.z()
    }) {
        Ok(granted) => granted,
        Err(why) => {
            crate::errors::log("checking Android microphone permission", &why);
            false
        }
    }
}

/// Trigger Android's runtime `RECORD_AUDIO` permission dialog.
pub(crate) fn request_microphone_permission() {
    let result = java(|env, activity| {
        env.call_method(activity, jni_str!("requestMicrophonePermission"), jni_sig!("()V"), &[])?;
        Ok(())
    });
    if let Err(why) = result {
        crate::errors::log("requesting Android microphone permission", &why);
        crate::mic_permission::on_android_result(false);
    }
}

/// Slint's winit backend on the activity's event loop.
pub(crate) fn select_backend() -> Result<(), slint::PlatformError> {
    let activity = activity().map_err(slint::PlatformError::Other)?.clone();
    let mut events = EventLoop::<SlintEvent>::with_user_event();
    events.with_android_app(activity);
    let backend = i_slint_backend_winit::Backend::builder()
        .with_renderer_name("femtovg")
        .with_event_loop_builder(events)
        .with_custom_application_handler(Box::new(Activity { window: false }))
        .build()?;
    slint::platform::set_platform(Box::new(backend)).map_err(|e| slint::PlatformError::Other(e.to_string()))
}

/// The app's window shown and its loop run, till the app quits (`slint::quit_event_loop`): the window hidden while
/// the app is in the background doesn't end it.
pub(crate) fn run(ui: &AppWindow) -> Result<(), slint::PlatformError> {
    WINDOW.with(|w| w.set(ui.as_weak())).unwrap_or_else(|_| unreachable!("the app's window is made once"));
    ui.show()?;
    slint::run_event_loop_until_quit()?;
    ui.hide()
}

/// The activity's native window size in physical pixels right now: winit 0.30 drops `MainEvent::WindowResized`
/// when it arrives while the activity is paused (e.g. returning from a portrait system picker to a landscape
/// activity, where `surfaceChanged` runs between `InitWindow` and `Resume`), leaving Slint's cached window size
/// stale. `winit::Window::inner_size()` reads `ANativeWindow_getWidth/Height` directly.
pub(crate) fn live_size(ui: &AppWindow) -> Option<slint::PhysicalSize> {
    let size = ui.window().with_winit_window(|w| w.inner_size())?;
    (size.width > 0 && size.height > 0).then(|| slint::PhysicalSize::new(size.width, size.height))
}

/// The safe area's insets into the UI (`safe-left` and the rest, Slint's `safe-area-insets` on the other systems,
/// which Slint's winit backend leaves empty on Android): how far the system bars and cutouts reach into the window,
/// which the activity hands over (`SaitoActivity.safeArea`, below). The window is the whole screen, under the bars
/// (GameActivity's content rect is all of it). Android changes them without a word from winit (as the phone turns,
/// a little after the window's new size), so they are read at each frame; they are nothing till Android first says.
pub(crate) fn safe_area(ui: &AppWindow) {
    let Some([left, top, right, bottom]) = *SAFE_AREA.lock().unwrap_or_else(|e| e.into_inner()) else { return };
    // (In the UI's units as they are now: Slint's scale is the system's times the unit.)
    let factor = ui.window().scale_factor();
    let edge = |pixels: i32| pixels.max(0) as f32 / factor;
    ui.set_safe_left(edge(left));
    ui.set_safe_top(edge(top));
    ui.set_safe_right(edge(right));
    ui.set_safe_bottom(edge(bottom));
}

/// `SaitoActivity.safeArea`: the safe area's insets as Android says them now, which the activity hands over on its
/// main thread whenever they change.
#[unsafe(no_mangle)]
extern "system" fn Java_saito_app_SaitoActivity_safeArea<'local>(_env: EnvUnowned<'local>, _activity: JObject<'local>, left: jint, top: jint, right: jint, bottom: jint) {
    *SAFE_AREA.lock().unwrap_or_else(|e| e.into_inner()) = Some([left, top, right, bottom]);
}

/// `SaitoActivity.systemBack`: Android's Back button or edge-back gesture, dispatched onto the app's event loop.
#[unsafe(no_mangle)]
extern "system" fn Java_saito_app_SaitoActivity_systemBack<'local>(_env: EnvUnowned<'local>, _activity: JObject<'local>) {
    if let Err(why) = slint::invoke_from_event_loop(|| {
        crate::with_app(|app| {
            if !app.system_back() {
                move_to_background();
            }
        });
    }) {
        crate::errors::log("handling Android system back", &why);
    }
}

/// `SaitoActivity.microphonePermissionResult`: Android's runtime `RECORD_AUDIO` dialog outcome.
#[unsafe(no_mangle)]
extern "system" fn Java_saito_app_SaitoActivity_microphonePermissionResult<'local>(_env: EnvUnowned<'local>, _activity: JObject<'local>, granted: jni::sys::jboolean) {
    crate::mic_permission::on_android_result(granted);
}

/// `SaitoActivity.typed`: the soft keyboard's edit, kept for the app's thread, which this wakes.
#[unsafe(no_mangle)]
extern "system" fn Java_saito_app_SaitoActivity_typed<'local>(mut env: EnvUnowned<'local>, _activity: JObject<'local>, before: jint, text: JString<'local>, after: jint) {
    let text = env.with_env(|env| text.try_to_string(env)).resolve::<jni::errors::LogErrorAndDefault>();
    push_ime_action(ImeAction::Typed { before: before.max(0) as u32, after: after.max(0) as u32, text });
}

/// `SaitoActivity.moveCursor`: DPAD/Home/End cursor movement from the soft keyboard (`S-316`).
#[unsafe(no_mangle)]
extern "system" fn Java_saito_app_SaitoActivity_moveCursor<'local>(_env: EnvUnowned<'local>, _activity: JObject<'local>, delta: jint) {
    push_ime_action(ImeAction::MoveCursor(delta));
}

/// `SaitoActivity.selectRange`: direct UTF-16 selection update from `InputConnection.setSelection` (`S-316`).
#[unsafe(no_mangle)]
extern "system" fn Java_saito_app_SaitoActivity_selectRange<'local>(_env: EnvUnowned<'local>, _activity: JObject<'local>, start: jint, end: jint) {
    push_ime_action(ImeAction::SelectRange(start, end));
}

fn push_ime_action(action: ImeAction) {
    IME_ACTIONS.lock().unwrap_or_else(|e| e.into_inner()).push(action);
    if let Err(why) = slint::invoke_from_event_loop(type_in) {
        crate::errors::log("dispatching soft keyboard event", &why);
    }
}

/// The soft keyboard's edits and cursor moves, in FIFO order, to the focused Slint `TextInput`: Backspace, Delete,
/// Arrow/Home/End keys, text commits, and direct selection offsets (`S-316`).
fn type_in() {
    let actions = std::mem::take(&mut *IME_ACTIONS.lock().unwrap_or_else(|e| e.into_inner()));
    with_window(|ui| {
        let press = |text: slint::SharedString| {
            ui.window().dispatch_event(WindowEvent::KeyPressed { text: text.clone() });
            ui.window().dispatch_event(WindowEvent::KeyReleased { text });
        };
        for action in actions {
            match action {
                ImeAction::Typed { before, after, text } => {
                    for _ in 0..before {
                        press(Key::Backspace.into());
                    }
                    for _ in 0..after {
                        press(Key::Delete.into());
                    }
                    if !text.is_empty() {
                        press(text.into());
                    }
                }
                ImeAction::MoveCursor(delta) => match delta {
                    i32::MIN => press(Key::Home.into()),
                    i32::MAX => press(Key::End.into()),
                    d if d < 0 => {
                        for _ in 0..d.unsigned_abs().min(256) {
                            press(Key::LeftArrow.into());
                        }
                    }
                    d if d > 0 => {
                        for _ in 0..(d as u32).min(256) {
                            press(Key::RightArrow.into());
                        }
                    }
                    _ => {}
                },
                ImeAction::SelectRange(start_utf16, end_utf16) => {
                    let (start_byte, end_byte) = crate::ime::resolve_utf16_selection(start_utf16, end_utf16);
                    let nav = ui.global::<saito_ui::Nav>();
                    nav.set_edit_sel_start(start_byte);
                    nav.set_edit_sel_end(end_byte);
                    nav.set_edit_sel_seq(nav.get_edit_sel_seq().wrapping_add(1));
                }
            }
        }
    });
}

fn with_window(f: impl FnOnce(&AppWindow)) {
    if let Some(ui) = WINDOW.with(|w| w.get().and_then(|w| w.upgrade())) {
        f(&ui);
    }
}

struct Activity {
    /// Whether the activity has its window.
    window: bool,
}

impl CustomApplicationHandler for Activity {
    fn resumed(&mut self, _: &ActiveEventLoop) -> EventResult {
        self.window = true;
        crate::lifecycle::came_back();
        // (Slint makes it on the activity's window once this returns.)
        with_window(|ui| {
            if !ui.window().is_visible()
                && let Err(e) = ui.show()
            {
                crate::errors::log("showing the window again", &e);
            }
        });
        EventResult::Propagate
    }

    fn suspended(&mut self, _: &ActiveEventLoop) -> EventResult {
        self.window = false;
        crate::lifecycle::went_background();
        with_window(|ui| {
            if let Err(e) = ui.hide() {
                crate::errors::log("hiding the window in the background", &e);
            }
        });
        EventResult::Propagate
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) -> EventResult {
        if self.window {
            return EventResult::Propagate;
        }
        // (Slint's own would make the app's window now: only the wait for its timers.)
        if let Some(next) = slint::platform::duration_until_next_timer_update() {
            event_loop.set_control_flow(ControlFlow::wait_duration(next));
        }
        EventResult::PreventDefault
    }
}
