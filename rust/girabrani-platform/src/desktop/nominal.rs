//! Moves the hardware itself to a rate. Without this CoreAudio converts to the rate it was at.
use std::{
    ffi::{c_char, c_void},
    time::{Duration, Instant},
};

#[repr(C)]
struct Address {
    selector: u32,
    scope: u32,
    element: u32,
}

const fn address(selector: &[u8; 4]) -> Address {
    Address {
        selector: u32::from_be_bytes(*selector),
        scope: u32::from_be_bytes(*b"glob"),
        element: 0,
    }
}

const SYSTEM: u32 = 1;
const DEVICES: Address = address(b"dev#");
const DEFAULT_OUTPUT: Address = address(b"dOut");
const NAME: Address = address(b"lnam");
const RATE: Address = address(b"nsrt");
const UTF8: u32 = 0x0800_0100;

#[link(name = "CoreAudio", kind = "framework")]
unsafe extern "C" {
    fn AudioObjectGetPropertyDataSize(
        object: u32,
        address: *const Address,
        qualifier_size: u32,
        qualifier: *const c_void,
        size: *mut u32,
    ) -> i32;
    fn AudioObjectGetPropertyData(
        object: u32,
        address: *const Address,
        qualifier_size: u32,
        qualifier: *const c_void,
        size: *mut u32,
        data: *mut c_void,
    ) -> i32;
    fn AudioObjectSetPropertyData(
        object: u32,
        address: *const Address,
        qualifier_size: u32,
        qualifier: *const c_void,
        size: u32,
        data: *const c_void,
    ) -> i32;
}

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    fn CFStringGetCString(
        string: *const c_void,
        out: *mut c_char,
        size: isize,
        encoding: u32,
    ) -> u8;
    fn CFRelease(object: *const c_void);
}

fn read<T: Copy>(object: u32, address: &Address, mut value: T) -> Option<T> {
    let mut size = size_of::<T>() as u32;
    // SAFETY: `value` is a plain value of exactly `size` bytes that outlives the call.
    let status = unsafe {
        AudioObjectGetPropertyData(
            object,
            address,
            0,
            std::ptr::null(),
            &mut size,
            (&raw mut value).cast(),
        )
    };
    (status == 0 && size as usize == size_of::<T>()).then_some(value)
}

fn name(device: u32) -> Option<String> {
    let string: *const c_void = read(device, &NAME, std::ptr::null())?;
    if string.is_null() {
        return None;
    }
    let mut text = [0_u8; 512];
    // SAFETY: CoreAudio hands over a retained CFString, released once here, and the buffer
    // holds the length it is given with.
    let copied = unsafe {
        let copied =
            CFStringGetCString(string, text.as_mut_ptr().cast(), text.len() as isize, UTF8);
        CFRelease(string);
        copied
    };
    if copied == 0 {
        return None;
    }
    let text = std::ffi::CStr::from_bytes_until_nul(&text).ok()?;
    Some(text.to_string_lossy().into_owned())
}

fn devices() -> Vec<u32> {
    let mut size = 0;
    // SAFETY: only writes the size of the device list.
    let status =
        unsafe { AudioObjectGetPropertyDataSize(SYSTEM, &DEVICES, 0, std::ptr::null(), &mut size) };
    if status != 0 {
        return Vec::new();
    }
    let mut ids = vec![0_u32; size as usize / size_of::<u32>()];
    // SAFETY: `ids` holds `size` bytes, and CoreAudio updates `size` to what it wrote.
    let status = unsafe {
        AudioObjectGetPropertyData(
            SYSTEM,
            &DEVICES,
            0,
            std::ptr::null(),
            &mut size,
            ids.as_mut_ptr().cast(),
        )
    };
    ids.truncate(if status == 0 {
        size as usize / size_of::<u32>()
    } else {
        0
    });
    ids
}

/// Moves the output called `wanted`, or the system's default, to `rate` and waits for it.
pub(super) fn set(wanted: Option<&str>, rate: u32) {
    let device = match wanted {
        Some(wanted) => devices()
            .into_iter()
            .find(|id| name(*id).as_deref() == Some(wanted)),
        None => read(SYSTEM, &DEFAULT_OUTPUT, 0_u32),
    };
    let Some(device) = device.filter(|id| *id != 0) else {
        return;
    };
    let rate = f64::from(rate);
    // SAFETY: passes one f64, the type of this property.
    let status = unsafe {
        AudioObjectSetPropertyData(
            device,
            &RATE,
            0,
            std::ptr::null(),
            size_of::<f64>() as u32,
            (&raw const rate).cast(),
        )
    };
    // The hardware moves on its own time. A stream opened before that would be converted.
    let start = Instant::now();
    while status == 0
        && read(device, &RATE, 0_f64).is_some_and(|now| (now - rate).abs() > 0.5)
        && start.elapsed() < Duration::from_millis(800)
    {
        std::thread::sleep(Duration::from_millis(10));
    }
}
