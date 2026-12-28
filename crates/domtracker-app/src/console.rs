//! Text output and fatal errors. A Windows GUI program has no console of its own to print to.

#[cfg(windows)]
mod win {
    use std::ffi::{c_char, c_int, c_void};

    #[link(name = "kernel32")]
    extern "system" {
        pub fn AttachConsole(process: u32) -> c_int;
    }
    #[link(name = "user32")]
    extern "system" {
        pub fn MessageBoxA(
            owner: *mut c_void,
            text: *const c_char,
            caption: *const c_char,
            kind: u32,
        ) -> c_int;
    }
    pub const ATTACH_PARENT_PROCESS: u32 = u32::MAX;
    pub const MB_ICONERROR: u32 = 0x10;
}

/// Prints to the terminal the program was started from, if there is one.
pub fn attach() {
    #[cfg(windows)]
    unsafe {
        win::AttachConsole(win::ATTACH_PARENT_PROCESS);
    }
}

/// Reports an error that stops the program from starting, then exits.
pub fn fatal(message: &str) -> ! {
    eprintln!("{message}");
    // Automated runs have nobody to close a message box
    #[cfg(windows)]
    if std::env::var_os("CI").is_none() {
        let text = std::ffi::CString::new(message).unwrap_or_default();
        unsafe {
            win::MessageBoxA(
                std::ptr::null_mut(),
                text.as_ptr(),
                c"DomTracker".as_ptr(),
                win::MB_ICONERROR,
            );
        }
    }
    std::process::exit(1);
}
