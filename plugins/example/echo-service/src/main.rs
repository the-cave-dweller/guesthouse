//! The example plugin's service in a Windows guest. Guesthouse installs it from the plugin's payload as
//! the service `GuesthousePlugin_example`, running as SYSTEM, and starts it with Windows. It opens the
//! plugin's serial port, `echo` in the manifest, and sends back whatever comes over it, so the plugin's
//! program on this PC hears its greeting again. The echo has no Windows in it ([`echo`]); the service
//! around it is [`service`].

// A service has no screen, so no console window either.
#![windows_subsystem = "windows"]

#[cfg_attr(not(windows), allow(dead_code))]
mod echo;
#[cfg(windows)]
mod service;

#[cfg(windows)]
fn main() {
    std::process::exit(service::run());
}

#[cfg(not(windows))]
fn main() {
    eprintln!("example-echo is a Windows service, which Guesthouse installs in the guest.");
    std::process::exit(1);
}
