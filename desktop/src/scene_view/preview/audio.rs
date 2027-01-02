mod cache;
use cache::{AudioCache, PreparedAudio};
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

use tools_platform::{AudioRevision, audio_revision};

struct Pending {
    path: String,
    bgm: bool,
    result: mpsc::Receiver<Result<(AudioRevision, PreparedAudio), String>>,
}

struct Playing {
    path: String,
    hash: String,
    sink: Sink,
}

pub(in crate::scene_view) struct AudioPanel {
    stream: Option<OutputStream>,
    bgm: Option<Playing>,
    effects: Vec<Playing>,
    pending: Vec<Pending>,
    cache: AudioCache,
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
            cache: AudioCache::default(),
            allow_hca: false,
            bgm_volume: 25,
            se_volume: 35,
            message: String::new(),
        }
    }
}

impl AudioPanel {
    pub(in crate::scene_view) fn audition(&mut self, ui: &mut egui::Ui, root: &Path, path: &str) {
        self.poll(ui);
        if ui
            .checkbox(&mut self.allow_hca, "外部デコーダーでのHCA試聴を許可")
            .changed()
            && !self.allow_hca
        {
            self.stop();
        }
        let preparing = !self.pending.is_empty();
        let playing = !self.effects.is_empty();
        ui.horizontal(|ui| {
            if ui
                .add_enabled(self.allow_hca && !preparing, egui::Button::new("試聴"))
                .clicked()
            {
                self.stop();
                self.request(root, path, false);
            }
            if ui
                .add_enabled(preparing || playing, egui::Button::new("停止"))
                .clicked()
            {
                self.stop();
            }
        });
        if !self.pending.is_empty() {
            ui.label("音声を準備中…");
        } else if !self.effects.is_empty() {
            ui.label("試聴中");
        } else if self.message.starts_with("Audio playback failed:") {
            ui.label(format!("試聴に失敗しました。{}", self.message));
        }
    }

    pub(in crate::scene_view) fn stop(&mut self) {
        self.pending.clear();
        self.bgm = None;
        self.effects.clear();
        self.stream = None;
        self.message.clear();
    }

    pub(in crate::scene_view) fn begin_scene(&mut self) {
        self.pending.clear();
        self.effects.clear();
    }

    fn request(&mut self, root: &Path, path: &str, bgm: bool) {
        if path.to_ascii_lowercase().ends_with(".hca") && !self.allow_hca {
            self.message = "Allow the external HCA decoder before playback.".into();
            return;
        }
        self.effects.retain(|effect| !effect.sink.empty());
        if bgm {
            if self
                .pending
                .iter()
                .any(|request| request.bgm && request.path == path)
            {
                return;
            }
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
        let file = format!("assets/{path}");
        let revision = match audio_revision(root, &file, self.allow_hca) {
            Ok(revision) => revision,
            Err(error) => {
                self.message = format!("Audio playback failed: {path}: {error}");
                return;
            }
        };
        match self.cache.get(&revision) {
            Ok(Some(audio)) => {
                self.play_prepared(path.to_owned(), bgm, audio);
                return;
            }
            Ok(None) => {}
            Err(error) => {
                self.message = format!("Audio playback failed: {path}: {error}");
                return;
            }
        }
        let allow_hca = self.allow_hca;
        let root = root.to_owned();
        let request = json!({"operation":"audio", "root":root, "path":file, "allow_hca":allow_hca, "known_sha256":""});
        let (sender, result) = mpsc::channel();
        std::thread::spawn(move || {
            let prepared = (|| {
                let (meta, bytes) = tools_platform::invoke(&request, std::io::empty())
                    .map_err(|error| error.to_string())?;
                let current =
                    audio_revision(&root, &file, allow_hca).map_err(|error| error.to_string())?;
                if !revision
                    .matches(&current)
                    .map_err(|error| error.to_string())?
                {
                    return Err("Audio source changed during preparation".into());
                }
                let audio = PreparedAudio {
                    hash: meta["sha256"]
                        .as_str()
                        .ok_or("Missing audio hash")?
                        .to_owned(),
                    bytes: bytes.into(),
                };
                Ok((current, audio))
            })();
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
        bytes: std::sync::Arc<[u8]>,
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

    fn play_prepared(&mut self, path: String, bgm: bool, audio: PreparedAudio) {
        self.message = match self.start(path.clone(), bgm, audio.hash, audio.bytes) {
            Ok(()) => "Playing audio".into(),
            Err(error) => format!("Audio playback failed: {path}: {error}"),
        };
    }

    pub(in crate::scene_view) fn clear_cache(&mut self) {
        self.pending.clear();
        self.cache = AudioCache::default();
    }

    pub(in crate::scene_view) fn poll(&mut self, ui: &egui::Ui) {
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
            match result {
                Ok((revision, audio)) => {
                    self.cache.insert(revision, audio.clone());
                    self.play_prepared(request.path, request.bgm, audio);
                }
                Err(error) => {
                    self.message = format!("Audio playback failed: {}: {error}", request.path)
                }
            }
        }
        if !self.pending.is_empty() || !self.effects.is_empty() {
            ui.ctx().request_repaint_after(Duration::from_millis(50));
        }
    }

    pub(in crate::scene_view) fn show(
        &mut self,
        ui: &mut egui::Ui,
        root: &Path,
        layout: &SceneLayout<'_, Value>,
    ) {
        self.poll(ui);
        egui::CollapsingHeader::new("音声再生")
            .default_open(true)
            .show(ui, |ui| {
                if ui
                    .checkbox(&mut self.allow_hca, "外部デコーダーでのHCA試聴を許可")
                    .changed()
                    && !self.allow_hca
                {
                    self.stop();
                }
                for (label, volume) in [
                    ("BGM音量", &mut self.bgm_volume),
                    ("SE音量", &mut self.se_volume),
                ] {
                    ui.horizontal(|ui| {
                        ui.add(egui::Slider::new(volume, 0..=100).show_value(false));
                        crate::widgets::numeric_input::drag(ui, volume, |field| {
                            field.range(0..=100)
                        });
                        ui.label(label);
                    });
                }
                let (bindings, errors) = AudioBindings::inspect_authoring_layout(layout);
                for error in errors {
                    ui.label(format!("{error:?}"));
                }
                for reference in layout.nodes.keys() {
                    let (kind, name) = reference.parts();
                    let registration = match kind {
                        Kind::Bgm => bindings.bgm(name),
                        Kind::Se => bindings.effect(name),
                        _ => continue,
                    };
                    if let Some(registration) = registration
                        && ui
                            .add_enabled(
                                self.allow_hca || !registration.path.is_one_of(&["hca"]),
                                egui::Button::new(format!("{name} を再生")),
                            )
                            .on_disabled_hover_text(
                                "HCAを試聴するには外部デコーダーの使用を許可してください。",
                            )
                            .clicked()
                    {
                        self.request(root, registration.path.relative(), kind == Kind::Bgm);
                    }
                }
                ui.horizontal(|ui| {
                    if ui
                        .add_enabled(
                            self.bgm.is_some() || self.pending.iter().any(|request| request.bgm),
                            egui::Button::new("BGMを停止"),
                        )
                        .clicked()
                    {
                        self.bgm = None;
                        self.pending.retain(|request| !request.bgm);
                    }
                    if ui
                        .add_enabled(
                            !self.effects.is_empty()
                                || self.pending.iter().any(|request| !request.bgm),
                            egui::Button::new("SEを停止"),
                        )
                        .clicked()
                    {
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

    pub(in crate::scene_view) fn automatic_bgm(
        &mut self,
        root: &Path,
        layout: &SceneLayout<'_, Value>,
    ) {
        let (bindings, _) = AudioBindings::inspect_authoring_layout(layout);
        if let Ok(AudioSelection::Play(track)) = bindings.select_bgm(BgmSelection::Automatic) {
            self.request(root, track.path.relative(), true);
        }
    }

    pub(in crate::scene_view) fn effect(
        &mut self,
        root: &Path,
        layout: &SceneLayout<'_, Value>,
        reference: &AssetRef,
    ) {
        if let Some(node) = layout.nodes.get(reference) {
            self.effect_record(root, layout, node.data);
        }
    }

    pub(in crate::scene_view) fn effect_record(
        &mut self,
        root: &Path,
        layout: &SceneLayout<'_, Value>,
        record: &Value,
    ) {
        let (bindings, _) = AudioBindings::inspect_authoring_layout(layout);
        match bindings.attached_effect(record) {
            Ok(Some(track)) => self.request(root, track.path.relative(), false),
            Ok(None) => {}
            Err(error) => self.message = format!("Invalid sound effect: {error:?}"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;

    fn wave() -> Vec<u8> {
        let rate = 16_000u32;
        let samples = rate / 4;
        let size = samples * 2;
        let mut bytes = b"RIFF".to_vec();
        bytes.extend_from_slice(&(36 + size).to_le_bytes());
        bytes.extend_from_slice(b"WAVEfmt ");
        bytes.extend_from_slice(&16u32.to_le_bytes());
        bytes.extend_from_slice(&1u16.to_le_bytes());
        bytes.extend_from_slice(&1u16.to_le_bytes());
        bytes.extend_from_slice(&rate.to_le_bytes());
        bytes.extend_from_slice(&(rate * 2).to_le_bytes());
        bytes.extend_from_slice(&2u16.to_le_bytes());
        bytes.extend_from_slice(&16u16.to_le_bytes());
        bytes.extend_from_slice(b"data");
        bytes.extend_from_slice(&size.to_le_bytes());
        for sample in 0..samples {
            // A 440 Hz sine at 16 kHz, scaled to a quiet 16-bit PCM amplitude.
            let phase = std::f32::consts::TAU * 440.0 * sample as f32 / rate as f32;
            bytes.extend_from_slice(&((phase.sin() * 2000.0) as i16).to_le_bytes());
        }
        bytes
    }

    #[test]
    fn registered_audio_reads_from_assets_directory() {
        let root =
            std::env::temp_dir().join(format!("tools-audio-registration-{}", std::process::id()));
        std::fs::create_dir_all(root.join("assets/audio")).unwrap();
        let bytes = wave();
        std::fs::write(root.join("assets/audio/test.wav"), &bytes).unwrap();
        let mut panel = AudioPanel::default();
        panel.request(&root, "audio/test.wav", true);
        let (revision, audio) = panel
            .pending
            .pop()
            .unwrap()
            .result
            .recv_timeout(Duration::from_secs(5))
            .unwrap()
            .unwrap();
        assert_eq!(audio.hash, tools_platform::read::digest(&bytes));
        assert_eq!(audio.bytes.as_ref(), bytes.as_slice());
        panel.cache.insert(revision, audio.clone());
        let revision = audio_revision(&root, "assets/audio/test.wav", false).unwrap();
        let cached = panel.cache.get(&revision).unwrap().unwrap();
        assert!(std::sync::Arc::ptr_eq(&cached.bytes, &audio.bytes));
        panel.begin_scene();
        panel.stop();
        assert!(panel.cache.get(&revision).unwrap().is_some());

        let mut changed = bytes.clone();
        changed.push(0);
        std::fs::write(root.join("assets/audio/test.wav"), changed).unwrap();
        let current = audio_revision(&root, "assets/audio/test.wav", false).unwrap();
        assert!(
            panel.cache.get(&current).unwrap().is_none(),
            "changed files invalidate cached audio"
        );
        panel.cache.insert(current, audio);
        panel.clear_cache();
        let current = audio_revision(&root, "assets/audio/test.wav", false).unwrap();
        assert!(panel.cache.get(&current).unwrap().is_none());
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    #[ignore = "requires native audio output device"]
    fn native_audio_output_loops_music_and_finishes_effect() {
        let root =
            std::env::temp_dir().join(format!("tools-audio-playback-{}", std::process::id()));
        std::fs::create_dir_all(root.join("assets/audio")).unwrap();
        std::fs::write(root.join("assets/audio/music.wav"), wave()).unwrap();
        std::fs::write(root.join("assets/audio/effect.wav"), wave()).unwrap();
        let mut player = AudioPanel::default();
        player.request(&root, "audio/music.wav", true);
        player.request(&root, "audio/effect.wav", false);
        let context = egui::Context::default();
        let deadline = Instant::now() + Duration::from_secs(5);
        while !player.pending.is_empty() && Instant::now() < deadline {
            let _ = context.run(egui::RawInput::default(), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| player.poll(ui));
            });
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(
            player.pending.is_empty(),
            "audio preparation did not complete"
        );
        assert!(
            player.bgm.is_some() && player.effects.len() == 1,
            "{}",
            player.message
        );
        while !player.effects[0].sink.empty() && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(player.effects[0].sink.empty(), "SE did not complete");
        let music = &player.bgm.as_ref().unwrap().sink;
        assert!(!music.empty(), "BGM did not loop");
        assert!(music.get_pos() > Duration::ZERO, "BGM did not advance");
        player.begin_scene();
        let position = player.bgm.as_ref().unwrap().sink.get_pos();
        player.request(&root, "audio/music.wav", true);
        assert!(
            player.pending.is_empty(),
            "cached BGM starts without a loader"
        );
        assert!(
            player.bgm.as_ref().unwrap().sink.get_pos() >= position,
            "same BGM keeps playing"
        );
        player.request(&root, "audio/effect.wav", false);
        assert!(
            player.pending.is_empty(),
            "cached SE starts without a loader"
        );
        assert_eq!(player.effects.len(), 1);
        player.stop();
        assert!(player.bgm.is_none() && player.effects.is_empty() && player.stream.is_none());
        player.request(&root, "audio/music.wav", true);
        assert!(
            player.pending.is_empty() && player.bgm.is_some(),
            "cache survives stopping playback"
        );
        player.stop();
        std::fs::remove_dir_all(root).unwrap();
    }
}
