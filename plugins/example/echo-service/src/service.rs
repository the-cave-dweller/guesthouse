//! The service around the echo. Windows' service manager starts the program, which hands the manager
//! its thread until the service stops, and the service's own thread runs the echo. A read of the port
//! waits until something comes, so a stop doesn't wait for it: the service says it has stopped and the
//! program ends.

use crate::echo::{AGAIN, PORT, serve};
use std::fs::OpenOptions;
use std::sync::OnceLock;
use windows_sys::Win32::Foundation::{ERROR_CALL_NOT_IMPLEMENTED, NO_ERROR};
use windows_sys::Win32::System::Services::{
    RegisterServiceCtrlHandlerExW, SERVICE_ACCEPT_SHUTDOWN, SERVICE_ACCEPT_STOP, SERVICE_CONTROL_INTERROGATE,
    SERVICE_CONTROL_SHUTDOWN, SERVICE_CONTROL_STOP, SERVICE_RUNNING, SERVICE_STATUS,
    SERVICE_STATUS_CURRENT_STATE, SERVICE_STATUS_HANDLE, SERVICE_STOPPED, SERVICE_TABLE_ENTRYW,
    SERVICE_WIN32_OWN_PROCESS, SetServiceStatus, StartServiceCtrlDispatcherW,
};

/// The name Guesthouse gives a plugin's service: `GuesthousePlugin_` and the plugin's id. A service that
/// has a process of its own may be given any name here, so this one only says whose it is.
const NAME: &str = "GuesthousePlugin_example";

/// The handle Windows gave for the service, which the handler reports through.
static STATUS: OnceLock<usize> = OnceLock::new();

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(Some(0)).collect()
}

/// Runs as the service. Run any other way, it says so and ends.
pub fn run() -> i32 {
    let mut name = wide(NAME);
    let table = [
        SERVICE_TABLE_ENTRYW { lpServiceName: name.as_mut_ptr(), lpServiceProc: Some(service_main) },
        SERVICE_TABLE_ENTRYW { lpServiceName: std::ptr::null_mut(), lpServiceProc: None },
    ];
    // SAFETY: the table ends with an empty entry, and its name outlives the call, which returns once
    // the service has stopped.
    if unsafe { StartServiceCtrlDispatcherW(table.as_ptr()) } == 0 {
        eprintln!("example-echo runs as a Windows service: {}", std::io::Error::last_os_error());
        return 1;
    }
    0
}

/// Windows' call once the service starts, on a thread of its own, which echoes for as long as it runs.
unsafe extern "system" fn service_main(_count: u32, _args: *mut windows_sys::core::PWSTR) {
    let name = wide(NAME);
    // SAFETY: the name ends with a nul; the handler takes no context.
    let status = unsafe { RegisterServiceCtrlHandlerExW(name.as_ptr(), Some(handler), std::ptr::null()) };
    if status.is_null() {
        return;
    }
    let _ = STATUS.set(status as usize);
    report(SERVICE_RUNNING, SERVICE_ACCEPT_STOP | SERVICE_ACCEPT_SHUTDOWN);
    serve(
        || OpenOptions::new().read(true).write(true).open(PORT),
        |_| {
            std::thread::sleep(AGAIN);
            true
        },
    );
}

/// Windows' word to the service. A stop ends the program at once, as the echo may be waiting on a read.
unsafe extern "system" fn handler(
    control: u32,
    _event: u32,
    _data: *mut std::ffi::c_void,
    _context: *mut std::ffi::c_void,
) -> u32 {
    match control {
        SERVICE_CONTROL_STOP | SERVICE_CONTROL_SHUTDOWN => {
            report(SERVICE_STOPPED, 0);
            std::process::exit(0);
        }
        SERVICE_CONTROL_INTERROGATE => NO_ERROR,
        _ => ERROR_CALL_NOT_IMPLEMENTED,
    }
}

/// Tells Windows where the service is.
fn report(state: SERVICE_STATUS_CURRENT_STATE, accepts: u32) {
    let Some(status) = STATUS.get() else { return };
    let report = SERVICE_STATUS {
        dwServiceType: SERVICE_WIN32_OWN_PROCESS,
        dwCurrentState: state,
        dwControlsAccepted: accepts,
        dwWin32ExitCode: NO_ERROR,
        dwServiceSpecificExitCode: 0,
        dwCheckPoint: 0,
        dwWaitHint: 0,
    };
    // SAFETY: the handle is the one Windows gave for this service.
    unsafe { SetServiceStatus(*status as SERVICE_STATUS_HANDLE, &report) };
}
