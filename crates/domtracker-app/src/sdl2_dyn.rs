//! Minimal dynamic loader for SDL2: the system `libSDL2-2.0.so.0`, `SDL2.dll` on Windows,
//! or the framework inside the app on macOS.
//!
//! Loading SDL2 dynamically via `dlopen` has two major advantages for Linux ARM handhelds:
//! 1. Zero compile-time `libsdl2-dev` sysroot dependency for desktop or ARM64 cross-compiles.
//! 2. Uses the device's native SDL2 build at runtime (e.g., Knulli's custom `mali` SDL2 on TrimUI Brick).

#![allow(non_camel_case_types, dead_code)]

use std::ffi::{c_char, c_int, c_void, CStr, CString};

pub const SDL_INIT_AUDIO: u32 = 0x0000_0010;
pub const SDL_INIT_VIDEO: u32 = 0x0000_0020;
pub const SDL_INIT_JOYSTICK: u32 = 0x0000_0200;
pub const SDL_INIT_GAMECONTROLLER: u32 = 0x0000_2000;

pub const SDL_WINDOWPOS_CENTERED: c_int = 0x2FFF_0000;
pub const SDL_WINDOW_SHOWN: u32 = 0x0000_0004;
pub const SDL_WINDOW_RESIZABLE: u32 = 0x0000_0020;
pub const SDL_WINDOW_ALLOW_HIGHDPI: u32 = 0x0000_2000;

pub const SDL_RENDERER_SOFTWARE: u32 = 0x0000_0001;
pub const SDL_RENDERER_ACCELERATED: u32 = 0x0000_0002;
pub const SDL_RENDERER_PRESENTVSYNC: u32 = 0x0000_0004;

pub const SDL_TEXTUREACCESS_STREAMING: c_int = 1;
pub const SDL_PIXELFORMAT_ABGR8888: u32 = 0x1676_2004;

pub const AUDIO_F32LSB: u16 = 0x8120;

pub const SDL_QUIT: u32 = 0x100;
pub const SDL_WINDOWEVENT: u32 = 0x200;
pub const SDL_RENDER_TARGETS_RESET: u32 = 0x2000;
pub const SDL_RENDER_DEVICE_RESET: u32 = 0x2001;
pub const SDL_KEYDOWN: u32 = 0x300;
pub const SDL_KEYUP: u32 = 0x301;
pub const SDL_JOYHATMOTION: u32 = 0x602;
pub const SDL_JOYBUTTONDOWN: u32 = 0x603;
pub const SDL_JOYBUTTONUP: u32 = 0x604;
pub const SDL_CONTROLLERBUTTONDOWN: u32 = 0x651;
pub const SDL_CONTROLLERBUTTONUP: u32 = 0x652;

pub const SDL_HAT_UP: u8 = 0x01;
pub const SDL_HAT_RIGHT: u8 = 0x02;
pub const SDL_HAT_DOWN: u8 = 0x04;
pub const SDL_HAT_LEFT: u8 = 0x08;

// SDL_Scancode values
pub const SCANCODE_A: i32 = 4;
pub const SCANCODE_C: i32 = 6;
pub const SCANCODE_Q: i32 = 20;
pub const SCANCODE_S: i32 = 22;
pub const SCANCODE_V: i32 = 25;
pub const SCANCODE_W: i32 = 26;
pub const SCANCODE_X: i32 = 27;
pub const SCANCODE_Z: i32 = 29;
pub const SCANCODE_RETURN: i32 = 40;
pub const SCANCODE_ESCAPE: i32 = 41;
pub const SCANCODE_TAB: i32 = 43;
pub const SCANCODE_SPACE: i32 = 44;
pub const SCANCODE_RIGHT: i32 = 79;
pub const SCANCODE_LEFT: i32 = 80;
pub const SCANCODE_DOWN: i32 = 81;
pub const SCANCODE_UP: i32 = 82;
pub const SCANCODE_LCTRL: i32 = 224;
pub const SCANCODE_LSHIFT: i32 = 225;
pub const SCANCODE_RCTRL: i32 = 228;
pub const SCANCODE_RSHIFT: i32 = 229;

// SDL_GameControllerButton values
pub const CTRL_A: u8 = 0;
pub const CTRL_B: u8 = 1;
pub const CTRL_X: u8 = 2;
pub const CTRL_Y: u8 = 3;
pub const CTRL_BACK: u8 = 4;
pub const CTRL_START: u8 = 6;
pub const CTRL_LEFTSHOULDER: u8 = 9;
pub const CTRL_RIGHTSHOULDER: u8 = 10;
pub const CTRL_DPAD_UP: u8 = 11;
pub const CTRL_DPAD_DOWN: u8 = 12;
pub const CTRL_DPAD_LEFT: u8 = 13;
pub const CTRL_DPAD_RIGHT: u8 = 14;

pub type SDL_AudioCallback = unsafe extern "C" fn(*mut c_void, *mut u8, c_int);

#[repr(C)]
#[derive(Clone, Copy)]
pub struct SDL_AudioSpec {
    pub freq: c_int,
    pub format: u16,
    pub channels: u8,
    pub silence: u8,
    pub samples: u16,
    pub padding: u16,
    pub size: u32,
    pub callback: Option<SDL_AudioCallback>,
    pub userdata: *mut c_void,
}

impl Default for SDL_AudioSpec {
    fn default() -> Self {
        Self {
            freq: 0,
            format: 0,
            channels: 0,
            silence: 0,
            samples: 0,
            padding: 0,
            size: 0,
            callback: None,
            userdata: std::ptr::null_mut(),
        }
    }
}

#[repr(C, align(8))]
#[derive(Clone, Copy)]
pub struct SDL_Event {
    pub raw: [u8; 56],
}

impl Default for SDL_Event {
    fn default() -> Self {
        Self { raw: [0; 56] }
    }
}

impl SDL_Event {
    pub fn event_type(&self) -> u32 {
        u32::from_ne_bytes(self.raw[0..4].try_into().unwrap())
    }

    pub fn key_scancode(&self) -> i32 {
        i32::from_ne_bytes(self.raw[16..20].try_into().unwrap())
    }

    pub fn key_repeat(&self) -> u8 {
        self.raw[13]
    }

    pub fn joy_which(&self) -> i32 {
        i32::from_ne_bytes(self.raw[8..12].try_into().unwrap())
    }

    pub fn joy_button(&self) -> u8 {
        self.raw[12]
    }

    pub fn joy_hat(&self) -> (u8, u8) {
        (self.raw[12], self.raw[13])
    }
}

#[cfg(not(windows))]
pub(crate) mod dl {
    use super::{c_char, c_int, c_void};

    #[link(name = "dl")]
    extern "C" {
        fn dlopen(filename: *const c_char, flag: c_int) -> *mut c_void;
        fn dlsym(handle: *mut c_void, symbol: *const c_char) -> *mut c_void;
        fn dlclose(handle: *mut c_void) -> c_int;
    }

    const RTLD_NOW: c_int = 2;
    #[cfg(target_os = "macos")]
    pub const LIBRARIES: &[&str] = &[
        "@executable_path/../Frameworks/SDL2.framework/SDL2",
        // Homebrew, for running from a checkout: Apple silicon, then Intel
        "/opt/homebrew/lib/libSDL2-2.0.0.dylib",
        "/usr/local/lib/libSDL2-2.0.0.dylib",
    ];
    #[cfg(target_os = "macos")]
    pub const MISSING: &str = "SDL2 was not found. Download DomTracker again, or run \
        `brew install sdl2` if you built it yourself.";

    #[cfg(not(target_os = "macos"))]
    pub const LIBRARIES: &[&str] = &["libSDL2-2.0.so.0", "libSDL2.so"];
    #[cfg(not(target_os = "macos"))]
    pub const MISSING: &str = "SDL2 was not found. Install it with your package manager \
        (libsdl2-2.0-0 on Debian and Ubuntu, sdl2 or sdl2-compat elsewhere).";

    pub unsafe fn open(name: *const c_char) -> *mut c_void {
        dlopen(name, RTLD_NOW)
    }
    pub unsafe fn symbol(handle: *mut c_void, name: *const c_char) -> *mut c_void {
        dlsym(handle, name)
    }
    pub unsafe fn close(handle: *mut c_void) {
        dlclose(handle);
    }
}

#[cfg(windows)]
pub(crate) mod dl {
    use super::{c_char, c_int, c_void};

    #[link(name = "kernel32")]
    extern "system" {
        fn LoadLibraryA(name: *const c_char) -> *mut c_void;
        fn GetProcAddress(module: *mut c_void, name: *const c_char) -> *mut c_void;
        fn FreeLibrary(module: *mut c_void) -> c_int;
    }

    pub const LIBRARIES: &[&str] = &["SDL2.dll"];
    pub const MISSING: &str = "SDL2.dll was not found. Keep it in the same folder as domtracker.exe.";

    pub unsafe fn open(name: *const c_char) -> *mut c_void {
        LoadLibraryA(name)
    }
    pub unsafe fn symbol(handle: *mut c_void, name: *const c_char) -> *mut c_void {
        GetProcAddress(handle, name)
    }
    pub unsafe fn close(handle: *mut c_void) {
        FreeLibrary(handle);
    }
}

pub struct Sdl2 {
    handle: *mut c_void,
    pub init: unsafe extern "C" fn(u32) -> c_int,
    pub quit: unsafe extern "C" fn(),
    pub get_error: unsafe extern "C" fn() -> *const c_char,
    pub set_hint: unsafe extern "C" fn(*const c_char, *const c_char) -> c_int,
    pub create_window:
        unsafe extern "C" fn(*const c_char, c_int, c_int, c_int, c_int, u32) -> *mut c_void,
    pub destroy_window: unsafe extern "C" fn(*mut c_void),
    pub create_renderer: unsafe extern "C" fn(*mut c_void, c_int, u32) -> *mut c_void,
    pub destroy_renderer: unsafe extern "C" fn(*mut c_void),
    pub render_set_logical_size: unsafe extern "C" fn(*mut c_void, c_int, c_int) -> c_int,
    pub set_render_draw_color: unsafe extern "C" fn(*mut c_void, u8, u8, u8, u8) -> c_int,
    pub render_clear: unsafe extern "C" fn(*mut c_void) -> c_int,
    pub render_copy:
        unsafe extern "C" fn(*mut c_void, *mut c_void, *const c_void, *const c_void) -> c_int,
    pub render_present: unsafe extern "C" fn(*mut c_void),
    pub create_texture:
        unsafe extern "C" fn(*mut c_void, u32, c_int, c_int, c_int) -> *mut c_void,
    pub destroy_texture: unsafe extern "C" fn(*mut c_void),
    pub update_texture:
        unsafe extern "C" fn(*mut c_void, *const c_void, *const c_void, c_int) -> c_int,
    pub poll_event: unsafe extern "C" fn(*mut SDL_Event) -> c_int,
    pub delay: unsafe extern "C" fn(u32),
    pub get_current_audio_driver: unsafe extern "C" fn() -> *const c_char,
    pub open_audio_device: unsafe extern "C" fn(
        *const c_char,
        c_int,
        *const SDL_AudioSpec,
        *mut SDL_AudioSpec,
        c_int,
    ) -> u32,
    pub pause_audio_device: unsafe extern "C" fn(u32, c_int),
    pub close_audio_device: unsafe extern "C" fn(u32),
    pub num_joysticks: unsafe extern "C" fn() -> c_int,
    pub is_game_controller: unsafe extern "C" fn(c_int) -> c_int,
    pub game_controller_open: unsafe extern "C" fn(c_int) -> *mut c_void,
    pub game_controller_close: unsafe extern "C" fn(*mut c_void),
    pub joystick_open: unsafe extern "C" fn(c_int) -> *mut c_void,
    pub joystick_close: unsafe extern "C" fn(*mut c_void),
    pub joystick_name: unsafe extern "C" fn(*mut c_void) -> *const c_char,
    pub joystick_instance_id: unsafe extern "C" fn(*mut c_void) -> i32,
}

unsafe fn load_sym<T>(handle: *mut c_void, name: &str) -> Result<T, String> {
    let cname = CString::new(name).unwrap();
    let ptr = dl::symbol(handle, cname.as_ptr());
    if ptr.is_null() {
        return Err(format!("missing SDL2 symbol: {name}"));
    }
    Ok(std::mem::transmute_copy(&ptr))
}

impl Sdl2 {
    pub fn load() -> Result<Self, String> {
        let mut handle = std::ptr::null_mut();
        for lib in dl::LIBRARIES {
            let cname = CString::new(*lib).unwrap();
            handle = unsafe { dl::open(cname.as_ptr()) };
            if !handle.is_null() {
                break;
            }
        }
        if handle.is_null() {
            return Err(dl::MISSING.to_string());
        }

        unsafe {
            Ok(Self {
                handle,
                init: load_sym(handle, "SDL_Init")?,
                quit: load_sym(handle, "SDL_Quit")?,
                get_error: load_sym(handle, "SDL_GetError")?,
                set_hint: load_sym(handle, "SDL_SetHint")?,
                create_window: load_sym(handle, "SDL_CreateWindow")?,
                destroy_window: load_sym(handle, "SDL_DestroyWindow")?,
                create_renderer: load_sym(handle, "SDL_CreateRenderer")?,
                destroy_renderer: load_sym(handle, "SDL_DestroyRenderer")?,
                render_set_logical_size: load_sym(handle, "SDL_RenderSetLogicalSize")?,
                set_render_draw_color: load_sym(handle, "SDL_SetRenderDrawColor")?,
                render_clear: load_sym(handle, "SDL_RenderClear")?,
                render_copy: load_sym(handle, "SDL_RenderCopy")?,
                render_present: load_sym(handle, "SDL_RenderPresent")?,
                create_texture: load_sym(handle, "SDL_CreateTexture")?,
                destroy_texture: load_sym(handle, "SDL_DestroyTexture")?,
                update_texture: load_sym(handle, "SDL_UpdateTexture")?,
                poll_event: load_sym(handle, "SDL_PollEvent")?,
                delay: load_sym(handle, "SDL_Delay")?,
                get_current_audio_driver: load_sym(handle, "SDL_GetCurrentAudioDriver")?,
                open_audio_device: load_sym(handle, "SDL_OpenAudioDevice")?,
                pause_audio_device: load_sym(handle, "SDL_PauseAudioDevice")?,
                close_audio_device: load_sym(handle, "SDL_CloseAudioDevice")?,
                num_joysticks: load_sym(handle, "SDL_NumJoysticks")?,
                is_game_controller: load_sym(handle, "SDL_IsGameController")?,
                game_controller_open: load_sym(handle, "SDL_GameControllerOpen")?,
                game_controller_close: load_sym(handle, "SDL_GameControllerClose")?,
                joystick_open: load_sym(handle, "SDL_JoystickOpen")?,
                joystick_close: load_sym(handle, "SDL_JoystickClose")?,
                joystick_name: load_sym(handle, "SDL_JoystickName")?,
                joystick_instance_id: load_sym(handle, "SDL_JoystickInstanceID")?,
            })
        }
    }

    /// Such as "alsa" or "pulseaudio", or empty if there is no audio.
    pub fn audio_driver(&self) -> String {
        let name = unsafe { (self.get_current_audio_driver)() };
        if name.is_null() { String::new() } else { unsafe { CStr::from_ptr(name) }.to_string_lossy().into_owned() }
    }

    pub fn last_error(&self) -> String {
        unsafe {
            let p = (self.get_error)();
            if p.is_null() {
                String::new()
            } else {
                CStr::from_ptr(p).to_string_lossy().into_owned()
            }
        }
    }
}

impl Drop for Sdl2 {
    fn drop(&mut self) {
        if !self.handle.is_null() {
            unsafe { dl::close(self.handle) };
        }
    }
}
