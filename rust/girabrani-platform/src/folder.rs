//! Scoped folder access. Both hosts invoke the importer on a worker thread
//! while the selected directory is readable. No provider URLs are persisted.
use std::{fs::File, io, path::PathBuf, sync::Mutex};

pub struct Document {
    pub relative: PathBuf,
    location: String,
}

impl Document {
    pub fn open(&self) -> io::Result<File> {
        #[cfg(target_os = "android")]
        return super::android::open_document(&self.location);
        #[cfg(target_os = "ios")]
        File::open(&self.location)
    }
}

type Selection = io::Result<Option<Vec<Document>>>;
type Callback = Box<dyn FnOnce(Selection) + Send>;
static PENDING: Mutex<Option<Callback>> = Mutex::new(None);

fn finish(result: Selection) {
    let callback = PENDING.lock().unwrap().take();
    if let Some(import) = callback {
        import(result);
    }
}

pub fn choose(import: impl FnOnce(Selection) + Send + 'static) -> bool {
    let mut slot = PENDING.lock().unwrap();
    if slot.is_some() {
        return false;
    }
    *slot = Some(Box::new(import));
    drop(slot);
    #[cfg(target_os = "android")]
    if !super::android::host_action("chooseFolder") {
        PENDING.lock().unwrap().take();
        return false;
    }
    #[cfg(target_os = "ios")]
    unsafe {
        girabrani_choose_folder(ios_result);
    }
    true
}

#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_cmdrchara_girabrani_AudioHost_folderResult(
    mut env: jni::JNIEnv,
    _host: jni::objects::JObject,
    files: jni::objects::JObjectArray,
    failed: jni::sys::jboolean,
) {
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
                })
            })
            .collect()
    };
    finish(read().map(Some).map_err(io::Error::other));
}

#[cfg(target_os = "ios")]
unsafe extern "C" {
    fn girabrani_choose_folder(callback: extern "C" fn(*const std::ffi::c_char, bool));
}

#[cfg(target_os = "ios")]
extern "C" fn ios_result(path: *const std::ffi::c_char, failed: bool) {
    if failed {
        return finish(Err(io::ErrorKind::PermissionDenied.into()));
    }
    if path.is_null() {
        return finish(Ok(None));
    }
    // Swift keeps the security scope and C string alive until this call returns.
    let path = unsafe { std::ffi::CStr::from_ptr(path) };
    let root = PathBuf::from(path.to_string_lossy().as_ref());
    let scan = || -> Selection {
        let mut pending = vec![root.clone()];
        let mut files = Vec::new();
        while let Some(folder) = pending.pop() {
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
    };
    finish(scan());
}
