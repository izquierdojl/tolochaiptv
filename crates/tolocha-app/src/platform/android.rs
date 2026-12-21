//! Android. The app keeps everything in its private storage. The system keystore is not
//! connected yet.

use std::path::PathBuf;
use std::sync::{Arc, OnceLock};

use jni::objects::{JObject, JString};
use jni::{JavaVM, jni_sig, jni_str};
use keyring_core::CredentialStore;
use slint::android::AndroidApp;
use slint::platform::WindowEvent;
use tolocha_ui::file_picker::{FilePicker, PickedFile};

use super::Dirs;

/// The `TolochaActivity` object, as the address of the global reference that android-activity
/// holds until the process ends.
static ACTIVITY: OnceLock<usize> = OnceLock::new();

/// Where the remote control keys go: the window, from the event loop.
static KEY_SINK: OnceLock<Box<dyn Fn(WindowEvent) + Send + Sync>> = OnceLock::new();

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
}

/// Only used without `internal_data_path`, which `android_main` passes as the root.
pub fn dirs() -> Dirs {
    Dirs {
        data: std::env::temp_dir().join("data"),
        cache: std::env::temp_dir().join("cache"),
    }
}

/// Without it, credentials go to a file in the private storage of the app.
pub fn keyring_store() -> Option<Arc<CredentialStore>> {
    None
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
}

/// Blocks until the user picks a document or cancels. Must run off the UI thread.
fn pick() -> jni::errors::Result<Option<PickedFile>> {
    let Some(&activity) = ACTIVITY.get() else {
        return Ok(None);
    };
    JavaVM::singleton()?.attach_current_thread(|env| {
        // SAFETY: `activity` is the global reference of the running activity (android-activity
        // keeps it for the life of the process), so it is a valid object on every thread.
        #[allow(unsafe_code)]
        let activity = unsafe { JObject::from_raw(env, activity as jni::sys::jobject) };
        let answer = env
            .call_method(
                &activity,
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
    })
}

/// `"<stored path>\t<original name>"`.
fn parse_answer(answer: &str) -> Option<PickedFile> {
    let (stored, name) = answer.split_once('\t')?;
    Some(PickedFile::Imported {
        original_name: name.to_owned(),
        stored: PathBuf::from(stored),
    })
}
