//! INI-style config parser and validation for kbdlayer.

use crate::keycodes::{keycode_name, parse_keycode, KEY_MAX};
use std::fs;
use std::path::Path;

pub const DEFAULT_DEVICE_NAME: &str = "Book Cover Keyboard Slim (EF-DT730)";
pub const DEFAULT_VIRTUAL_NAME: &str = "Book Cover Keyboard Slim (Virtual)";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TapAction {
    None,
    Key(u16),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    Key(u16),
    Exec(String),
}

#[derive(Clone, Debug)]
pub struct LayerConfig {
    pub name: String,
    pub trigger: u16,
    pub tap: TapAction,
    pub bindings: Vec<Option<Action>>,
}

impl LayerConfig {
    fn new(name: String, trigger: u16, tap: TapAction) -> Self {
        Self {
            name,
            trigger,
            tap,
            bindings: vec![None; KEY_MAX + 1],
        }
    }

    pub fn binding_pairs(&self) -> Vec<(u16, &Action)> {
        self.bindings
            .iter()
            .enumerate()
            .filter_map(|(src, dst)| dst.as_ref().map(|d| (src as u16, d)))
            .collect()
    }
}

#[derive(Clone, Debug)]
pub struct Config {
    pub device_name: String,
    pub virtual_name: String,
    pub remaps: [Option<u16>; KEY_MAX + 1],
    pub layers: Vec<LayerConfig>,
}

impl Config {
    pub fn load(path: &Path) -> Result<Self, String> {
        let text = fs::read_to_string(path)
            .map_err(|e| format!("failed to read {}: {}", path.display(), e))?;
        Self::parse(&text)
    }

    pub fn parse(text: &str) -> Result<Self, String> {
        #[derive(PartialEq, Eq)]
        enum Section {
            None,
            Device,
            Remap,
            Layer(usize),
        }

        struct PendingLayer {
            name: String,
            line: usize,
            trigger: Option<u16>,
            tap: TapAction,
            raw_bindings: Vec<(usize, u16, Action)>,
        }

        let mut device_name = DEFAULT_DEVICE_NAME.to_string();
        let mut virtual_name = DEFAULT_VIRTUAL_NAME.to_string();
        let mut remaps = [None; KEY_MAX + 1];
        let mut pending_layers: Vec<PendingLayer> = Vec::new();
        let mut section = Section::None;

        for (idx, raw_line) in text.lines().enumerate() {
            let line_no = idx + 1;
            let line = strip_comment(raw_line).trim();
            if line.is_empty() {
                continue;
            }

            if line.starts_with('[') && line.ends_with(']') {
                let hdr = line[1..line.len() - 1].trim();
                if hdr.eq_ignore_ascii_case("device") {
                    section = Section::Device;
                } else if hdr.eq_ignore_ascii_case("remap") {
                    section = Section::Remap;
                } else if let Some(layer_name) = hdr
                    .strip_prefix("layer.")
                    .or_else(|| hdr.strip_prefix("LAYER."))
                {
                    let lname = layer_name.trim();
                    if lname.is_empty() {
                        return Err(format!("line {line_no}: empty layer name in [{hdr}]"));
                    }
                    if pending_layers.iter().any(|l| l.name == lname) {
                        return Err(format!("line {line_no}: duplicate section [layer.{lname}]"));
                    }
                    let lidx = pending_layers.len();
                    pending_layers.push(PendingLayer {
                        name: lname.to_string(),
                        line: line_no,
                        trigger: None,
                        tap: TapAction::None,
                        raw_bindings: Vec::new(),
                    });
                    section = Section::Layer(lidx);
                } else {
                    return Err(format!("line {line_no}: unknown section [{hdr}]"));
                }
                continue;
            }

            let Some((k_raw, v_raw)) = line.split_once('=') else {
                return Err(format!("line {line_no}: expected `key = value`"));
            };
            let key = k_raw.trim();
            let val = v_raw.trim();

            match section {
                Section::None => {
                    return Err(format!("line {line_no}: key-value outside any [section]"));
                }
                Section::Device => {
                    if key.eq_ignore_ascii_case("name") {
                        if val.is_empty() {
                            return Err(format!("line {line_no}: device name cannot be empty"));
                        }
                        device_name = val.to_string();
                    } else if key.eq_ignore_ascii_case("virtual_name") {
                        if val.is_empty() || val.len() > 79 {
                            return Err(format!(
                                "line {line_no}: virtual_name must be 1..=79 bytes"
                            ));
                        }
                        virtual_name = val.to_string();
                    } else {
                        return Err(format!("line {line_no}: unknown [device] key `{key}`"));
                    }
                }
                Section::Remap => {
                    let src = parse_keycode(key).ok_or_else(|| {
                        format!("line {line_no}: unknown source key `{key}`")
                    })?;
                    let dst = parse_keycode(val).ok_or_else(|| {
                        format!("line {line_no}: unknown target key `{val}`")
                    })?;
                    remaps[usize::from(src)] = Some(dst);
                }
                Section::Layer(lidx) => {
                    let layer = &mut pending_layers[lidx];
                    if key.eq_ignore_ascii_case("trigger") {
                        let trig = parse_keycode(val).ok_or_else(|| {
                            format!("line {line_no}: unknown trigger key `{val}`")
                        })?;
                        layer.trigger = Some(trig);
                    } else if key.eq_ignore_ascii_case("tap") {
                        if val.eq_ignore_ascii_case("none") || val.eq_ignore_ascii_case("noop") {
                            layer.tap = TapAction::None;
                        } else {
                            let k = parse_keycode(val).ok_or_else(|| {
                                format!("line {line_no}: unknown tap key `{val}`")
                            })?;
                            layer.tap = TapAction::Key(k);
                        }
                    } else {
                        let src = parse_keycode(key).ok_or_else(|| {
                            format!("line {line_no}: unknown layer source key `{key}`")
                        })?;
                        let action = if let Some(cmd) = parse_exec_value(val) {
                            if cmd.is_empty() {
                                return Err(format!("line {line_no}: empty command after `exec`"));
                            }
                            Action::Exec(cmd.to_string())
                        } else {
                            let dst = parse_keycode(val).ok_or_else(|| {
                                format!("line {line_no}: unknown layer target key `{val}`")
                            })?;
                            Action::Key(dst)
                        };
                        layer.raw_bindings.push((line_no, src, action));
                    }
                }
            }
        }

        let mut layers = Vec::with_capacity(pending_layers.len());
        for pl in pending_layers {
            let trigger = pl.trigger.ok_or_else(|| {
                format!(
                    "line {}: [layer.{}] missing required `trigger = ...`",
                    pl.line, pl.name
                )
            })?;
            if layers.iter().any(|l: &LayerConfig| l.trigger == trigger) {
                return Err(format!(
                    "line {}: [layer.{}] duplicates trigger {}",
                    pl.line,
                    pl.name,
                    keycode_name(trigger)
                ));
            }
            let mut lc = LayerConfig::new(pl.name, trigger, pl.tap);
            for (bline, src, dst) in pl.raw_bindings {
                if src == trigger {
                    return Err(format!(
                        "line {bline}: binding source cannot equal layer trigger {}",
                        keycode_name(trigger)
                    ));
                }
                lc.bindings[usize::from(src)] = Some(dst);
            }
            layers.push(lc);
        }

        Ok(Self {
            device_name,
            virtual_name,
            remaps,
            layers,
        })
    }

    /// Collects all target keycodes configured across `[remap]` and `[layer.*]`
    /// so the virtual uinput device always declares support for them.
    pub fn all_output_keys(&self) -> Vec<u16> {
        let mut present = [false; KEY_MAX + 1];
        for dst in self.remaps.iter().flatten() {
            present[usize::from(*dst)] = true;
        }
        for layer in &self.layers {
            if let TapAction::Key(k) = layer.tap {
                present[usize::from(k)] = true;
            }
            for action in layer.bindings.iter().flatten() {
                if let Action::Key(dst) = action {
                    present[usize::from(*dst)] = true;
                }
            }
        }
        present
            .iter()
            .enumerate()
            .filter_map(|(code, &on)| on.then_some(code as u16))
            .collect()
    }
}

fn parse_exec_value(val: &str) -> Option<&str> {
    if val.len() >= 4 && val.as_bytes()[..4].eq_ignore_ascii_case(b"exec") {
        let rest = &val[4..];
        if rest.is_empty() || rest.starts_with(char::is_whitespace) {
            return Some(rest.trim());
        }
    }
    None
}

fn strip_comment(line: &str) -> &str {
    for (i, b) in line.bytes().enumerate() {
        if b == b'#' || b == b';' {
            return &line[..i];
        }
    }
    line
}
