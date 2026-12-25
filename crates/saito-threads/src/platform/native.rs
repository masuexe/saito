//! Natively (the desktop, a phone): std's threads and locks.

use std::sync::{LockResult, Mutex, MutexGuard};

pub fn lock<T: ?Sized>(mutex: &Mutex<T>) -> LockResult<MutexGuard<'_, T>> {
    mutex.lock()
}

pub fn spawn(name: &str, work: impl FnOnce() + Send + 'static) -> std::io::Result<()> {
    #[cfg(target_os = "wasi")]
    {
        let _ = (name, work);
        return Err(std::io::Error::new(std::io::ErrorKind::Unsupported, "wasi is single-threaded"));
    }
    #[cfg(not(target_os = "wasi"))]
    std::thread::Builder::new().name(name.to_string()).spawn(work).map(drop)
}

pub fn spawn_background(name: &str, work: impl FnOnce() + Send + 'static) -> std::io::Result<()> {
    spawn(name, move || {
        lower_current_thread_priority();
        work();
    })
}

fn lower_current_thread_priority() {
    #[cfg(any(target_os = "linux", target_os = "android"))]
    {
        unsafe extern "C" {
            fn setpriority(which: i32, who: u32, prio: i32) -> i32;
        }
        // On Linux/Android (NPTL), PRIO_PROCESS (0) with who=0 lowers only the calling thread's
        // nice value; +10 matches Android's Process.THREAD_PRIORITY_BACKGROUND.
        let _ = unsafe { setpriority(0, 0, 10) };
    }
    #[cfg(any(target_os = "macos", target_os = "ios"))]
    {
        unsafe extern "C" {
            fn pthread_set_qos_class_self_np(qos_class: u32, relative_priority: i32) -> i32;
        }
        // QOS_CLASS_UTILITY = 0x11 keeps background prewarm off high-priority UI/audio scheduling.
        let _ = unsafe { pthread_set_qos_class_self_np(0x11, 0) };
    }
    #[cfg(target_os = "windows")]
    {
        unsafe extern "system" {
            fn GetCurrentThread() -> *mut std::ffi::c_void;
            fn SetThreadPriority(h_thread: *mut std::ffi::c_void, n_priority: i32) -> i32;
        }
        // THREAD_PRIORITY_BELOW_NORMAL = -1.
        let _ = unsafe { SetThreadPriority(GetCurrentThread(), -1) };
    }
}
