//! Optional graphics-process list for GPU-PV guests where Windows exposes
//! only some engine counters. Context membership alone says nothing about load.
use super::{Owned, wide};
use std::{
    collections::HashSet,
    ffi::{CStr, c_void},
    ptr::null_mut,
};
use windows_sys::Win32::System::LibraryLoader::{
    GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW,
};

type Session = unsafe extern "C" fn() -> i32;
type Count = unsafe extern "C" fn(*mut u32) -> i32;
type Device = unsafe extern "C" fn(u32, *mut *mut c_void) -> i32;
type Processes = unsafe extern "C" fn(*mut c_void, *mut u32, *mut Process) -> i32;

// nvmlProcessInfo_t for nvmlDeviceGetGraphicsRunningProcesses_v3.
#[repr(C)]
#[derive(Default, Copy, Clone)]
struct Process {
    pid: u32,
    memory: u64,
    gpu_instance: u32,
    compute_instance: u32,
}

pub(super) struct Graphics {
    _module: Owned,
    shutdown: Session,
    count: Count,
    device: Device,
    processes: Processes,
}
impl Graphics {
    pub(super) fn open() -> Option<Self> {
        // SAFETY: load only from System32. Resolve all versioned entry points
        // with the NVML C ABI before startup and retain the module until shutdown.
        unsafe {
            let module = Owned::library(LoadLibraryExW(
                wide("nvml.dll").as_ptr(),
                null_mut(),
                LOAD_LIBRARY_SEARCH_SYSTEM32,
            ))?;
            let symbol = |s: &CStr| GetProcAddress(module.raw(), s.as_ptr().cast());
            let init = std::mem::transmute::<_, Session>(symbol(c"nvmlInit_v2")?);
            let shutdown = std::mem::transmute::<_, Session>(symbol(c"nvmlShutdown")?);
            let count = std::mem::transmute::<_, Count>(symbol(c"nvmlDeviceGetCount_v2")?);
            let device = std::mem::transmute::<_, Device>(symbol(c"nvmlDeviceGetHandleByIndex_v2")?);
            let processes =
                std::mem::transmute::<_, Processes>(symbol(c"nvmlDeviceGetGraphicsRunningProcesses_v3")?);
            if init() != 0 {
                return None;
            }
            Some(Self { _module: module, shutdown, count, device, processes })
        }
    }
    pub(super) fn contexts(&self) -> HashSet<u32> {
        let mut result = HashSet::new();
        let mut count = 0;
        // SAFETY: handles are valid for the session. Supply the actual
        // capacity on each call and ignore partial results on error.
        unsafe {
            if (self.count)(&mut count) != 0 {
                return result;
            }
            let mut rows = vec![Process::default(); 128];
            for i in 0..count.min(64) {
                let mut handle = null_mut();
                if (self.device)(i, &mut handle) != 0 || handle.is_null() {
                    continue;
                }
                for _ in 0..2 {
                    let mut n = rows.len() as u32;
                    match (self.processes)(handle, &mut n, rows.as_mut_ptr()) {
                        0 => {
                            result.extend(rows.iter().take(n as usize).map(|p| p.pid));
                            break;
                        }
                        7 if n <= 8192 => rows.resize(n as usize, Process::default()),
                        _ => break,
                    }
                }
            }
        }
        result
    }
}
impl Drop for Graphics {
    fn drop(&mut self) {
        // SAFETY: pair the successful initialization before unloading NVML.
        unsafe {
            (self.shutdown)();
        }
    }
}
