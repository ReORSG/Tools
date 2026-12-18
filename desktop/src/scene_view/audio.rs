use eframe::egui;
use rodio::{Decoder, OutputStream, OutputStreamBuilder, Sink, Source};
use scene_logic::{
    audio::{BgmSelection, MAX_SIMULTANEOUS_EFFECTS, Volume},
    document::{AudioBindings, AudioSelection},
    edit::{AssetRef, Kind},
    layout::SceneLayout,
};
use serde_json::{Value, json};
use std::{io::Cursor, path::Path, sync::mpsc, time::Duration};

struct Pending {
    path: String,
    bgm: bool,
    result: mpsc::Receiver<Result<(String, Vec<u8>), String>>,
}

struct Playing {
    path: String,
    hash: String,
    sink: Sink,
}

pub(super) struct AudioPanel {
    stream: Option<OutputStream>,
    bgm: Option<Playing>,
    effects: Vec<Playing>,
    pending: Vec<Pending>,
    allow_hca: bool,
    bgm_volume: u8,
    se_volume: u8,
    message: String,
}

impl Default for AudioPanel {
    fn default() -> Self {
        Self {
            stream: None,
            bgm: None,
            effects: Vec::new(),
            pending: Vec::new(),
            allow_hca: false,
            bgm_volume: 25,
            se_volume: 35,
            message: String::new(),
        }
    }
}

impl AudioPanel {
    pub(super) fn stop(&mut self) {
        self.pending.clear();
        self.bgm = None;
        self.effects.clear();
        self.stream = None;
        self.message.clear();
    }

    fn request(&mut self, root: &Path, path: &str, bgm: bool) {
        if path.to_ascii_lowercase().ends_with(".hca") && !self.allow_hca {
            self.message = "Allow the external HCA decoder before playback.".into();
            return;
        }
        if bgm {
            self.pending.retain(|request| !request.bgm);
        } else if self.effects.len() + self.pending.iter().filter(|request| !request.bgm).count()
            >= MAX_SIMULTANEOUS_EFFECTS
            || self.effects.iter().any(|effect| effect.path == path)
            || self
                .pending
                .iter()
                .any(|request| !request.bgm && request.path == path)
        {
            return;
        }
        let request = json!({"operation":"audio", "root":root, "path":path, "allow_hca":self.allow_hca, "known_sha256":""});
        let (sender, result) = mpsc::channel();
        std::thread::spawn(move || {
            let prepared = tools_platform::invoke(&request, std::io::empty())
                .map_err(|error| error.to_string())
                .and_then(|(meta, bytes)| {
                    Ok((
                        meta["sha256"]
                            .as_str()
                            .ok_or("Missing audio hash")?
                            .to_owned(),
                        bytes,
                    ))
                });
            let _ = sender.send(prepared);
        });
        self.pending.push(Pending {
            path: path.to_owned(),
            bgm,
            result,
        });
        self.message = "Preparing audio…".into();
    }

    fn start(
        &mut self,
        path: String,
        bgm: bool,
        hash: String,
        bytes: Vec<u8>,
    ) -> Result<(), String> {
        if bgm && self.bgm.as_ref().is_some_and(|track| track.hash == hash) {
            return Ok(());
        }
        let source = Decoder::try_from(Cursor::new(bytes)).map_err(|error| error.to_string())?;
        if self.stream.is_none() {
            self.stream = Some(
                OutputStreamBuilder::open_default_stream().map_err(|error| error.to_string())?,
            );
        }
        let sink = Sink::connect_new(self.stream.as_ref().unwrap().mixer());
        sink.set_volume(
            Volume::percent(if bgm { self.bgm_volume } else { self.se_volume })
                .unwrap()
                .gain() as f32,
        );
        if bgm {
            sink.append(source.repeat_infinite());
            self.bgm = Some(Playing { path, hash, sink });
        } else {
            sink.append(source);
            self.effects.push(Playing { path, hash, sink });
        }
        Ok(())
    }

    fn poll(&mut self, ui: &egui::Ui) {
        self.effects.retain(|effect| !effect.sink.empty());
        for request in std::mem::take(&mut self.pending) {
            let result = match request.result.try_recv() {
                Ok(result) => result,
                Err(mpsc::TryRecvError::Empty) => {
                    self.pending.push(request);
                    continue;
                }
                Err(mpsc::TryRecvError::Disconnected) => Err("Audio preparation stopped".into()),
            };
            self.message = match result
                .and_then(|(hash, bytes)| self.start(request.path, request.bgm, hash, bytes))
            {
                Ok(()) => "Playing audio".into(),
                Err(error) => format!("Audio playback failed: {error}"),
            };
        }
        if !self.pending.is_empty() || !self.effects.is_empty() {
            ui.ctx().request_repaint_after(Duration::from_millis(50));
        }
    }

    pub(super) fn show(&mut self, ui: &mut egui::Ui, root: &Path, layout: &SceneLayout<'_, Value>) {
        self.poll(ui);
        ui.collapsing("Audio playback", |ui| {
            if ui
                .checkbox(&mut self.allow_hca, "Allow HCA preview (external decoder)")
                .changed()
                && !self.allow_hca
            {
                self.stop();
            }
            ui.add(egui::Slider::new(&mut self.bgm_volume, 0..=100).text("BGM volume"));
            ui.add(egui::Slider::new(&mut self.se_volume, 0..=100).text("SE volume"));
            let (bindings, errors) = AudioBindings::inspect_layout(layout);
            for error in errors {
                ui.label(format!("{:?}", error));
            }
            for reference in layout.nodes.keys() {
                let (kind, name) = reference.parts();
                let registration = match kind {
                    Kind::Bgm => bindings.bgm(name),
                    Kind::Se => bindings.effect(name),
                    _ => continue,
                };
                if let Some(registration) = registration
                    && ui.button(format!("Play {}", reference.as_str())).clicked()
                {
                    self.request(root, registration.path.relative(), kind == Kind::Bgm);
                }
            }
            ui.horizontal(|ui| {
                if ui.button("Stop BGM").clicked() {
                    self.bgm = None;
                    self.pending.retain(|request| !request.bgm);
                }
                if ui.button("Stop SE").clicked() {
                    self.effects.clear();
                    self.pending.retain(|request| request.bgm);
                }
            });
            ui.label(&self.message);
        });
        if let Some(track) = &self.bgm {
            track
                .sink
                .set_volume(Volume::percent(self.bgm_volume).unwrap().gain() as f32);
        }
        for effect in &self.effects {
            effect
                .sink
                .set_volume(Volume::percent(self.se_volume).unwrap().gain() as f32);
        }
    }

    pub(super) fn automatic_bgm(&mut self, root: &Path, layout: &SceneLayout<'_, Value>) {
        let (bindings, _) = AudioBindings::inspect_layout(layout);
        if let Ok(AudioSelection::Play(track)) = bindings.select_bgm(BgmSelection::Automatic) {
            self.request(root, track.path.relative(), true);
        }
    }

    pub(super) fn effect(
        &mut self,
        root: &Path,
        layout: &SceneLayout<'_, Value>,
        reference: &AssetRef,
    ) {
        let (bindings, _) = AudioBindings::inspect_layout(layout);
        if let Some(node) = layout.nodes.get(reference) {
            match bindings.attached_effect(node.data) {
                Ok(Some(track)) => self.request(root, track.path.relative(), false),
                Ok(None) => {}
                Err(error) => self.message = format!("Invalid sound effect: {error:?}"),
            }
        }
    }
}
