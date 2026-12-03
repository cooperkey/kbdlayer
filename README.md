# kbdlayer

Zero-dependency Rust `evdev` + `/dev/uinput` keyboard layer remapper daemon for rooted Android devices.

Built as a lightweight, system-wide alternative to Accessibility-based keymappers: operates directly at the Linux input subsystem layer, consumes **~772 KB RSS** and **0.0% idle CPU**, links solely against Android's native `libc.so` and `libdl.so`, and works uniformly across native Android apps, Termux, and Termux:X11 regardless of software layout (QWERTY, Colemak-DH, etc.).

---

## Key Features

- **Zero External Dependencies:** Pure Rust standard library + raw FFI bindings to Android Bionic `libc` and Linux `evdev` / `uinput` / `inotify` / `poll` syscalls (~324 KB stripped LTO release binary).
- **Hold-Layer & Tap-Hold Support:** Define custom layer trigger keys (e.g. `Lang` / `KEY_HANGEUL` + `H/J/K/L` -> `Left/Down/Up/Right`) with optional `tap = none` or fallback tap keycode.
- **Physical Scancode Operation:** Translates hardware Linux scancodes before Android's Key Character Map / layout overlays apply.
- **Modifier Pass-Through:** Combines naturally with held modifiers (`Shift + Lang + H` emits `Shift + Left`, `Ctrl + Lang + H` emits `Ctrl + Left`, etc.).
- **No Stuck Keys:** Tracks the virtual output keycode per pressed physical scancode (`[Option<u16>; 768]`). Releasing the layer trigger key _before_ releasing a mapped key still releases the mapped virtual keycode cleanly.
- **Live Config Reload & Hotplug:** `SIGHUP` reloads configuration without restarting or rebooting; `inotify` on `/dev/input` handles keyboard detach/reattach automatically.
- **Preserves Hardware Keylayouts:** Virtual `/dev/uinput` device mirrors the physical keyboard's `bustype`, `vendor`, and `product` IDs so Android `EventHub` continues loading device-specific `.kl` files (e.g. `Vendor_04e8_Product_a035.kl`).

> [!NOTE]
> Tested on Samsumg Galaxy Tab S7 FE only.

---

## Architecture

```
Physical Keyboard (/dev/input/event13)
   │  exclusive EVIOCGRAB
   ▼
kbdlayer (root daemon, blocking poll() on evdev + inotify)
   │  [Option<u16>; 768] state machine + config layers/remaps
   ▼
Virtual Keyboard (/dev/uinput -> /dev/input/event14)
   │  mirrors vendor/product IDs ("Book Cover Keyboard Slim (Virtual)")
   ▼
Android InputReader -> Vendor_XXXX_Product_YYYY.kl -> Overlay KCM -> Apps / Termux / X11
```

On shutdown (`SIGTERM`/`SIGINT`) or device disconnect (`ENODEV`/`POLLHUP`), RAII `Drop` guards flush key-up events for any held keys, release `EVIOCGRAB`, and destroy the virtual uinput device (`UI_DEV_DESTROY`). If the process terminates unexpectedly, the Linux kernel releases `EVIOCGRAB` automatically on file descriptor close.

---

## Repository Layout

```
kbdlayer/
├── Cargo.toml           # Zero-dependency crate + size-optimized release profile
├── config.example.conf  # Example INI configuration
├── kbdlayer             # CLI management wrapper (build/start/stop/reload/status/log)
├── README.md
└── src/
    ├── main.rs          # CLI args, daemon loop, poll(), SIGHUP reload, hotplug
    ├── evdev.rs         # Bionic aarch64 FFI wrappers (evdev, uinput, inotify, sigaction)
    ├── engine.rs        # Zero-allocation active-key state machine + unit tests
    ├── config.rs        # INI parser, validation, and key capability collection
    └── keycodes.rs      # Linux evdev keycode table, aliases, and numeric parser
```

---

## Prerequisites & Installation

### Requirements

- Rooted Android device (`su` via Magisk) with `/dev/uinput` (`CONFIG_INPUT_UINPUT=y`)
- Termux with `rustc` and `cargo` installed (`aarch64-linux-android` target)

### Setup from Scratch

1. Clone or initialize the repository at `~/kbdlayer` and link the CLI wrapper:

   ```sh
   chmod +x ~/kbdlayer/kbdlayer
   ln -sf ~/kbdlayer/kbdlayer "$PREFIX/bin/kbdlayer"
   ```

2. Create your active configuration:

   ```sh
   mkdir -p ~/.config/kbdlayer
   cp ~/kbdlayer/config.example.conf ~/.config/kbdlayer/config.conf
   ```

3. Build the release binary and install it to `/data/adb/kbdlayer/kbdlayer`:

   ```sh
   kbdlayer build
   ```

4. Validate config and start the daemon:

   ```sh
   kbdlayer test-config
   kbdlayer start
   kbdlayer status
   ```

5. (Optional) Enable automatic startup on boot via Magisk `service.d` (`/data/adb/service.d/20-kbdlayer.sh`, mode `0755`, owned by `root:root`):
   ```sh
   #!/system/bin/sh
   while [ "$(getprop sys.boot_completed)" != "1" ]; do
       sleep 2
   done
   sleep 2
   if [ -x /data/adb/kbdlayer/kbdlayer ]; then
       /data/adb/kbdlayer/kbdlayer -d -c /data/data/com.termux/files/home/.config/kbdlayer/config.conf
   fi
   ```

---

## Configuration Reference

Default path: `~/.config/kbdlayer/config.conf`

Comments start with `#` or `;` (full-line or inline).

### `[device]`

- `name`: Substring matched against `/dev/input/event*` `EVIOCGNAME` (default: `Book Cover Keyboard Slim (EF-DT730)`).
- `virtual_name`: Name assigned to the `/dev/uinput` virtual keyboard (1–79 bytes; default: `Book Cover Keyboard Slim (Virtual)`). Automatically excluded from device scanning to prevent grab loops.

### `[remap]`

Optional static 1:1 physical scancode remappings applied when no layer overrides the key:

```ini
[remap]
# KEY_CAPSLOCK = KEY_ESC
```

### `[layer.<name>]`

Defines a hold-activated layer. Layers are evaluated in declaration order.

- `trigger` (required): Physical key activating the layer while held.
- `tap` (optional, default `none`):
  - `none` (or `noop`): Suppresses the trigger key even if tapped alone.
  - `<KEY>`: Emits a tap (`down` + `up`) of `<KEY>` on release if no other key was pressed while held.
- `<SRC> = <DST>`: Maps physical key `<SRC>` to `<DST>` while the layer is held.

### Key Names & Scancodes

Key parsing is case-insensitive and accepts:

- Standard Linux names with or without `KEY_` prefix: `KEY_HANGEUL`, `KEY_H`, `KEY_LEFT`, `KEY_LEFTSHIFT`, `KEY_FN`, `KEY_LANGUAGE`, etc.
- Built-in aliases: `LANG` / `HANGEUL` / `KANA` (`122`), `EISU` / `HANJA` (`123`), `ESC` / `ESCAPE` (`1`), `BS` / `BACKSPACE` (`14`), `RET` / `RETURN` / `ENTER` (`28`), `SPC` / `SPACE` (`57`), `CAPS` / `CAPSLOCK` (`58`), `DEL` (`111`), `INS` (`110`), `PGUP` (`104`), `PGDN` (`109`), `LCTRL`/`RCTRL`, `LSHIFT`/`RSHIFT`, `LALT`/`RALT`, `LMETA`/`RMETA`, `LSUPER`/`RSUPER`.
- Raw decimal or hex Linux scancodes (`0..=767`, e.g. `122`, `0x7a`).

### Example (Multiple Layers)

```ini
[device]
name = Book Cover Keyboard Slim (EF-DT730)
virtual_name = Book Cover Keyboard Slim (Virtual)

[remap]
# Static 1:1 remaps here

[layer.nav]
trigger = KEY_HANGEUL
tap = none
KEY_H = KEY_LEFT
KEY_J = KEY_DOWN
KEY_K = KEY_UP
KEY_L = KEY_RIGHT
KEY_U = KEY_HOME
KEY_O = KEY_END
KEY_I = KEY_PAGEUP
KEY_M = KEY_PAGEDOWN
```

---

## CLI & Zero-Reboot Workflows

### Wrapper Commands

```sh
kbdlayer build        # Compile release binary and install to /data/adb/kbdlayer/kbdlayer
kbdlayer test-config  # Validate ~/.config/kbdlayer/config.conf
kbdlayer start        # Start root daemon in background
kbdlayer stop         # Stop daemon cleanly (flushes keys, releases EVIOCGRAB)
kbdlayer restart      # Stop and start daemon
kbdlayer reload       # Send SIGHUP to reload config live without rebooting
kbdlayer status       # Show PID, CPU/RSS, and Android InputReader registration
kbdlayer log          # Print /data/local/tmp/kbdlayer.log
```

### Direct Binary Flags

```text
kbdlayer [-c CONFIG] [-d] [--pid PID] [--log LOG] [--test-config]
```

- **Edit bindings without rebooting:** Edit `~/.config/kbdlayer/config.conf`, run `kbdlayer test-config`, then run `kbdlayer reload`. Invalid configs are rejected on `SIGHUP` while keeping the active config running. (If `device_name`, `virtual_name`, or the set of output keycodes changed, `kbdlayer` automatically reattaches `/dev/uinput` with updated capabilities.)
- **Recompile code without rebooting:** Edit source under `~/kbdlayer/src/`, then run `kbdlayer build && kbdlayer restart`.

---

## Safety, Hotplug & Coexistence

- **Launch key-release guard:** Before activating `EVIOCGRAB`, `kbdlayer` waits (up to 2000 ms via `EVIOCGKEY`) for all physical keys to be released so pressing `Enter` to launch the daemon does not get stuck.
- **Hotplug:** Detaching or reattaching the Pogo/USB keyboard wakes the `inotify` watcher on `/dev/input` and rebinds automatically.
- **Magisk `.kl` modules:** Because `/dev/uinput` inherits the physical `vendor`/`product` IDs, existing Magisk keylayout remaps (such as `CapsLock`/`Esc` swaps or right-to-left modifier mappings in `Vendor_04e8_Product_a035.kl`) remain active.
- **`android-mouseless`:** Since `kbdlayer` holds `EVIOCGRAB` on the physical `/dev/input/event*` node, any secondary `evdev` consumer targeting the Samsung keyboard should start after `kbdlayer` or target `"Book Cover Keyboard Slim (Virtual)"`.

---

## Testing & Troubleshooting

Run the unit test suite:

```sh
cd ~/kbdlayer && cargo test
```

Inspect active devices and logs:

```sh
kbdlayer status
kbdlayer log
su -c "cat /proc/bus/input/devices"
su -c "dumpsys input | grep -A 18 'Book Cover Keyboard Slim (Virtual)'"
```
