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
#[cfg(not(target_env = "ohos"))]
struct Request {
    id: i32,
    active: Box<dyn Fn() -> bool + Send>,
    import: Box<dyn FnOnce(Selection) + Send>,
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
pub fn choose(
    _link: bool,
    active: impl Fn() -> bool + Send + 'static,
    import: impl FnOnce(Selection) + Send + 'static,
) -> bool {
    use std::sync::atomic::{AtomicU32, Ordering};
    // Match FOLDER_REQUESTS in MusicFolder.kt, outside Rune's 0x525x codes.
    // A late provider result must not reach a subsequent picker.
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let id = 0x6000 + (NEXT.fetch_add(1, Ordering::Relaxed) % 0x1000) as i32;
    let mut slot = PENDING.lock().unwrap();
    if slot.is_some() {
        return false;
    }
    *slot = Some(Request {
        id,
        active: Box::new(active),
        import: Box::new(import),
    });
    drop(slot);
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
    let Some(Request { import: finish, .. }) = take(id) else {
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
        import: finish,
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
