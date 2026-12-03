//! kbdlayer root daemon: evdev grab -> layer state machine -> uinput virtual keyboard.

mod config;
mod engine;
mod evdev;
mod keycodes;

use config::{Action, Config};
use engine::{Engine, EngineEvent};
use evdev::{
    daemonize, install_signal_handlers, poll_fds, InotifyWatcher, InputEvent, PhysicalKeyboard,
    PollFd, VirtualKeyboard, EAGAIN, EINTR, ENODEV, EV_KEY, POLLERR, POLLHUP, POLLIN, POLLNVAL,
    RELOAD_FLAG, SHUTDOWN_FLAG,
};
use keycodes::keycode_name;
use std::env;
use std::fs;
use std::path::PathBuf;
use std::process;
use std::sync::atomic::Ordering;
use std::thread;
use std::time::Duration;

const DEFAULT_CONFIG: &str = "/data/data/com.termux/files/home/.config/kbdlayer/config.conf";
const DEFAULT_PID: &str = "/data/local/tmp/kbdlayer.pid";
const DEFAULT_LOG: &str = "/data/local/tmp/kbdlayer.log";

struct CliOpts {
    config_path: PathBuf,
    pid_path: String,
    log_path: String,
    daemon: bool,
    test_config: bool,
}

fn parse_args() -> Result<CliOpts, String> {
    let mut opts = CliOpts {
        config_path: PathBuf::from(DEFAULT_CONFIG),
        pid_path: DEFAULT_PID.to_string(),
        log_path: DEFAULT_LOG.to_string(),
        daemon: false,
        test_config: false,
    };

    let mut args = env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "-c" | "--config" => {
                let p = args.next().ok_or("missing path after --config")?;
                opts.config_path = PathBuf::from(p);
            }
            "--pid" => {
                opts.pid_path = args.next().ok_or("missing path after --pid")?;
            }
            "--log" => {
                opts.log_path = args.next().ok_or("missing path after --log")?;
            }
            "-d" | "--daemon" => opts.daemon = true,
            "--test-config" => opts.test_config = true,
            "-h" | "--help" => {
                println!(
                    "Usage: kbdlayer [-c CONFIG] [-d] [--pid PID] [--log LOG] [--test-config]"
                );
                process::exit(0);
            }
            other => return Err(format!("unknown argument: {other}")),
        }
    }
    Ok(opts)
}

fn print_config_summary(cfg: &Config) {
    println!("[kbdlayer] target device: \"{}\"", cfg.device_name);
    println!("[kbdlayer] virtual device: \"{}\"", cfg.virtual_name);
    let remap_count = cfg.remaps.iter().filter(|r| r.is_some()).count();
    println!("[kbdlayer] static remaps: {remap_count}");
    for layer in &cfg.layers {
        let tap_str = match layer.tap {
            config::TapAction::None => "none".to_string(),
            config::TapAction::Key(k) => keycode_name(k),
        };
        let pairs: Vec<String> = layer
            .binding_pairs()
            .into_iter()
            .map(|(s, action)| match action {
                Action::Key(d) => format!("{}->{}", keycode_name(s), keycode_name(*d)),
                Action::Exec(cmd) => format!("{}->exec({cmd})", keycode_name(s)),
            })
            .collect();
        println!(
            "[kbdlayer] layer.{}: trigger={} tap={} [{}]",
            layer.name,
            keycode_name(layer.trigger),
            tap_str,
            pairs.join(", ")
        );
    }
}

fn dispatch_events(
    events: &[EngineEvent],
    virt: Option<&VirtualKeyboard>,
    key_batch: &mut Vec<(u16, i32)>,
) {
    key_batch.clear();
    for ev in events {
        match ev {
            EngineEvent::Key(code, value) => key_batch.push((*code, *value)),
            EngineEvent::Exec(cmd) => evdev::spawn_detached(cmd),
        }
    }
    if !key_batch.is_empty() {
        if let Some(v) = virt {
            if let Err(e) = v.emit_batch(key_batch) {
                eprintln!("[kbdlayer] uinput write error: {e}");
            }
        }
    }
}

fn attach_devices(cfg: &Config) -> Option<(PhysicalKeyboard, VirtualKeyboard)> {
    let mut phys = PhysicalKeyboard::find_and_open(&cfg.device_name, &cfg.virtual_name)?;
    phys.wait_all_keys_released(2000);

    let extra = cfg.all_output_keys();
    let virt = match VirtualKeyboard::create(&cfg.virtual_name, phys.id, &phys.key_bits, &extra) {
        Ok(v) => v,
        Err(e) => {
            eprintln!("[kbdlayer] failed to create /dev/uinput device: {e}");
            return None;
        }
    };

    if let Err(e) = phys.grab() {
        eprintln!("[kbdlayer] failed to grab {}: {e}", phys.path);
        return None;
    }

    // Brief settle delay so Android EventHub registers the new virtual node.
    thread::sleep(Duration::from_millis(50));
    println!(
        "[kbdlayer] attached {} (\"{}\", {:04x}:{:04x}) -> \"{}\"",
        phys.path, phys.name, phys.id.vendor, phys.id.product, cfg.virtual_name
    );
    Some((phys, virt))
}

fn main() {
    let opts = match parse_args() {
        Ok(o) => o,
        Err(e) => {
            eprintln!("[kbdlayer] {e}");
            process::exit(2);
        }
    };

    let cfg = match Config::load(&opts.config_path) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("[kbdlayer] config error: {e}");
            process::exit(1);
        }
    };

    if opts.test_config {
        println!("[kbdlayer] config OK: {}", opts.config_path.display());
        print_config_summary(&cfg);
        return;
    }

    if let Err(e) = install_signal_handlers() {
        eprintln!("[kbdlayer] failed to install signal handlers: {e}");
        process::exit(1);
    }

    if opts.daemon {
        if let Err(e) = daemonize(&opts.pid_path, &opts.log_path) {
            eprintln!("[kbdlayer] daemonize failed: {e}");
            process::exit(1);
        }
    }

    println!("[kbdlayer] starting (pid={})", process::id());
    print_config_summary(&cfg);

    let watcher = match InotifyWatcher::new("/dev/input") {
        Ok(w) => w,
        Err(e) => {
            eprintln!("[kbdlayer] inotify_init1 failed: {e}");
            process::exit(1);
        }
    };

    let mut engine = Engine::new(cfg);
    let mut attached: Option<(PhysicalKeyboard, VirtualKeyboard)> = None;
    let mut ev_buf = [InputEvent {
        tv_sec: 0,
        tv_usec: 0,
        type_: 0,
        code: 0,
        value: 0,
    }; 64];
    let mut out_events: Vec<EngineEvent> = Vec::with_capacity(8);
    let mut key_batch: Vec<(u16, i32)> = Vec::with_capacity(8);

    while !SHUTDOWN_FLAG.load(Ordering::SeqCst) {
        if RELOAD_FLAG.swap(false, Ordering::SeqCst) {
            match Config::load(&opts.config_path) {
                Ok(new_cfg) => {
                    let needs_reattach = new_cfg.device_name != engine.config().device_name
                        || new_cfg.virtual_name != engine.config().virtual_name
                        || new_cfg.all_output_keys() != engine.config().all_output_keys();

                    engine.reload_config(new_cfg, &mut out_events);
                    dispatch_events(
                        &out_events,
                        attached.as_ref().map(|(_, v)| v),
                        &mut key_batch,
                    );
                    println!(
                        "[kbdlayer] config reloaded from {}",
                        opts.config_path.display()
                    );
                    print_config_summary(engine.config());
                    if needs_reattach && attached.is_some() {
                        println!("[kbdlayer] device/key capabilities changed; reattaching...");
                        attached = None;
                    }
                }
                Err(e) => {
                    eprintln!("[kbdlayer] reload rejected (keeping active config): {e}");
                }
            }
        }

        if attached.is_none() {
            attached = attach_devices(engine.config());
            if attached.is_none() {
                let mut fds = [PollFd {
                    fd: watcher.fd(),
                    events: POLLIN,
                    revents: 0,
                }];
                match poll_fds(&mut fds, 1000) {
                    Ok(n) if n > 0 => watcher.drain(),
                    Err(e) if e.raw_os_error() == Some(EINTR) => {}
                    _ => {}
                }
                continue;
            }
        }

        let (phys_fd, inotify_fd) = {
            let (phys, _) = attached.as_ref().unwrap();
            (phys.fd(), watcher.fd())
        };

        let mut fds = [
            PollFd {
                fd: phys_fd,
                events: POLLIN,
                revents: 0,
            },
            PollFd {
                fd: inotify_fd,
                events: POLLIN,
                revents: 0,
            },
        ];

        match poll_fds(&mut fds, -1) {
            Err(e) if e.raw_os_error() == Some(EINTR) => continue,
            Err(e) => {
                eprintln!("[kbdlayer] poll error: {e}");
                thread::sleep(Duration::from_millis(200));
                continue;
            }
            Ok(_) => {}
        }

        if (fds[1].revents & POLLIN) != 0 {
            watcher.drain();
        }

        let phys_revents = fds[0].revents;
        if (phys_revents & (POLLERR | POLLHUP | POLLNVAL)) != 0 {
            println!("[kbdlayer] keyboard disconnected (revents=0x{phys_revents:x})");
            engine.release_all(&mut out_events);
            dispatch_events(
                &out_events,
                attached.as_ref().map(|(_, v)| v),
                &mut key_batch,
            );
            attached = None;
            continue;
        }

        if (phys_revents & POLLIN) != 0 {
            let mut disconnected = false;
            loop {
                let res = {
                    let (phys, _) = attached.as_ref().unwrap();
                    phys.read_events(&mut ev_buf)
                };
                match res {
                    Ok(0) => {
                        disconnected = true;
                        break;
                    }
                    Ok(count) => {
                        let (_, virt) = attached.as_ref().unwrap();
                        for ev in &ev_buf[..count] {
                            if ev.type_ == EV_KEY {
                                engine.process_key(ev.code, ev.value, &mut out_events);
                                if !out_events.is_empty() {
                                    dispatch_events(&out_events, Some(virt), &mut key_batch);
                                }
                            }
                        }
                    }
                    Err(e) if e.raw_os_error() == Some(EAGAIN) => break,
                    Err(e) if e.raw_os_error() == Some(EINTR) => continue,
                    Err(e) if e.raw_os_error() == Some(ENODEV) => {
                        disconnected = true;
                        break;
                    }
                    Err(e) => {
                        eprintln!("[kbdlayer] read error: {e}");
                        disconnected = true;
                        break;
                    }
                }
            }
            if disconnected {
                println!("[kbdlayer] keyboard device removed; waiting for reconnect");
                engine.release_all(&mut out_events);
                dispatch_events(
                    &out_events,
                    attached.as_ref().map(|(_, v)| v),
                    &mut key_batch,
                );
                attached = None;
            }
        }
    }

    println!("[kbdlayer] shutting down cleanly");
    engine.release_all(&mut out_events);
    dispatch_events(
        &out_events,
        attached.as_ref().map(|(_, v)| v),
        &mut key_batch,
    );
    drop(attached);
    if opts.daemon {
        let _ = fs::remove_file(&opts.pid_path);
    }
}
