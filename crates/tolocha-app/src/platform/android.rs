//! Android. The app keeps everything in its private storage; credentials go to the Android
//! Keystore (research.md R-21).

use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};

use jni::objects::{JObject, JString};
use jni::{JavaVM, jni_sig, jni_str};
use keyring_core::CredentialStore;
use slint::android::AndroidApp;
use slint::android::android_activity::WindowManagerFlags;
use slint::platform::WindowEvent;
use tolocha_core::ports::BackupSink;
use tolocha_core::ports::{InstallOutcome, InstallSupport, Links, UpdateInstaller};
use tolocha_core::release::Apk;
use tolocha_ui::controllers::player::ScreenMode;
use tolocha_ui::file_picker::{FilePicker, NoPicker, PickedBackup, PickedFile};

use super::Dirs;
pub use super::system::proc::{processor_times, system_memory};

/// The `TolochaActivity` object, as the address of the global reference that android-activity
/// holds until the process ends.
static ACTIVITY: OnceLock<usize> = OnceLock::new();

/// The app, to change the flags of its window.
static APP: OnceLock<AndroidApp> = OnceLock::new();

/// Where the remote control keys go: the window, from the event loop.
static KEY_SINK: OnceLock<Box<dyn Fn(WindowEvent) + Send + Sync>> = OnceLock::new();

/// What to do when the app goes to the background.
static BACKGROUND_SINK: OnceLock<Box<dyn Fn() + Send + Sync>> = OnceLock::new();

/// Sets what runs when `TolochaActivity` is paused.
pub fn set_background_sink(sink: impl Fn() + Send + Sync + 'static) {
    let _ = BACKGROUND_SINK.set(Box::new(sink));
}

/// `TolochaActivity.onPause`: it runs on the UI thread of Java and must not wait there.
#[allow(unsafe_code)]
// SAFETY: JNI looks this symbol up by name; the two pointers that every native method gets
// are not used.
#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_izquierdojl_tolochaiptv_TolochaActivity_onBackground(
    _env: *mut std::ffi::c_void,
    _activity: *mut std::ffi::c_void,
) {
    if let Some(sink) = BACKGROUND_SINK.get() {
        sink();
    }
}

/// What to do when the app is on screen again.
static FOREGROUND_SINK: OnceLock<Box<dyn Fn() + Send + Sync>> = OnceLock::new();

/// Sets what runs when `TolochaActivity` is resumed.
pub fn set_foreground_sink(sink: impl Fn() + Send + Sync + 'static) {
    let _ = FOREGROUND_SINK.set(Box::new(sink));
}

/// `TolochaActivity.onResume`, on the UI thread of Java.
#[allow(unsafe_code)]
// SAFETY: JNI looks this symbol up by name; the two pointers that every native method gets
// are not used.
#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_izquierdojl_tolochaiptv_TolochaActivity_onForeground(
    _env: *mut std::ffi::c_void,
    _activity: *mut std::ffi::c_void,
) {
    if let Some(sink) = FOREGROUND_SINK.get() {
        sink();
    }
}

/// Sets what receives the keys that `TolochaActivity` passes on (T037).
pub fn set_key_sink(sink: impl Fn(WindowEvent) + Send + Sync + 'static) {
    let _ = KEY_SINK.set(Box::new(sink));
}

/// `TolochaActivity.onRemoteKey`: a remote control key that Slint does not deliver. It runs on
/// the UI thread of Java, not on the one of Slint, so the event is queued for it.
#[allow(unsafe_code)]
// SAFETY: JNI looks this symbol up by name; it takes only integers and the two pointers that
// every native method gets, which are not used.
#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_izquierdojl_tolochaiptv_TolochaActivity_onRemoteKey(
    _env: *mut std::ffi::c_void,
    _activity: *mut std::ffi::c_void,
    key_code: i32,
    action: i32,
    repeat: i32,
) {
    const ACTION_DOWN: i32 = 0;
    const ACTION_UP: i32 = 1;
    let (Some(text), Some(sink)) = (super::remote_keys::key_text(key_code), KEY_SINK.get()) else {
        return;
    };
    match action {
        ACTION_DOWN if repeat > 0 => sink(WindowEvent::KeyPressRepeated { text }),
        ACTION_DOWN => sink(WindowEvent::KeyPressed { text }),
        ACTION_UP => sink(WindowEvent::KeyReleased { text }),
        _ => {}
    }
}

/// Remembers the activity so the file picker can call it from any thread.
pub fn init(app: &AndroidApp) {
    let _ = ACTIVITY.set(app.activity_as_ptr() as usize);
    let _ = APP.set(app.clone());
}

/// The flag of the window that keeps the screen on; it needs no permission.
#[derive(Debug, Default)]
pub struct Awake;

impl Awake {
    #[allow(clippy::unused_self)]
    pub fn set(&mut self, on: bool) {
        let Some(app) = APP.get() else {
            return;
        };
        let (flag, none) = (
            WindowManagerFlags::KEEP_SCREEN_ON,
            WindowManagerFlags::empty(),
        );
        if on {
            app.set_window_flags(flag, none);
        } else {
            app.set_window_flags(none, flag);
        }
    }
}

/// Only used without `internal_data_path`, which `android_main` passes as the root.
pub fn dirs() -> Dirs {
    Dirs {
        data: std::env::temp_dir().join("data"),
        cache: std::env::temp_dir().join("cache"),
    }
}

/// Credentials in SharedPreferences, encrypted with a key that never leaves the Android
/// Keystore. If it fails to start, they go to a file in the private storage of the app.
pub fn keyring_store() -> Option<Arc<CredentialStore>> {
    match android_native_keyring_store::Store::new() {
        Ok(store) => Some(store),
        Err(err) => {
            log::warn!("the Android keystore is not available: {err}");
            None
        }
    }
}

/// The document picker of Android (SAF), through `TolochaActivity.pickPlaylist`.
#[derive(Debug, Clone, Copy, Default)]
pub struct AndroidFilePicker;

impl FilePicker for AndroidFilePicker {
    fn pick_playlist(&self) -> Option<PickedFile> {
        match pick() {
            Ok(picked) => picked,
            Err(err) => {
                log::warn!("the document picker failed: {err}");
                None
            }
        }
    }

    fn pick_backup(&self) -> Result<Option<PickedBackup>, NoPicker> {
        let path = document(call_text(jni_str!("pickBackup"), None))?;
        Ok(path.map(|path| PickedBackup {
            path: path.into(),
            temporary: true,
        }))
    }

    fn save_backup(&self, name: &str) -> Result<Option<Box<dyn BackupSink>>, NoPicker> {
        let address = document(call_text(jni_str!("createBackup"), Some(name)))?;
        let Some(address) = address else {
            return Ok(None);
        };
        let Some(cache) = answer("cachePath", call_text(jni_str!("cachePath"), None)) else {
            return Ok(None);
        };
        Ok(Some(Box::new(DocumentSink {
            address,
            temporary: std::path::Path::new(&cache).join("export.tolocha"),
            file: None,
            saved: false,
        })))
    }
}

/// A call of `TolochaActivity` that answers a text or nothing. Blocks: off the UI thread.
fn call_text(
    method: &'static jni::strings::JNIStr,
    argument: Option<&str>,
) -> jni::errors::Result<Option<String>> {
    Ok(with_activity(|env, activity| {
        let answer = match argument {
            Some(argument) => {
                let argument = env.new_string(argument)?;
                env.call_method(
                    activity,
                    method,
                    jni_sig!((JString) -> JString),
                    &[(&argument).into()],
                )?
            }
            None => env.call_method(activity, method, jni_sig!(() -> JString), &[])?,
        }
        .l()?;
        if answer.is_null() {
            return Ok(None);
        }
        Ok(Some(env.cast_local::<JString>(answer)?.try_to_string(env)?))
    })?
    .flatten())
}

/// The answer of a document picker, "!" meaning there is none.
fn document(answer: jni::errors::Result<Option<String>>) -> Result<Option<String>, NoPicker> {
    match answer {
        Ok(Some(text)) if text == "!" => Err(NoPicker),
        Ok(answer) => Ok(answer),
        Err(err) => {
            log::warn!("the document picker failed: {err}");
            Ok(None)
        }
    }
}

/// A backup written to the private cache, already encrypted, and then copied to the document.
struct DocumentSink {
    address: String,
    temporary: std::path::PathBuf,
    file: Option<std::fs::File>,
    saved: bool,
}

impl std::io::Write for DocumentSink {
    fn write(&mut self, data: &[u8]) -> std::io::Result<usize> {
        if self.file.is_none() {
            self.file = Some(std::fs::File::create(&self.temporary)?);
        }
        match self.file.as_mut() {
            Some(file) => file.write(data),
            None => Err(std::io::Error::other("closed")),
        }
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

impl BackupSink for DocumentSink {
    fn commit(mut self: Box<Self>) -> std::io::Result<()> {
        self.file = None;
        let path = self.temporary.to_string_lossy().into_owned();
        let saved = with_activity(|env, activity| {
            let address = env.new_string(&self.address)?;
            let path = env.new_string(&path)?;
            env.call_method(
                activity,
                jni_str!("saveBackup"),
                jni_sig!((JString, JString) -> bool),
                &[(&address).into(), (&path).into()],
            )?
            .z()
        });
        self.saved = answer("saveBackup", saved).unwrap_or(false);
        if self.saved {
            Ok(())
        } else {
            Err(std::io::Error::other("the document could not be written"))
        }
    }
}

impl Drop for DocumentSink {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.temporary);
        if !self.saved {
            let deleted = with_activity(|env, activity| {
                let address = env.new_string(&self.address)?;
                env.call_method(
                    activity,
                    jni_str!("deleteDocument"),
                    jni_sig!((JString) -> ()),
                    &[(&address).into()],
                )?
                .v()
            });
            answer("deleteDocument", deleted);
        }
    }
}

/// Takes or releases the lock that lets announcements of other devices in.
pub fn set_multicast(on: bool) {
    let done = with_activity(|env, activity| {
        env.call_method(
            activity,
            jni_str!("setMulticast"),
            jni_sig!((bool) -> ()),
            &[on.into()],
        )?
        .v()
    });
    answer("setMulticast", done);
}

/// The system installer, through `TolochaActivity` (specification 005, research.md R-54).
#[derive(Debug, Clone, Copy, Default)]
pub struct AndroidInstaller;

impl UpdateInstaller for AndroidInstaller {
    fn support(&self) -> InstallSupport {
        InstallSupport::Install
    }

    fn can_install(&self) -> bool {
        answer(
            "canInstall",
            with_activity(|env, activity| {
                env.call_method(activity, jni_str!("canInstall"), jni_sig!(() -> bool), &[])?
                    .z()
            }),
        )
        .unwrap_or(false)
    }

    fn open_permission(&self) {
        answer(
            "openInstallSettings",
            with_activity(|env, activity| {
                env.call_method(
                    activity,
                    jni_str!("openInstallSettings"),
                    jni_sig!(() -> ()),
                    &[],
                )?
                .v()
            }),
        );
    }

    fn free_space(&self, _: &Path) -> Option<u64> {
        let free = answer(
            "freeSpace",
            with_activity(|env, activity| {
                env.call_method(activity, jni_str!("freeSpace"), jni_sig!(() -> jlong), &[])?
                    .j()
            }),
        )?;
        u64::try_from(free).ok()
    }

    fn install(&self, path: &Path, apk: &Apk) -> InstallOutcome {
        let outcome = answer(
            "installPackage",
            with_activity(|env, activity| {
                let path = env.new_string(path.to_string_lossy())?;
                let hash = env.new_string(apk.sha256.as_deref().unwrap_or_default())?;
                env.call_method(
                    activity,
                    jni_str!("installPackage"),
                    jni_sig!((JString, jlong, JString) -> jint),
                    &[
                        jni::JValue::Object(&path),
                        jni::JValue::Long(i64::try_from(apk.size).unwrap_or(0)),
                        jni::JValue::Object(&hash),
                    ],
                )?
                .i()
            }),
        );
        match outcome {
            Some(0) => InstallOutcome::Opened,
            Some(1) => InstallOutcome::Invalid,
            Some(2) => InstallOutcome::OtherSignature,
            _ => InstallOutcome::Rejected,
        }
    }
}

/// Addresses open in the browser of the device, if it has one.
#[derive(Debug, Clone, Copy, Default)]
pub struct AndroidLinks;

impl Links for AndroidLinks {
    fn open(&self, url: &str) -> bool {
        answer(
            "openLink",
            with_activity(|env, activity| {
                let url = env.new_string(url)?;
                env.call_method(
                    activity,
                    jni_str!("openLink"),
                    jni_sig!((JString) -> bool),
                    &[jni::JValue::Object(&url)],
                )?
                .z()
            }),
        )
        .unwrap_or(false)
    }
}

/// The result of a call into the activity, logging its failure.
fn answer<T>(what: &str, result: jni::errors::Result<Option<T>>) -> Option<T> {
    result.unwrap_or_else(|err| {
        log::warn!("{what} failed: {err}");
        None
    })
}

/// Runs `f` with the running `TolochaActivity` on the current thread (attached to the JVM if it
/// is not yet). `None` before [`init`].
fn with_activity<T>(
    f: impl FnOnce(&mut jni::Env<'_>, &JObject<'_>) -> jni::errors::Result<T>,
) -> jni::errors::Result<Option<T>> {
    let Some(&activity) = ACTIVITY.get() else {
        return Ok(None);
    };
    JavaVM::singleton()?.attach_current_thread(|env| {
        // SAFETY: `activity` is the global reference of the running activity (android-activity
        // keeps it for the life of the process), so it is a valid object on every thread.
        #[allow(unsafe_code)]
        let activity = unsafe { JObject::from_raw(env, activity as jni::sys::jobject) };
        f(env, &activity).map(Some)
    })
}

/// Blocks until the user picks a document or cancels. Must run off the UI thread.
fn pick() -> jni::errors::Result<Option<PickedFile>> {
    Ok(with_activity(|env, activity| {
        let answer = env
            .call_method(
                activity,
                jni_str!("pickPlaylist"),
                jni_sig!(() -> JString),
                &[],
            )?
            .l()?;
        if answer.is_null() {
            return Ok(None);
        }
        let answer = env.cast_local::<JString>(answer)?.try_to_string(env)?;
        Ok(parse_answer(&answer))
    })?
    .flatten())
}

/// The refresh rate of the default display, from `WindowManager.getDefaultDisplay()`.
pub fn display_refresh_rate() -> Option<f64> {
    let read = with_activity(|env, activity| {
        let windows = env
            .call_method(
                activity,
                jni_str!("getWindowManager"),
                jni_sig!(() -> android.view.WindowManager),
                &[],
            )?
            .l()?;
        let display = env
            .call_method(
                &windows,
                jni_str!("getDefaultDisplay"),
                jni_sig!(() -> android.view.Display),
                &[],
            )?
            .l()?;
        env.call_method(
            &display,
            jni_str!("getRefreshRate"),
            jni_sig!(() -> float),
            &[],
        )?
        .f()
    });
    match read {
        Ok(rate) => rate.map(f64::from).filter(|r| *r > 0.0),
        Err(err) => {
            log::warn!("could not read the display rate: {err}");
            None
        }
    }
}

/// The mode of the default display, in its own pixels: the UI of a TV is often drawn smaller.
pub fn screen_mode() -> Option<ScreenMode> {
    let read = with_activity(|env, activity| {
        let windows = env
            .call_method(
                activity,
                jni_str!("getWindowManager"),
                jni_sig!(() -> android.view.WindowManager),
                &[],
            )?
            .l()?;
        let display = env
            .call_method(
                &windows,
                jni_str!("getDefaultDisplay"),
                jni_sig!(() -> android.view.Display),
                &[],
            )?
            .l()?;
        let mode = env
            .call_method(
                &display,
                jni_str!("getMode"),
                jni_sig!(() -> android.view.Display::Mode),
                &[],
            )?
            .l()?;
        let width = env
            .call_method(
                &mode,
                jni_str!("getPhysicalWidth"),
                jni_sig!(() -> int),
                &[],
            )?
            .i()?;
        let height = env
            .call_method(
                &mode,
                jni_str!("getPhysicalHeight"),
                jni_sig!(() -> int),
                &[],
            )?
            .i()?;
        let rate = env
            .call_method(
                &mode,
                jni_str!("getRefreshRate"),
                jni_sig!(() -> float),
                &[],
            )?
            .f()?;
        Ok((width, height, rate))
    });
    match read {
        Ok(mode) => mode.and_then(|(width, height, rate)| {
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            let millihertz = (rate * 1000.0).round() as u32;
            Some(ScreenMode {
                width: u32::try_from(width).ok()?,
                height: u32::try_from(height).ok()?,
                refresh_millihertz: Some(millihertz).filter(|r| *r > 0),
            })
        }),
        Err(err) => {
            log::warn!("could not read the display mode: {err}");
            None
        }
    }
}

/// The text of the `tolocha.args` extra of the intent that started the activity, with the
/// diagnostic options (contracts/diagnostics.md): `adb shell am start … --es tolocha.args "--mem"`.
pub fn intent_args() -> Option<String> {
    let read = with_activity(|env, activity| {
        let intent = env
            .call_method(
                activity,
                jni_str!("getIntent"),
                jni_sig!(() -> android.content.Intent),
                &[],
            )?
            .l()?;
        if intent.is_null() {
            return Ok(None);
        }
        let key = env.new_string("tolocha.args")?;
        let value = env
            .call_method(
                &intent,
                jni_str!("getStringExtra"),
                jni_sig!((JString) -> JString),
                &[jni::JValue::Object(&key)],
            )?
            .l()?;
        if value.is_null() {
            return Ok(None);
        }
        Ok(Some(env.cast_local::<JString>(value)?.try_to_string(env)?))
    });
    match read {
        Ok(text) => text.flatten(),
        Err(err) => {
            log::warn!("could not read the intent options: {err}");
            None
        }
    }
}

/// `"<stored path>\t<original name>"`.
fn parse_answer(answer: &str) -> Option<PickedFile> {
    let (stored, name) = answer.split_once('\t')?;
    Some(PickedFile::Imported {
        original_name: name.to_owned(),
        stored: PathBuf::from(stored),
    })
}
