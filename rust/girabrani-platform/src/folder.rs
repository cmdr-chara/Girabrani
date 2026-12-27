//! Scoped folder access. Both hosts invoke the importer on a worker thread
//! while the selected directory is readable. Only Android trees can grant persistent access.
#[cfg(not(target_env = "ohos"))]
use std::sync::Mutex;
use std::{fs::File, io, path::PathBuf};

pub struct Document {
    pub relative: PathBuf,
    location: String,
    #[cfg(target_os = "android")]
    pub persistent: bool,
}

#[cfg(target_os = "android")]
pub fn linked_document(uri: String) -> girabrani_library::LinkedDocument {
    girabrani_library::LinkedDocument {
        uri,
        open: super::android::open_document,
    }
}

impl Document {
    pub fn link(&self) -> Option<girabrani_library::LinkedDocument> {
        #[cfg(target_os = "android")]
        if self.persistent {
            return Some(linked_document(self.location.clone()));
        }
        None
    }

    pub fn open(&self) -> io::Result<File> {
        #[cfg(target_os = "android")]
        return super::android::open_document(&self.location);
        #[cfg(not(target_os = "android"))]
        File::open(&self.location)
    }
}

pub type Selection = io::Result<Option<Vec<Document>>>;

/// MediaStore supplies these fields without opening the audio file.
#[cfg(target_os = "android")]
pub struct DeviceTrack {
    pub relative: PathBuf,
    pub uri: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub duration_ms: u32,
}

#[cfg(target_os = "android")]
pub type DeviceSelection = io::Result<Option<DeviceScan>>;

#[cfg(target_os = "android")]
pub struct DeviceScan {
    pub tracks: Vec<DeviceTrack>,
    /// An unchanged index has no rows. A new, empty scan is still distinct.
    pub unchanged: bool,
    pub stamp: Option<DeviceStamp>,
}

#[cfg(target_os = "android")]
pub struct DeviceStamp {
    key: Vec<u8>,
    rows: usize,
}

#[cfg(target_os = "android")]
impl DeviceStamp {
    fn matches(&self, key: &[u8], local_count: usize) -> bool {
        !key.is_empty() && self.key == key && local_count >= self.rows
    }
}

// Keep this session-only: a future process must first restore the durable
// catalog. The caller confirms the stamp only after a successful commit.
#[cfg(target_os = "android")]
static LAST_DEVICE: Mutex<Option<DeviceStamp>> = Mutex::new(None);

#[cfg(target_os = "android")]
pub fn remember_device(stamp: Option<DeviceStamp>) {
    *LAST_DEVICE.lock().unwrap() = stamp;
}

#[cfg(not(target_env = "ohos"))]
enum Import {
    Folder(Box<dyn FnOnce(Selection) + Send>),
    #[cfg(target_os = "android")]
    Device {
        tracks: Vec<DeviceTrack>,
        finish: Box<dyn FnOnce(DeviceSelection) + Send>,
    },
}

#[cfg(not(target_env = "ohos"))]
struct Request {
    id: i32,
    active: Box<dyn Fn() -> bool + Send>,
    import: Import,
}

#[cfg(not(target_env = "ohos"))]
static PENDING: Mutex<Option<Request>> = Mutex::new(None);

#[cfg(not(target_env = "ohos"))]
fn take(id: i32) -> Option<Request> {
    PENDING.lock().unwrap().take_if(|request| request.id == id)
}

#[cfg(not(target_env = "ohos"))]
pub fn cancel() {
    PENDING.lock().unwrap().take();
}

#[cfg(not(target_env = "ohos"))]
fn register(active: impl Fn() -> bool + Send + 'static, import: Import) -> Option<i32> {
    use std::sync::atomic::{AtomicU32, Ordering};
    // Match FOLDER_REQUESTS in MusicFolder.kt, outside Rune's 0x525x codes.
    // A late provider result must not reach a subsequent picker.
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let id = 0x6000 + (NEXT.fetch_add(1, Ordering::Relaxed) % 0x1000) as i32;
    let mut slot = PENDING.lock().unwrap();
    if slot.is_some() {
        return None;
    }
    *slot = Some(Request {
        id,
        active: Box::new(active),
        import,
    });
    Some(id)
}

#[cfg(not(target_env = "ohos"))]
pub fn choose(
    _link: bool,
    active: impl Fn() -> bool + Send + 'static,
    import: impl FnOnce(Selection) + Send + 'static,
) -> bool {
    let Some(id) = register(active, Import::Folder(Box::new(import))) else {
        return false;
    };
    #[cfg(target_os = "android")]
    if !super::android::choose_folder(id, _link) {
        take(id);
        return false;
    }
    #[cfg(target_os = "ios")]
    unsafe {
        girabrani_choose_folder(id, ios_result);
    }
    true
}

/// Check current MediaStore audio access without requesting a permission dialog.
#[cfg(target_os = "android")]
pub fn device_permitted() -> bool {
    super::android::host_action("devicePermitted")
}

#[cfg(target_os = "android")]
pub fn choose_device(
    active: impl Fn() -> bool + Send + 'static,
    import: impl FnOnce(DeviceSelection) + Send + 'static,
) -> bool {
    let device = Import::Device {
        tracks: Vec::new(),
        finish: Box::new(import),
    };
    let Some(id) = register(active, device) else {
        return false;
    };
    if !super::android::choose_device(id) {
        take(id);
        return false;
    }
    true
}

#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_cmdrchara_girabrani_AudioHost_devicePending(
    _env: jni::JNIEnv,
    _host: jni::objects::JObject,
    id: i32,
) -> jni::sys::jboolean {
    PENDING
        .lock()
        .unwrap()
        .as_ref()
        .is_some_and(|request| request.id == id && matches!(request.import, Import::Device { .. }))
        .into()
}

#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_cmdrchara_girabrani_AudioHost_deviceMatches(
    env: jni::JNIEnv,
    _host: jni::objects::JObject,
    stamp: jni::objects::JByteArray,
) -> jni::sys::jboolean {
    let Ok(key) = env.convert_byte_array(stamp) else {
        return false.into();
    };
    LAST_DEVICE
        .lock()
        .unwrap()
        .as_ref()
        .is_some_and(|previous| previous.matches(&key, girabrani_library::local_count()))
        .into()
}

#[cfg(target_os = "android")]
fn device_tracks(bytes: &[u8]) -> Option<Vec<DeviceTrack>> {
    let rows = std::str::from_utf8(bytes).ok()?.strip_suffix('\0')?;
    let mut fields = rows.split('\0');
    let mut tracks = Vec::new();
    while let Some(relative) = fields.next() {
        let uri = fields.next()?;
        if !uri.starts_with("content://media/")
            || relative.contains('\\')
            || relative
                .split('/')
                .any(|part| matches!(part, "" | "." | ".."))
        {
            return None;
        }
        tracks.push(DeviceTrack {
            relative: relative.into(),
            uri: uri.to_owned(),
            title: fields.next()?.to_owned(),
            artist: fields.next()?.to_owned(),
            album: fields.next()?.to_owned(),
            duration_ms: fields.next()?.parse().ok()?,
        });
    }
    Some(tracks)
}

#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_cmdrchara_girabrani_AudioHost_deviceBatch(
    env: jni::JNIEnv,
    _host: jni::objects::JObject,
    id: i32,
    bytes: jni::objects::JByteArray,
) -> jni::sys::jboolean {
    // Decode outside the picker lock so cancellation stays responsive.
    let Some(batch) = env
        .convert_byte_array(bytes)
        .ok()
        .and_then(|b| device_tracks(&b))
    else {
        return false.into();
    };
    let mut slot = PENDING.lock().unwrap();
    let Some(Request {
        import: Import::Device { tracks, .. },
        ..
    }) = slot.as_mut().filter(|request| request.id == id)
    else {
        return false.into();
    };
    tracks.extend(batch);
    true.into()
}

#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_cmdrchara_girabrani_AudioHost_deviceResult(
    env: jni::JNIEnv,
    _host: jni::objects::JObject,
    id: i32,
    status: i32,
    stamp: jni::objects::JByteArray,
) {
    let Some(Request {
        import: Import::Device { tracks, finish },
        ..
    }) = take(id)
    else {
        return;
    };
    // Match DEVICE_* in MusicFolder.kt. A stale or failed query cannot
    // bless a previous index, even if the caller drops the result.
    if status == 4 && tracks.is_empty() {
        return finish(Ok(Some(DeviceScan {
            tracks,
            unchanged: true,
            stamp: None,
        })));
    }
    remember_device(None);
    finish(match status {
        0 => {
            let stamp = if !stamp.is_null() {
                env.convert_byte_array(stamp)
                    .ok()
                    .filter(|key| !key.is_empty())
                    .map(|key| DeviceStamp {
                        key,
                        rows: tracks.len(),
                    })
            } else {
                None
            };
            Ok(Some(DeviceScan {
                tracks,
                unchanged: false,
                stamp,
            }))
        }
        1 => Ok(None),
        2 => Err(io::ErrorKind::PermissionDenied.into()),
        _ => Err(io::Error::other("Cannot read the audio index")),
    });
}

#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_cmdrchara_girabrani_AudioHost_folderActive(
    _env: jni::JNIEnv,
    _host: jni::objects::JObject,
    id: i32,
) -> jni::sys::jboolean {
    PENDING
        .lock()
        .unwrap()
        .as_ref()
        .is_some_and(|request| request.id == id && (request.active)())
        .into()
}

#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_cmdrchara_girabrani_AudioHost_folderResult(
    mut env: jni::JNIEnv,
    _host: jni::objects::JObject,
    id: i32,
    files: jni::objects::JObjectArray,
    failed: jni::sys::jboolean,
    linked: jni::sys::jboolean,
) {
    let Some(Request {
        import: Import::Folder(finish),
        ..
    }) = take(id)
    else {
        return;
    };
    if failed != 0 {
        return finish(Err(io::ErrorKind::PermissionDenied.into()));
    }
    if files.is_null() {
        return finish(Ok(None));
    }
    let mut read = || -> jni::errors::Result<Vec<Document>> {
        let count = env.get_array_length(&files)?;
        let mut string = |i| -> jni::errors::Result<String> {
            let value = jni::objects::JString::from(env.get_object_array_element(&files, i)?);
            let value = env.auto_local(value);
            Ok(env.get_string(&value)?.into())
        };
        (0..count)
            .step_by(2)
            .map(|i| {
                Ok(Document {
                    relative: string(i)?.into(),
                    location: string(i + 1)?,
                    persistent: linked != 0,
                })
            })
            .collect()
    };
    finish(read().map(Some).map_err(io::Error::other));
}

#[cfg(target_os = "ios")]
unsafe extern "C" {
    fn girabrani_choose_folder(
        id: i32,
        callback: extern "C" fn(i32, *const std::ffi::c_char, bool),
    );
}

#[cfg(target_os = "ios")]
extern "C" fn ios_result(id: i32, path: *const std::ffi::c_char, failed: bool) {
    let Some(Request {
        import: Import::Folder(finish),
        active,
        ..
    }) = take(id)
    else {
        return;
    };
    if failed {
        return finish(Err(io::ErrorKind::PermissionDenied.into()));
    }
    if path.is_null() {
        return finish(Ok(None));
    }
    // Swift keeps the security scope and C string alive until this call returns.
    let path = unsafe { std::ffi::CStr::from_ptr(path) };
    let root = PathBuf::from(path.to_string_lossy().as_ref());
    finish(scan(root, &active));
}

/// Every file under `root`, or `None` when the import was cancelled meanwhile.
#[cfg(not(target_os = "android"))]
pub fn scan(root: PathBuf, active: &dyn Fn() -> bool) -> Selection {
    let mut pending = vec![root.clone()];
    let mut files = Vec::new();
    while let Some(folder) = pending.pop() {
        if !active() {
            return Ok(None);
        }
        for entry in folder.read_dir()? {
            let entry = entry?;
            let kind = entry.file_type()?;
            if kind.is_dir() {
                pending.push(entry.path());
            } else if kind.is_file() {
                let path = entry.path();
                files.push(Document {
                    relative: path.strip_prefix(&root).unwrap().to_owned(),
                    location: path.to_string_lossy().into_owned(),
                });
            }
        }
    }
    Ok(Some(files))
}

#[cfg(all(test, target_os = "android"))]
mod tests {
    use super::*;

    #[test]
    fn unchanged_device_requires_a_matching_key_and_the_committed_rows() {
        let stamp = DeviceStamp {
            key: b"primary:v1:9".to_vec(),
            rows: 20,
        };
        assert!(stamp.matches(b"primary:v1:9", 20));
        assert!(stamp.matches(b"primary:v1:9", 35));
        assert!(!stamp.matches(b"primary:v1:9", 19));
        assert!(!stamp.matches(b"primary:v2:9", 20));
        assert!(!stamp.matches(b"primary:v1:10", 20));
        assert!(!stamp.matches(b"primary:v1:9+sd:v1:1", 20));
        assert!(!stamp.matches(b"", 20));
    }

    #[test]
    fn device_batch_keeps_unicode_missing_tags_and_short_audio() {
        let rows = concat!(
            "Music/夜.mp3\0content://media/external_primary/audio/media/9\0夜 🎵\0\0Live\0",
            "6100\0",
            "Alt/Two.wav\0content://media/1a2b-3c4d/audio/media/17\0\0Artista\0\0",
            "0\0",
        );
        let tracks = device_tracks(rows.as_bytes()).unwrap();
        assert_eq!(tracks.len(), 2);
        assert_eq!(tracks[0].relative, std::path::Path::new("Music/夜.mp3"));
        assert_eq!(tracks[0].title, "夜 🎵");
        assert!(tracks[0].artist.is_empty());
        assert_eq!(tracks[0].album, "Live");
        assert_eq!(tracks[0].duration_ms, 6100);
        assert_eq!(tracks[1].uri, "content://media/1a2b-3c4d/audio/media/17");
        assert_eq!(tracks[1].artist, "Artista");
        assert!(tracks[1].album.is_empty());
        assert_eq!(tracks[1].duration_ms, 0);
    }

    #[test]
    fn device_batch_rejects_bad_paths_uris_and_partial_rows() {
        let row =
            "Song.mp3\0content://media/external_primary/audio/media/9\0Title\0Artist\0Live\09\0";
        assert!(device_tracks(row.as_bytes()).is_some());
        for path in ["/Song.mp3", "../Song.mp3", "a/../Song.mp3", "a\\Song.mp3"] {
            assert!(device_tracks(row.replace("Song.mp3", path).as_bytes()).is_none());
        }
        assert!(device_tracks(row.replace("content://media/", "file:///").as_bytes()).is_none());
        assert!(device_tracks(format!("{row}truncated\0").as_bytes()).is_none());
        assert!(device_tracks(row.trim_end_matches('\0').as_bytes()).is_none());
    }
}
