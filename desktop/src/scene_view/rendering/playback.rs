use scene_logic::edit::AssetRef;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Default)]
pub(in crate::scene_view) struct Playback {
    started: f64,
    frozen: Option<f64>,
    paused_assets: BTreeSet<AssetRef>,
    epochs: BTreeMap<AssetRef, f64>,
    pub press: Option<(AssetRef, u64)>,
    interaction_disabled: bool,
}

impl Playback {
    pub fn controls(
        &mut self,
        ui: &mut eframe::egui::Ui,
        pointer: &mut scene_logic::input::Input<AssetRef>,
    ) {
        if ui
            .button(if self.paused() {
                "アニメ再生"
            } else {
                "アニメ停止"
            })
            .clicked()
        {
            self.set_paused(ui.input(|input| input.time), !self.paused());
            ui.ctx().request_repaint();
        }
        let mut interactive = self.interactive();
        if ui.checkbox(&mut interactive, "ボタン操作").changed() {
            self.set_interactive(interactive);
            pointer.cancel();
        }
    }
    pub fn restart(&mut self, now: f64) {
        self.started = now;
        if self.frozen.is_some() {
            self.frozen = Some(now);
        }
        self.paused_assets.clear();
        self.epochs.clear();
        self.press = None;
    }

    pub fn elapsed(&self, now: f64) -> f64 {
        (self.frozen.unwrap_or(now) - self.started).max(0.0)
    }

    pub fn time(&self, reference: &AssetRef, now: f64) -> f64 {
        if self.paused_assets.contains(reference) {
            return 0.0;
        }
        // Per-asset playback time = shared elapsed time minus its latest restart epoch.
        (self.elapsed(now) - self.epochs.get(reference).copied().unwrap_or(0.0)).max(0.0)
    }

    pub fn paused(&self) -> bool {
        self.frozen.is_some()
    }

    pub fn set_paused(&mut self, now: f64, paused: bool) {
        match (self.frozen, paused) {
            (None, true) => self.frozen = Some(now),
            (Some(frozen), false) => {
                // Shift the start by the paused interval so the next sample resumes the frozen pose.
                self.started += (now - frozen).max(0.0);
                self.frozen = None;
            }
            _ => {}
        }
    }

    pub fn toggle_asset(&mut self, reference: &AssetRef, now: f64) -> bool {
        if self.paused_assets.remove(reference) {
            self.epochs.insert(reference.clone(), self.elapsed(now));
            true
        } else {
            self.paused_assets.insert(reference.clone());
            false
        }
    }

    pub fn running(&self, reference: &AssetRef) -> bool {
        !self.paused() && !self.paused_assets.contains(reference)
    }

    pub fn interactive(&self) -> bool {
        !self.interaction_disabled
    }

    pub fn set_interactive(&mut self, enabled: bool) {
        self.interaction_disabled = !enabled;
        if !enabled {
            self.press = None;
        }
    }
}
