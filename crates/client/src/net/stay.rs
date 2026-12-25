//! Keeps this library loaded until the process ends.
//!
//! Godot unloads it when the game quits, but threads that are still running in it would crash
//! then. Any that talk to a server may be: saying goodbye takes a second or more if it is far away
//! or does not answer, while we do not let anybody wait that long for the window to close. If the
//! library stays, they just end with the process. So start such threads with [`spawn`], which
//! clippy insists on; those of Lilypad and of [`super::home`] come after [`stay_loaded`].
//!
//! This is for as soon as there are such threads, and not from the start, as the editor could not
//! load a changed library any more.
//!
//! Threads that write to a connection also need [`survive_hangups`]. Those of [`spawn`] have it.

use std::ffi::c_void;
use std::thread::{self, JoinHandle};

/// Whether that has worked. More than once does no harm.
pub fn stay_loaded() -> bool {
    pin(stay_loaded as fn() -> bool as *const c_void)
}

/// Like [`thread::spawn`], for a thread that may still be there when the game quits.
#[expect(clippy::disallowed_methods, reason = "this is what to use instead")]
pub fn spawn(work: impl FnOnce() + Send + 'static) -> JoinHandle<()> {
    if !stay_loaded() && !cfg!(test) {
        godot::global::godot_warn!("the library may be unloaded too early");
    }
    thread::spawn(|| {
        survive_hangups();
        work();
    })
}

/// Has this thread get an error when it writes to a connection that is gone, and nothing worse.
///
/// On Linux it gets SIGPIPE as well, unless each write asks not to, which those of TLS do not. That
/// ends the whole game without a word. Programs in Rust ignore the signal from the start, but Godot
/// does not. So this blocks it here, and leaves alone what the rest of the game does with it.
/// Threads started from here inherit that, and so would programs, also with
/// [`std::process::Command`], so do not start any from here. On macOS our sockets never raise it,
/// and Windows has no such thing.
pub fn survive_hangups() {
    #[cfg(unix)]
    // SAFETY: `sigemptyset` initializes `signals` before anything else uses it.
    unsafe {
        let mut signals: libc::sigset_t = std::mem::zeroed();
        libc::sigemptyset(&mut signals);
        libc::sigaddset(&mut signals, libc::SIGPIPE);
        libc::pthread_sigmask(libc::SIG_BLOCK, &signals, std::ptr::null_mut());
    }
}

/// Keeps the library that this address belongs to.
#[cfg(unix)]
fn pin(address: *const c_void) -> bool {
    // SAFETY: `dladdr` fills in `info` if it does not return 0, and its name is valid as long as
    // the library is there. Nothing is loaded and nothing is run by `dlopen`, which only counts
    // one more user of what is there already, who never gives it back.
    unsafe {
        let mut info: libc::Dl_info = std::mem::zeroed();
        if libc::dladdr(address, &mut info) == 0 || info.dli_fname.is_null() {
            return false;
        }
        !libc::dlopen(info.dli_fname, libc::RTLD_LAZY | libc::RTLD_NOLOAD).is_null()
    }
}

#[cfg(windows)]
fn pin(address: *const c_void) -> bool {
    /// Stays until the process ends, no matter how often it is freed.
    const PIN: u32 = 1;
    /// The name is an address in it instead.
    const FROM_ADDRESS: u32 = 4;
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetModuleHandleExW(flags: u32, name: *const c_void, module: *mut *mut c_void) -> i32;
    }
    let mut module = std::ptr::null_mut();
    // SAFETY: with these flags, the name can be any address, and `module` is there to be set.
    unsafe { GetModuleHandleExW(PIN | FROM_ADDRESS, address, &mut module) != 0 }
}

/// For trying what a hangup does to the game. Only on Linux, see [`survive_hangups`].
#[cfg(all(test, target_os = "linux"))]
pub mod hangups {
    use std::io::{ErrorKind, IoSlice, Write};
    use std::os::unix::net::UnixStream;

    /// Does this in a program of its own that treats SIGPIPE as Godot does, because `cargo test`
    /// ignores it. `test` is the full name of the test that calls this.
    pub fn as_in_godot(test: &str, work: impl FnOnce()) {
        const INSIDE: &str = "TUMBLEFIRE_TEST_HANGUPS";
        // SAFETY: this sets no handler.
        let default = || unsafe { libc::signal(libc::SIGPIPE, libc::SIG_DFL) };
        if std::env::var_os(INSIDE).is_some() {
            default();
            work();
            assert_eq!(default(), libc::SIG_DFL, "it is not ours to change for everybody");
            return;
        }
        let mut program = std::process::Command::new(std::env::current_exe().unwrap());
        program.args(["--exact", "--nocapture", test]).env(INSIDE, "1");
        let output = program.output().unwrap();
        let said = String::from_utf8_lossy(&output.stdout);
        assert!(output.status.success(), "{}: {said}", output.status);
        assert!(said.contains("1 passed"), "no such test: {said}");
    }

    /// Writes to somebody who is gone, the way TLS does it.
    pub fn write_in_vain() {
        let (mut ours, theirs) = UnixStream::pair().unwrap();
        drop(theirs);
        let error = ours.write_vectored(&[IoSlice::new(b"any"), IoSlice::new(b"body")]);
        assert_eq!(error.unwrap_err().kind(), ErrorKind::BrokenPipe);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(target_os = "linux")]
    #[test]
    fn threads_survive_hangups() {
        hangups::as_in_godot("net::stay::tests::threads_survive_hangups", || {
            spawn(hangups::write_in_vain).join().unwrap();
        });
    }

    #[test]
    fn a_library_can_be_kept() {
        // The tests are a program and not a library, so this takes one of the system.
        #[cfg(unix)]
        let there = libc::getpid as *const c_void;
        #[cfg(windows)]
        let there = stay_loaded as fn() -> bool as *const c_void;
        assert!(pin(there) && pin(there));
        #[cfg(unix)]
        assert!(!pin(std::ptr::null()));
    }
}
