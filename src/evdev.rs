//! Linux evdev, uinput, inotify, poll, and signal FFI wrappers for Android Bionic aarch64.

use crate::keycodes::KEY_MAX;
use std::ffi::CString;
use std::fs;
use std::io;
use std::mem::{size_of, zeroed};
use std::os::raw::c_void;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, Instant};

pub const EV_SYN: u16 = 0;
pub const EV_KEY: u16 = 1;
pub const SYN_REPORT: u16 = 0;

pub const POLLIN: i16 = 0x1;
pub const POLLERR: i16 = 0x8;
pub const POLLHUP: i16 = 0x10;
pub const POLLNVAL: i16 = 0x20;

pub const SIGHUP: i32 = 1;
pub const SIGINT: i32 = 2;
pub const SIGTERM: i32 = 15;
const SIGCHLD: i32 = 17;
const SA_NOCLDWAIT: u32 = 0x2;
const SIG_IGN: usize = 1;

pub const EINTR: i32 = 4;
pub const EAGAIN: i32 = 11;
pub const ENODEV: i32 = 19;

const O_RDONLY: i32 = 0;
const O_WRONLY: i32 = 1;
const O_CREAT: i32 = 64;
const O_APPEND: i32 = 1024;
const O_NONBLOCK: i32 = 2048;
const O_CLOEXEC: i32 = 524288;

const IN_ATTRIB: u32 = 0x4;
const IN_CREATE: u32 = 0x100;
const IN_NONBLOCK: i32 = 0x800;
const IN_CLOEXEC: i32 = 0x80000;

const EVIOCGRAB: u32 = 0x4004_4590;
const EVIOCGID: u32 = 0x8008_4502;
const EVIOCGNAME_256: u32 = 0x8100_4506;
const EVIOCGBIT_EV: u32 = 0x8008_4520;
const EVIOCGBIT_KEY: u32 = 0x8060_4521;
const EVIOCGKEY_96: u32 = 0x8060_4518;

const UI_SET_EVBIT: u32 = 0x4004_5564;
const UI_SET_KEYBIT: u32 = 0x4004_5565;
const UI_DEV_SETUP: u32 = 0x405c_5503;
const UI_DEV_CREATE: u32 = 0x5501;
const UI_DEV_DESTROY: u32 = 0x5502;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct InputEvent {
    pub tv_sec: i64,
    pub tv_usec: i64,
    pub type_: u16,
    pub code: u16,
    pub value: i32,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct InputId {
    pub bustype: u16,
    pub vendor: u16,
    pub product: u16,
    pub version: u16,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct UinputSetup {
    id: InputId,
    name: [u8; 80],
    ff_effects_max: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct PollFd {
    pub fd: i32,
    pub events: i16,
    pub revents: i16,
}

/// Android Bionic aarch64 `struct sigaction` layout (`sa_flags` precedes `sa_handler`).
#[repr(C)]
#[derive(Clone, Copy)]
struct SigAction {
    sa_flags: u32,
    _pad: u32,
    sa_handler: usize,
    sa_mask: u64,
    sa_restorer: usize,
}

const _: () = assert!(size_of::<InputEvent>() == 24);
const _: () = assert!(size_of::<InputId>() == 8);
const _: () = assert!(size_of::<UinputSetup>() == 92);
const _: () = assert!(size_of::<PollFd>() == 8);
const _: () = assert!(size_of::<SigAction>() == 32);

extern "C" {
    fn open(pathname: *const u8, flags: i32, ...) -> i32;
    fn close(fd: i32) -> i32;
    fn read(fd: i32, buf: *mut c_void, count: usize) -> isize;
    fn write(fd: i32, buf: *const c_void, count: usize) -> isize;
    fn ioctl(fd: i32, request: u32, ...) -> i32;
    fn poll(fds: *mut PollFd, nfds: usize, timeout: i32) -> i32;
    fn inotify_init1(flags: i32) -> i32;
    fn inotify_add_watch(fd: i32, pathname: *const u8, mask: u32) -> i32;
    fn sigaction(signum: i32, act: *const SigAction, oldact: *mut SigAction) -> i32;
    fn daemon(nochdir: i32, noclose: i32) -> i32;
    fn dup2(oldfd: i32, newfd: i32) -> i32;
}

pub static SHUTDOWN_FLAG: AtomicBool = AtomicBool::new(false);
pub static RELOAD_FLAG: AtomicBool = AtomicBool::new(false);

extern "C" fn handle_signal(sig: i32) {
    match sig {
        SIGINT | SIGTERM => SHUTDOWN_FLAG.store(true, Ordering::SeqCst),
        SIGHUP => RELOAD_FLAG.store(true, Ordering::SeqCst),
        _ => {}
    }
}

pub fn install_signal_handlers() -> io::Result<()> {
    let sa = SigAction {
        sa_flags: 0,
        _pad: 0,
        sa_handler: handle_signal as *const () as usize,
        sa_mask: 0,
        sa_restorer: 0,
    };
    for sig in [SIGINT, SIGTERM, SIGHUP] {
        let rc = unsafe { sigaction(sig, &sa, std::ptr::null_mut()) };
        if rc < 0 {
            return Err(io::Error::last_os_error());
        }
    }

    // Reap fire-and-forget child commands automatically without creating zombies.
    let chld_sa = SigAction {
        sa_flags: SA_NOCLDWAIT,
        _pad: 0,
        sa_handler: SIG_IGN,
        sa_mask: 0,
        sa_restorer: 0,
    };
    let rc = unsafe { sigaction(SIGCHLD, &chld_sa, std::ptr::null_mut()) };
    if rc < 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

pub fn spawn_detached(cmd: &str) {
    if let Err(e) = Command::new("/system/bin/sh")
        .arg("-c")
        .arg(cmd)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    {
        eprintln!("[kbdlayer] failed to spawn `{cmd}`: {e}");
    }
}

pub fn daemonize(pid_path: &str, log_path: &str) -> io::Result<()> {
    let rc = unsafe { daemon(0, 0) };
    if rc < 0 {
        return Err(io::Error::last_os_error());
    }

    let c_log = CString::new(log_path).map_err(|_| io::Error::other("invalid log path"))?;
    let log_fd = unsafe {
        open(
            c_log.as_ptr() as *const u8,
            O_WRONLY | O_CREAT | O_APPEND | O_CLOEXEC,
            0o644u32,
        )
    };
    if log_fd < 0 {
        return Err(io::Error::last_os_error());
    }
    unsafe {
        dup2(log_fd, 1);
        dup2(log_fd, 2);
        if log_fd > 2 {
            close(log_fd);
        }
    }

    let pid_str = format!("{}\n", std::process::id());
    fs::write(pid_path, pid_str)?;
    Ok(())
}

pub fn poll_fds(fds: &mut [PollFd], timeout_ms: i32) -> io::Result<i32> {
    let rc = unsafe { poll(fds.as_mut_ptr(), fds.len(), timeout_ms) };
    if rc < 0 {
        Err(io::Error::last_os_error())
    } else {
        Ok(rc)
    }
}

pub struct PhysicalKeyboard {
    fd: i32,
    pub path: String,
    pub name: String,
    pub id: InputId,
    pub key_bits: [u8; 96],
    grabbed: bool,
}

impl PhysicalKeyboard {
    pub fn find_and_open(target_name: &str, exclude_name: &str) -> Option<Self> {
        let entries = fs::read_dir("/dev/input").ok()?;
        let mut candidates: Vec<String> = entries
            .flatten()
            .filter_map(|ent| {
                let fname = ent.file_name().to_string_lossy().into_owned();
                fname.starts_with("event").then(|| format!("/dev/input/{fname}"))
            })
            .collect();
        candidates.sort();

        for path in candidates {
            let Ok(c_path) = CString::new(path.as_str()) else {
                continue;
            };
            let fd = unsafe { open(c_path.as_ptr() as *const u8, O_RDONLY | O_NONBLOCK | O_CLOEXEC) };
            if fd < 0 {
                continue;
            }

            let mut name_buf = [0u8; 256];
            let name_len = unsafe { ioctl(fd, EVIOCGNAME_256, name_buf.as_mut_ptr()) };
            if name_len < 0 {
                unsafe { close(fd) };
                continue;
            }
            let nul_pos = name_buf.iter().position(|&b| b == 0).unwrap_or(name_buf.len());
            let dev_name = String::from_utf8_lossy(&name_buf[..nul_pos]).into_owned();

            if dev_name == exclude_name || !dev_name.contains(target_name) {
                unsafe { close(fd) };
                continue;
            }

            let mut ev_bits = 0u64;
            if unsafe { ioctl(fd, EVIOCGBIT_EV, &mut ev_bits) } < 0 || (ev_bits & (1 << EV_KEY)) == 0 {
                unsafe { close(fd) };
                continue;
            }

            let mut id = InputId::default();
            let _ = unsafe { ioctl(fd, EVIOCGID, &mut id) };

            let mut key_bits = [0u8; 96];
            if unsafe { ioctl(fd, EVIOCGBIT_KEY, key_bits.as_mut_ptr()) } < 0 {
                unsafe { close(fd) };
                continue;
            }

            return Some(Self {
                fd,
                path,
                name: dev_name,
                id,
                key_bits,
                grabbed: false,
            });
        }
        None
    }

    pub fn fd(&self) -> i32 {
        self.fd
    }

    /// Waits briefly until no keys are physically held so launching from a terminal
    /// does not leave Enter stuck when `EVIOCGRAB` activates.
    pub fn wait_all_keys_released(&self, timeout_ms: u64) {
        let deadline = Instant::now() + Duration::from_millis(timeout_ms);
        let mut state = [0u8; 96];
        while Instant::now() < deadline {
            if unsafe { ioctl(self.fd, EVIOCGKEY_96, state.as_mut_ptr()) } < 0 {
                return;
            }
            if state.iter().all(|&b| b == 0) {
                return;
            }
            thread::sleep(Duration::from_millis(10));
        }
    }

    pub fn grab(&mut self) -> io::Result<()> {
        if self.grabbed {
            return Ok(());
        }
        let rc = unsafe { ioctl(self.fd, EVIOCGRAB, 1i32) };
        if rc < 0 {
            return Err(io::Error::last_os_error());
        }
        self.grabbed = true;
        Ok(())
    }

    pub fn read_events(&self, buf: &mut [InputEvent]) -> io::Result<usize> {
        let bytes = buf.len() * size_of::<InputEvent>();
        let n = unsafe { read(self.fd, buf.as_mut_ptr() as *mut c_void, bytes) };
        if n < 0 {
            Err(io::Error::last_os_error())
        } else {
            Ok((n as usize) / size_of::<InputEvent>())
        }
    }
}

impl Drop for PhysicalKeyboard {
    fn drop(&mut self) {
        if self.grabbed {
            unsafe {
                ioctl(self.fd, EVIOCGRAB, 0i32);
            }
            self.grabbed = false;
        }
        unsafe {
            close(self.fd);
        }
    }
}

pub struct VirtualKeyboard {
    fd: i32,
    created: bool,
}

impl VirtualKeyboard {
    pub fn create(
        name: &str,
        phys_id: InputId,
        phys_key_bits: &[u8; 96],
        extra_keys: &[u16],
    ) -> io::Result<Self> {
        let c_dev = CString::new("/dev/uinput").unwrap();
        let fd = unsafe { open(c_dev.as_ptr() as *const u8, O_WRONLY | O_NONBLOCK | O_CLOEXEC) };
        if fd < 0 {
            return Err(io::Error::last_os_error());
        }

        let mut vk = Self { fd, created: false };

        if unsafe { ioctl(fd, UI_SET_EVBIT, EV_SYN as i32) } < 0
            || unsafe { ioctl(fd, UI_SET_EVBIT, EV_KEY as i32) } < 0
        {
            return Err(io::Error::last_os_error());
        }

        for code in 0..=KEY_MAX {
            let byte = phys_key_bits[code / 8];
            if (byte & (1 << (code % 8))) != 0 {
                if unsafe { ioctl(fd, UI_SET_KEYBIT, code as i32) } < 0 {
                    return Err(io::Error::last_os_error());
                }
            }
        }

        for &code in extra_keys {
            if usize::from(code) <= KEY_MAX {
                if unsafe { ioctl(fd, UI_SET_KEYBIT, code as i32) } < 0 {
                    return Err(io::Error::last_os_error());
                }
            }
        }

        let mut setup: UinputSetup = unsafe { zeroed() };
        setup.id = InputId {
            bustype: phys_id.bustype,
            vendor: phys_id.vendor,
            product: phys_id.product,
            version: phys_id.version.wrapping_add(1),
        };
        let bytes = name.as_bytes();
        let copy_len = bytes.len().min(79);
        setup.name[..copy_len].copy_from_slice(&bytes[..copy_len]);

        if unsafe { ioctl(fd, UI_DEV_SETUP, &setup) } < 0 {
            return Err(io::Error::last_os_error());
        }
        if unsafe { ioctl(fd, UI_DEV_CREATE) } < 0 {
            return Err(io::Error::last_os_error());
        }
        vk.created = true;
        Ok(vk)
    }

    pub fn emit_batch(&self, events: &[(u16, i32)]) -> io::Result<()> {
        if events.is_empty() {
            return Ok(());
        }
        let mut buf: Vec<InputEvent> = Vec::with_capacity(events.len() + 1);
        for &(code, value) in events {
            buf.push(InputEvent {
                tv_sec: 0,
                tv_usec: 0,
                type_: EV_KEY,
                code,
                value,
            });
        }
        buf.push(InputEvent {
            tv_sec: 0,
            tv_usec: 0,
            type_: EV_SYN,
            code: SYN_REPORT,
            value: 0,
        });
        let raw_len = buf.len() * size_of::<InputEvent>();
        let written = unsafe { write(self.fd, buf.as_ptr() as *const c_void, raw_len) };
        if written < 0 {
            Err(io::Error::last_os_error())
        } else {
            Ok(())
        }
    }
}

impl Drop for VirtualKeyboard {
    fn drop(&mut self) {
        if self.created {
            unsafe {
                ioctl(self.fd, UI_DEV_DESTROY);
            }
            self.created = false;
        }
        unsafe {
            close(self.fd);
        }
    }
}

pub struct InotifyWatcher {
    fd: i32,
}

impl InotifyWatcher {
    pub fn new(dir: &str) -> io::Result<Self> {
        let fd = unsafe { inotify_init1(IN_NONBLOCK | IN_CLOEXEC) };
        if fd < 0 {
            return Err(io::Error::last_os_error());
        }
        let c_dir = CString::new(dir).map_err(|_| io::Error::other("invalid watch dir"))?;
        let wd = unsafe { inotify_add_watch(fd, c_dir.as_ptr() as *const u8, IN_CREATE | IN_ATTRIB) };
        if wd < 0 {
            let err = io::Error::last_os_error();
            unsafe { close(fd) };
            return Err(err);
        }
        Ok(Self { fd })
    }

    pub fn fd(&self) -> i32 {
        self.fd
    }

    pub fn drain(&self) {
        let mut buf = [0u8; 512];
        loop {
            let n = unsafe { read(self.fd, buf.as_mut_ptr() as *mut c_void, buf.len()) };
            if n <= 0 {
                break;
            }
        }
    }
}

impl Drop for InotifyWatcher {
    fn drop(&mut self) {
        unsafe {
            close(self.fd);
        }
    }
}
