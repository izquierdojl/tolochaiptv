//! The two libmpv calls whose result the `libmpv2` crate discards: the playlist entry id that
//! `loadfile` returns and the one that `START_FILE` carries. The engine tells the files apart by
//! it.

use std::ffi::{CStr, CString, c_char};

use libmpv2::{EndFileReason, Mpv};
use libmpv2_sys as sys;

/// The events the engine uses.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum MpvEvent {
    StartFile {
        entry: i64,
    },
    FileLoaded,
    PlaybackRestart,
    EndFile {
        reason: EndFileReason,
        /// A negative `mpv_error` when the file failed.
        error: i32,
    },
    VideoReconfig,
    Flag {
        userdata: u64,
        value: bool,
    },
    Int {
        userdata: u64,
        value: i64,
    },
    Shutdown,
    /// Nothing happened for the time given to wait.
    Idle,
}

/// What `demuxer-cache-state` says, as far as the engine uses it.
#[derive(Debug, Clone, Default, PartialEq)]
pub(super) struct CacheState {
    /// The stretches that can be jumped to, in seconds.
    pub ranges: Vec<(f64, f64)>,
    /// The stream has ended or was cut.
    pub eof: bool,
    /// Nothing more is being read: the buffer is full, or there is nothing left.
    pub idle: bool,
}

pub(super) fn cache_state(mpv: &Mpv) -> Option<CacheState> {
    with_node(mpv, c"demuxer-cache-state", |node| {
        // SAFETY: `node` is valid while this closure runs.
        unsafe {
            let ranges = list_of(node, c"seekable-ranges")
                .iter()
                .filter_map(|range| {
                    Some((map_double(range, c"start")?, map_double(range, c"end")?))
                })
                .collect();
            CacheState {
                ranges,
                eof: map_flag(node, c"eof"),
                idle: map_flag(node, c"idle"),
            }
        }
    })
}

/// An entry of `track-list`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct RawTrack {
    pub id: i64,
    /// `video`, `audio` or `sub`.
    pub kind: String,
    pub language: Option<String>,
    pub title: Option<String>,
    pub codec: Option<String>,
    pub selected: bool,
}

pub(super) fn track_list(mpv: &Mpv) -> Option<Vec<RawTrack>> {
    with_node(mpv, c"track-list", |node| {
        if node.format != sys::mpv_format_MPV_FORMAT_NODE_ARRAY {
            return Vec::new();
        }
        // SAFETY: an array node holds `list`; everything is valid while this closure runs.
        unsafe {
            items(node)
                .iter()
                .filter_map(|track| {
                    Some(RawTrack {
                        id: map_int(track, c"id")?,
                        kind: map_string(track, c"type")?,
                        language: map_string(track, c"lang"),
                        title: map_string(track, c"title"),
                        codec: map_string(track, c"codec"),
                        selected: map_flag(track, c"selected"),
                    })
                })
                .collect()
        }
    })
}

/// Reads a property as a node and hands it to `read`, which copies what it needs.
fn with_node<T>(mpv: &Mpv, name: &CStr, read: impl FnOnce(&sys::mpv_node) -> T) -> Option<T> {
    let mut node = sys::mpv_node {
        u: sys::mpv_node__bindgen_ty_1 { int64: 0 },
        format: sys::mpv_format_MPV_FORMAT_NONE,
    };
    // SAFETY: the handle is alive, the name is null terminated and `node` is a valid place for a
    // result of the format asked for.
    let code = unsafe {
        sys::mpv_get_property(
            mpv.ctx.as_ptr(),
            name.as_ptr(),
            sys::mpv_format_MPV_FORMAT_NODE,
            (&raw mut node).cast(),
        )
    };
    if code < 0 {
        return None;
    }
    let value = read(&node);
    // SAFETY: frees, once, what mpv allocated for `node`; `value` borrows nothing from it.
    unsafe { sys::mpv_free_node_contents(&raw mut node) };
    Some(value)
}

/// How long [`wait_event`] waits at most.
const WAIT_SECONDS: f64 = 0.5;

/// Replaces what is playing with `url` and returns the playlist entry id of the new file.
/// Ids only grow during the life of the mpv core.
pub(super) fn loadfile(mpv: &Mpv, url: &str, options: &str) -> Result<i64, libmpv2::Error> {
    // `loadfile <url> <flags> <index> <options>` (mpv >= 0.38).
    let args = ["loadfile", url, "replace", "-1", options]
        .into_iter()
        .map(CString::new)
        .collect::<Result<Vec<_>, _>>()?;
    let mut pointers: Vec<*const c_char> = args.iter().map(|a| a.as_ptr()).collect();
    pointers.push(std::ptr::null());
    let mut result = sys::mpv_node {
        u: sys::mpv_node__bindgen_ty_1 { int64: 0 },
        format: sys::mpv_format_MPV_FORMAT_NONE,
    };
    // SAFETY: the handle is alive, `pointers` is a null-terminated array of strings that `args`
    // keeps alive during the call, and `result` is a valid place for the result.
    let code =
        unsafe { sys::mpv_command_ret(mpv.ctx.as_ptr(), pointers.as_mut_ptr(), &raw mut result) };
    if code < 0 {
        return Err(libmpv2::Error::Raw(code));
    }
    // SAFETY: `result` was filled by the successful command above.
    let entry = unsafe { map_int(&result, c"playlist_entry_id") };
    // SAFETY: frees, once, what mpv allocated for `result`; nothing borrows from it anymore.
    unsafe { sys::mpv_free_node_contents(&raw mut result) };
    entry.ok_or(libmpv2::Error::Null)
}

/// The integer under `key` when `node` is a map that has it.
///
/// # Safety
/// `node` must be a valid node filled by libmpv and not freed yet.
unsafe fn map_int(node: &sys::mpv_node, key: &CStr) -> Option<i64> {
    // SAFETY: the caller's guarantee about `node`.
    let value = unsafe { map_get(node, key) }?;
    // SAFETY: the format says which member of the union is set.
    if value.format == sys::mpv_format_MPV_FORMAT_INT64 {
        // SAFETY: as above.
        Some(unsafe { value.u.int64 })
    } else {
        None
    }
}

/// # Safety
/// As [`map_get`].
unsafe fn map_double(node: &sys::mpv_node, key: &CStr) -> Option<f64> {
    // SAFETY: the caller's guarantee about `node`.
    let value = unsafe { map_get(node, key) }?;
    // SAFETY: the format says which member of the union is set.
    if value.format == sys::mpv_format_MPV_FORMAT_DOUBLE {
        // SAFETY: as above.
        Some(unsafe { value.u.double_ })
    } else {
        None
    }
}

/// # Safety
/// As [`map_get`].
unsafe fn map_flag(node: &sys::mpv_node, key: &CStr) -> bool {
    // SAFETY: the caller's guarantee about `node`.
    unsafe { map_get(node, key) }.is_some_and(|value| {
        // SAFETY: the format says which member of the union is set.
        value.format == sys::mpv_format_MPV_FORMAT_FLAG && unsafe { value.u.flag } != 0
    })
}

/// The entries of an array or map node.
///
/// # Safety
/// `node` must be a valid array or map node filled by libmpv and not freed yet.
unsafe fn items(node: &sys::mpv_node) -> &[sys::mpv_node] {
    // SAFETY: the caller's guarantee: the node holds `list`, with `num` values.
    unsafe {
        match node.u.list.as_ref() {
            Some(list) if list.num > 0 => {
                std::slice::from_raw_parts(list.values, usize::try_from(list.num).unwrap_or(0))
            }
            _ => &[],
        }
    }
}

/// The entries of the array under `key`; empty when there is none.
///
/// # Safety
/// As [`map_get`].
unsafe fn list_of<'a>(node: &'a sys::mpv_node, key: &CStr) -> &'a [sys::mpv_node] {
    // SAFETY: the caller's guarantee about `node`, and the format says it is an array.
    unsafe {
        match map_get(node, key) {
            Some(value) if value.format == sys::mpv_format_MPV_FORMAT_NODE_ARRAY => items(value),
            _ => &[],
        }
    }
}

/// # Safety
/// As [`map_get`].
unsafe fn map_string(node: &sys::mpv_node, key: &CStr) -> Option<String> {
    // SAFETY: the caller's guarantee about `node`.
    let value = unsafe { map_get(node, key) }?;
    if value.format != sys::mpv_format_MPV_FORMAT_STRING {
        return None;
    }
    // SAFETY: a string node holds a null-terminated string.
    let text = unsafe { CStr::from_ptr(value.u.string) };
    Some(text.to_string_lossy().into_owned())
}

/// The value under `key` when `node` is a map that has it.
///
/// # Safety
/// `node` must be a valid node filled by libmpv and not freed yet.
unsafe fn map_get<'a>(node: &'a sys::mpv_node, key: &CStr) -> Option<&'a sys::mpv_node> {
    if node.format != sys::mpv_format_MPV_FORMAT_NODE_MAP {
        return None;
    }
    // SAFETY: a map node holds `list`, with `num` keys and `num` values.
    unsafe {
        let list = node.u.list.as_ref()?;
        (0..usize::try_from(list.num).ok()?)
            .find(|&i| CStr::from_ptr(*list.keys.add(i)) == key)
            .map(|i| &*list.values.add(i))
    }
}

/// Blocks until the next event the engine uses, or for half a second. Only one thread may wait on `client`, and the
/// wrapper's own `wait_event` must not be used on it.
pub(super) fn wait_event(client: &Mpv) -> MpvEvent {
    loop {
        // SAFETY: the handle is alive and only this thread waits on it, so the event and its
        // data stay valid until the next call, after they have been copied out below.
        let event = unsafe { &*sys::mpv_wait_event(client.ctx.as_ptr(), WAIT_SECONDS) };
        match event.event_id {
            sys::mpv_event_id_MPV_EVENT_NONE => return MpvEvent::Idle,
            sys::mpv_event_id_MPV_EVENT_SHUTDOWN => return MpvEvent::Shutdown,
            sys::mpv_event_id_MPV_EVENT_FILE_LOADED => return MpvEvent::FileLoaded,
            sys::mpv_event_id_MPV_EVENT_PLAYBACK_RESTART => return MpvEvent::PlaybackRestart,
            sys::mpv_event_id_MPV_EVENT_VIDEO_RECONFIG => return MpvEvent::VideoReconfig,
            sys::mpv_event_id_MPV_EVENT_START_FILE => {
                // SAFETY: the data of START_FILE is a `mpv_event_start_file`.
                let data = unsafe { &*event.data.cast::<sys::mpv_event_start_file>() };
                return MpvEvent::StartFile {
                    entry: data.playlist_entry_id,
                };
            }
            sys::mpv_event_id_MPV_EVENT_END_FILE => {
                // SAFETY: the data of END_FILE is a `mpv_event_end_file`.
                let data = unsafe { &*event.data.cast::<sys::mpv_event_end_file>() };
                return MpvEvent::EndFile {
                    reason: data.reason,
                    error: data.error,
                };
            }
            sys::mpv_event_id_MPV_EVENT_PROPERTY_CHANGE => {
                // SAFETY: the data of PROPERTY_CHANGE is a `mpv_event_property`.
                let property = unsafe { &*event.data.cast::<sys::mpv_event_property>() };
                let userdata = event.reply_userdata;
                if property.format == sys::mpv_format_MPV_FORMAT_FLAG {
                    // SAFETY: a flag property points to a C int.
                    let value = unsafe { *property.data.cast::<std::ffi::c_int>() } != 0;
                    return MpvEvent::Flag { userdata, value };
                }
                if property.format == sys::mpv_format_MPV_FORMAT_INT64 {
                    // SAFETY: an int64 property points to an `i64`.
                    let value = unsafe { *property.data.cast::<i64>() };
                    return MpvEvent::Int { userdata, value };
                }
            }
            _ => {}
        }
    }
}
