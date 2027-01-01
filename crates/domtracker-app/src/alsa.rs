//! Counts the times the sound really ran out, as ALSA reports them. Only SDL's ALSA output, as on
//! the TrimUI Brick, says so. Elsewhere there is nothing to count.

use std::ffi::{c_char, c_int, c_void, CStr};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::sync::Mutex;

use crate::sdl2_dyn::dl;

static DROPOUTS: AtomicU64 = AtomicU64::new(0);
static LISTENING: AtomicBool = AtomicBool::new(false);

/// ALSA calls this with more arguments, to fill in `message`. On Linux it's safe to ignore those: the
/// first ones are passed just as they would be without them.
unsafe extern "C" fn on_error(file: *const c_char, line: c_int, function: *const c_char, _err: c_int, message: *const c_char) {
    let text = |p: *const c_char| if p.is_null() { "".into() } else { CStr::from_ptr(p).to_string_lossy() };
    // SDL recovers from a dropout by calling this. They're in the log's totals, so it isn't written there
    if !function.is_null() && CStr::from_ptr(function) == c"snd_pcm_recover" {
        DROPOUTS.fetch_add(1, Relaxed);
    } else if is_new(file as usize, line) {
        // SDL looks for new devices every few seconds, and gets the same dozens of errors each time
        eprintln!("[alsa] {}:{line} {}: {}", text(file), text(function), text(message).trim_end());
    }
}

/// Whether an error comes from a line of ALSA that hasn't complained before.
fn is_new(file: usize, line: c_int) -> bool {
    static SEEN: Mutex<Vec<(usize, c_int)>> = Mutex::new(Vec::new());
    let Ok(mut seen) = SEEN.lock() else { return false };
    let new = !seen.contains(&(file, line));
    if new {
        seen.push((file, line));
    }
    new
}

/// Starts counting. Call before opening the audio, with the name of SDL's audio driver.
pub fn listen(driver: &str) {
    if !cfg!(target_os = "linux") || driver != "alsa" {
        return;
    }
    unsafe {
        // SDL has this open already, and keeps it open
        let lib = dl::open(c"libasound.so.2".as_ptr());
        if lib.is_null() {
            return;
        }
        let set = dl::symbol(lib, c"snd_lib_error_set_handler".as_ptr());
        if set.is_null() {
            return;
        }
        let set: unsafe extern "C" fn(*const c_void) -> c_int = std::mem::transmute(set);
        LISTENING.store(set(on_error as *const c_void) == 0, Relaxed);
    }
}

/// Dropouts so far, or `None` if nobody would say.
pub fn dropouts() -> Option<u64> {
    LISTENING.load(Relaxed).then(|| DROPOUTS.load(Relaxed))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_only_recoveries() {
        let before = DROPOUTS.load(Relaxed);
        let call = |f: &CStr| unsafe { on_error(c"pcm.c".as_ptr(), 1, f.as_ptr(), 0, c"%s occurred".as_ptr()) };
        call(c"snd_pcm_recover");
        call(c"snd_pcm_open");
        assert_eq!(DROPOUTS.load(Relaxed) - before, 1);
        assert!(is_new(1, 7) && !is_new(1, 7) && is_new(1, 8), "each error is written once");
    }
}
