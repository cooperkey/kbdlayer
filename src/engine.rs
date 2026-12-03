//! Zero-allocation active-key state machine for layered and static remapping.

use crate::config::{Config, TapAction};
use crate::keycodes::KEY_MAX;

pub struct Engine {
    config: Config,
    /// Virtual output code currently held for each physical scancode.
    active_output: [Option<u16>; KEY_MAX + 1],
    layer_held: Vec<bool>,
    layer_used: Vec<bool>,
}

impl Engine {
    pub fn new(config: Config) -> Self {
        let n_layers = config.layers.len();
        Self {
            config,
            active_output: [None; KEY_MAX + 1],
            layer_held: vec![false; n_layers],
            layer_used: vec![false; n_layers],
        }
    }

    pub fn config(&self) -> &Config {
        &self.config
    }

    /// Translates one physical `EV_KEY` event into `(virtual_code, value)` events.
    pub fn process_key(&mut self, code: u16, value: i32, out: &mut Vec<(u16, i32)>) {
        out.clear();
        let idx = usize::from(code);
        if idx > KEY_MAX {
            return;
        }

        if let Some(lidx) = self.config.layers.iter().position(|l| l.trigger == code) {
            match value {
                1 => {
                    self.layer_held[lidx] = true;
                    self.layer_used[lidx] = false;
                }
                2 => {}
                0 => {
                    if self.layer_held[lidx] {
                        self.layer_held[lidx] = false;
                        if !self.layer_used[lidx] {
                            if let TapAction::Key(tap_code) = self.config.layers[lidx].tap {
                                out.push((tap_code, 1));
                                out.push((tap_code, 0));
                            }
                        }
                    }
                }
                _ => {}
            }
            return;
        }

        match value {
            1 => {
                // Guard against duplicate key-down without prior release.
                if let Some(prev) = self.active_output[idx].take() {
                    out.push((prev, 0));
                }
                for (lidx, held) in self.layer_held.iter().enumerate() {
                    if *held {
                        self.layer_used[lidx] = true;
                    }
                }
                let target = self.resolve_binding(idx);
                self.active_output[idx] = Some(target);
                out.push((target, 1));
            }
            2 => {
                if let Some(target) = self.active_output[idx] {
                    out.push((target, 2));
                }
            }
            0 => {
                if let Some(target) = self.active_output[idx].take() {
                    out.push((target, 0));
                }
            }
            _ => {}
        }
    }

    /// Emits synthetic key-up events for any pressed virtual keys and clears layer state.
    pub fn release_all(&mut self, out: &mut Vec<(u16, i32)>) {
        out.clear();
        for slot in &mut self.active_output {
            if let Some(target) = slot.take() {
                out.push((target, 0));
            }
        }
        self.layer_held.fill(false);
        self.layer_used.fill(false);
    }

    /// Swaps in a validated config after flushing currently held virtual keys.
    pub fn reload_config(&mut self, new_config: Config, out: &mut Vec<(u16, i32)>) {
        self.release_all(out);
        let n_layers = new_config.layers.len();
        self.config = new_config;
        self.layer_held.resize(n_layers, false);
        self.layer_used.resize(n_layers, false);
        self.layer_held.fill(false);
        self.layer_used.fill(false);
    }

    fn resolve_binding(&self, phys_idx: usize) -> u16 {
        for (lidx, held) in self.layer_held.iter().enumerate() {
            if *held {
                if let Some(mapped) = self.config.layers[lidx].bindings[phys_idx] {
                    return mapped;
                }
            }
        }
        self.config.remaps[phys_idx].unwrap_or(phys_idx as u16)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE_CONF: &str = r#"
[device]
name = Book Cover Keyboard Slim (EF-DT730)

[remap]
KEY_CAPSLOCK = KEY_ESC

[layer.nav]
trigger = KEY_HANGEUL
tap = none
KEY_H = KEY_LEFT
KEY_J = KEY_DOWN
KEY_K = KEY_UP
KEY_L = KEY_RIGHT
"#;

    #[test]
    fn nav_layer_hjkl_arrows() {
        let cfg = Config::parse(SAMPLE_CONF).unwrap();
        let mut eng = Engine::new(cfg);
        let mut out = Vec::new();

        // Hold Lang (122) -> suppressed
        eng.process_key(122, 1, &mut out);
        assert!(out.is_empty());

        // Press H(35), J(36), K(37), L(38)
        for (phys, virt) in [(35, 105), (36, 108), (37, 103), (38, 106)] {
            eng.process_key(phys, 1, &mut out);
            assert_eq!(out, vec![(virt, 1)]);
            eng.process_key(phys, 2, &mut out);
            assert_eq!(out, vec![(virt, 2)]);
            eng.process_key(phys, 0, &mut out);
            assert_eq!(out, vec![(virt, 0)]);
        }

        // Release Lang -> suppressed (tap = none)
        eng.process_key(122, 0, &mut out);
        assert!(out.is_empty());
    }

    #[test]
    fn release_trigger_before_key_releases_mapped_arrow() {
        let cfg = Config::parse(SAMPLE_CONF).unwrap();
        let mut eng = Engine::new(cfg);
        let mut out = Vec::new();

        eng.process_key(122, 1, &mut out);
        eng.process_key(35, 1, &mut out); // H -> KEY_LEFT down
        assert_eq!(out, vec![(105, 1)]);

        // Release Lang BEFORE releasing H
        eng.process_key(122, 0, &mut out);
        assert!(out.is_empty());

        // Releasing H must emit KEY_LEFT up (105, 0), NOT KEY_H up (35, 0)
        eng.process_key(35, 0, &mut out);
        assert_eq!(out, vec![(105, 0)]);
    }

    #[test]
    fn modifiers_combine_with_layer() {
        let cfg = Config::parse(SAMPLE_CONF).unwrap();
        let mut eng = Engine::new(cfg);
        let mut out = Vec::new();

        eng.process_key(42, 1, &mut out); // LEFTSHIFT down
        assert_eq!(out, vec![(42, 1)]);
        eng.process_key(122, 1, &mut out); // Lang down
        assert!(out.is_empty());
        eng.process_key(35, 1, &mut out); // H -> LEFT down
        assert_eq!(out, vec![(105, 1)]);
        eng.process_key(35, 0, &mut out);
        assert_eq!(out, vec![(105, 0)]);
        eng.process_key(122, 0, &mut out);
        assert!(out.is_empty());
        eng.process_key(42, 0, &mut out); // LEFTSHIFT up
        assert_eq!(out, vec![(42, 0)]);
    }

    #[test]
    fn tap_action_emits_only_when_unused() {
        let conf = r#"
[layer.nav]
trigger = KEY_HANGEUL
tap = KEY_HANGEUL
KEY_H = KEY_LEFT
"#;
        let cfg = Config::parse(conf).unwrap();
        let mut eng = Engine::new(cfg);
        let mut out = Vec::new();

        // Tap Lang alone
        eng.process_key(122, 1, &mut out);
        assert!(out.is_empty());
        eng.process_key(122, 0, &mut out);
        assert_eq!(out, vec![(122, 1), (122, 0)]);

        // Use Lang + H, then release Lang -> no tap emitted
        eng.process_key(122, 1, &mut out);
        eng.process_key(35, 1, &mut out);
        assert_eq!(out, vec![(105, 1)]);
        eng.process_key(35, 0, &mut out);
        eng.process_key(122, 0, &mut out);
        assert!(out.is_empty());
    }

    #[test]
    fn static_remap_and_release_all() {
        let cfg = Config::parse(SAMPLE_CONF).unwrap();
        let mut eng = Engine::new(cfg);
        let mut out = Vec::new();

        eng.process_key(58, 1, &mut out); // CAPSLOCK -> ESC
        assert_eq!(out, vec![(1, 1)]);
        eng.release_all(&mut out);
        assert_eq!(out, vec![(1, 0)]);
    }

    #[test]
    fn invalid_config_rejected() {
        assert!(Config::parse("[layer.nav]\nKEY_H = KEY_LEFT\n").is_err());
        assert!(Config::parse("[unknown]\nfoo = bar\n").is_err());
        assert!(Config::parse("[layer.nav]\ntrigger = KEY_NONEXISTENT\n").is_err());
        assert!(Config::parse("[layer.nav]\ntrigger = KEY_H\nKEY_H = KEY_LEFT\n").is_err());
    }
}
