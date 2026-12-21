//! Android. The app keeps everything in its private storage. The system keystore is not
//! connected yet.

use std::path::PathBuf;
use std::sync::{Arc, OnceLock};

use jni::objects::{JObject, JString};
use jni::{JavaVM, jni_sig, jni_str};
use keyring_core::CredentialStore;
use slint::android::AndroidApp;
use tolocha_ui::file_picker::{FilePicker, PickedFile};

use super::Dirs;

/// The `TolochaActivity` object, as the address of the global reference that android-activity
/// holds until the process ends.
static ACTIVITY: OnceLock<usize> = OnceLock::new();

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
