use crate::scene_view::{AssetRef, BTreeMap, Document, SceneDocument, SceneEditor, Viewport, egui};
use scene_logic::{
    document::{PreparedDocument, SceneFrame, TransitionRequest},
    input::{Context, Hit, Target},
    visibility::Visibility,
};

pub(in crate::scene_view) struct PreviewHit {
    hits: Vec<Hit<AssetRef>>,
    fallback: Option<Target<AssetRef>>,
}
impl PreviewHit {
    pub(in crate::scene_view) fn at(
        point: Option<egui::Pos2>,
        response: &egui::Response,
        scene: &SceneDocument,
        frame: &SceneFrame<'_>,
        view: Viewport,
    ) -> Self {
        let hits = point
            .filter(|point| response.rect.contains(*point))
            .map(|point| {
                let local = point - response.rect.min;
                frame
                    .hits(view, [f64::from(local.x), f64::from(local.y)])
                    .into_iter()
                    .map(|hit| Hit {
                        target: match hit.target {
                            Target::Button(a) => Target::Button(a.clone()),
                            Target::Toggle(a) => Target::Toggle(a.clone()),
                            Target::Background(a) => Target::Background(a.clone()),
                        },
                        enabled: hit.enabled,
                    })
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        let background = point.and_then(|point| {
            let local = point - response.rect.min;
            let position = [f64::from(local.x), f64::from(local.y)];
            let within = (0..2).all(|axis| {
                (view.origin[axis]..view.origin[axis] + view.size[axis]).contains(&position[axis])
            });
            let reference = AssetRef::parse("background.main")?;
            (within
                && scene
                    .assets
                    .background
                    .get("main")
                    .is_some_and(|record| record.get("button").is_some()))
            .then_some(reference)
        });
        let background_target = background.map(Target::Background);

        Self {
            hits,
            fallback: background_target,
        }
    }

    pub(in crate::scene_view) fn press(
        &self,
        pointer: &mut scene_logic::input::Input<AssetRef>,
        context: Context,
    ) {
        let background = match &self.fallback {
            Some(Target::Background(reference)) => Some(reference.clone()),
            _ => None,
        };
        pointer.press(
            context,
            0,
            &self.hits,
            background,
            scene_logic::input::HitSelection::Frontmost,
        );
    }
    pub(in crate::scene_view) fn top(&self) -> Option<&Target<AssetRef>> {
        if self.hits.is_empty() {
            return self.fallback.as_ref();
        }
        self.hits
            .iter()
            .rev()
            .find(|hit| hit.enabled)
            .map(|hit| &hit.target)
    }
}

pub(in crate::scene_view) struct ButtonActivation<'a> {
    pub next: Option<TransitionRequest<'a>>,
    pub overlays: Vec<super::overlays::OverlayAction>,
}

pub(in crate::scene_view) fn activate_button<'a>(
    prepared: &'a PreparedDocument<'a>,
    context: Context,
    reference: &'a AssetRef,
    visibility: &Visibility<'_>,
    condition: &str,
    preview_groups: &mut BTreeMap<String, bool>,
) -> Result<ButtonActivation<'a>, String> {
    let actions = prepared
        .bind_actions(std::iter::empty(), &BTreeMap::new())
        .map_err(|e| format!("{e:?}"))?;
    let release = scene_logic::input::Release {
        press: scene_logic::input::Press {
            pointer: 0,
            target: scene_logic::input::Target::Button(reference),
            context,
        },
        activate: true,
    };
    if let Some(scene_logic::document::ControlIntent::Button(intent)) =
        actions.intent(release).map_err(|e| format!("{e:?}"))?
    {
        let mut overrides = preview_groups
            .iter()
            .map(|(name, visible)| (name.as_str(), *visible))
            .collect();
        intent
            .apply_scroll(&visibility.groups, &mut overrides)
            .map_err(|e| format!("{e:?}"))?;
        *preview_groups = overrides
            .into_iter()
            .map(|(name, visible)| (name.to_owned(), visible))
            .collect();

        let next = intent
            .next_request(scene_logic::document::ActionOutcome::NoAction, |key| {
                Some(key == condition)
            })
            .map_err(|e| format!("{e:?}"))?;
        return Ok(ButtonActivation {
            next,
            overlays: intent
                .overlay_commands
                .into_iter()
                .map(Into::into)
                .collect(),
        });
    }
    Ok(ButtonActivation {
        next: None,
        overlays: Vec::new(),
    })
}
impl SceneEditor {
    pub(in crate::scene_view) fn advance_cycle(
        &mut self,
        ui: &egui::Ui,
        document: &Document,
        scene: &SceneDocument,
        prepared: &PreparedDocument<'_>,
        reference: &AssetRef,
    ) -> Result<String, String> {
        let data = prepared
            .layout
            .nodes
            .get(reference)
            .ok_or("循環ボタンがありません。")?
            .data;
        let states =
            scene_logic::document::cycle_states(data, scene_logic::asset::PathUse::Runtime)
                .map_err(|error| format!("循環ボタン: {error:?}"))?;
        let current = self
            .preview_cycles
            .get(reference.as_str())
            .and_then(|name| states.iter().position(|state| state.name == name))
            .unwrap_or(0);
        // The next state is (current index + 1) modulo the number of states.
        let next = states[(current + 1) % states.len()];
        let (pixels, uv) = super::super::scene::image(document.root(), next.image)?;
        let size = scene_logic::uv::TextureSize::new(pixels.size[0], pixels.size[1])
            .ok_or("循環ボタンの画像サイズが不正です。")?;
        uv.pixels(size).ok_or("循環ボタンの画像範囲が不正です。")?;
        let mut choices = self.preview_cycles.clone();
        choices.insert(reference.as_str().to_owned(), next.name.to_owned());
        let graph = scene
            .visibility_graph_with_cycles(&prepared.layout, &choices)
            .map_err(|error| format!("循環ボタン: {error:?}"))?;
        let on = self.preview_on.iter().map(String::as_str).collect();
        let overrides = self
            .preview_groups
            .iter()
            .map(|(key, value)| (key.as_str(), *value))
            .collect();
        let next_visible = graph.visibility(&on, &overrides);
        for (asset, node) in &prepared.layout.nodes {
            if node.loading.critical
                && next_visible.nodes.contains(asset.as_str())
                && (self
                    .visuals
                    .assets
                    .get(asset)
                    .is_some_and(|ready| ready.failed)
                    || (asset.parts().0 == scene_logic::edit::Kind::Animation
                        && !self.visuals.animations.contains_key(asset)))
            {
                return Err(format!(
                    "{}: 切替先の必須素材を準備できません。",
                    asset.as_str()
                ));
            }
        }
        self.preview_cycles = choices;
        self.reload(ui.ctx(), document, scene, BTreeMap::new());
        self.audio
            .effect(document.root(), &prepared.layout, reference);
        ui.ctx().request_repaint();
        Ok(format!("{} → {}", reference.parts().1, next.name))
    }

    pub(in crate::scene_view) fn activate_background(
        &mut self,
        ui: &egui::Ui,
        document: &Document,
        prepared: &PreparedDocument<'_>,
        reference: &AssetRef,
    ) -> Result<(), String> {
        let button = &prepared.layout.nodes[reference].data["button"];
        self.audio
            .effect_record(document.root(), &prepared.layout, button);
        if let Some(transition) = button.get("transition") {
            let binding = scene_logic::document::TransitionBinding::parse(transition)
                .map_err(|error| format!("{error:?}"))?;
            if binding.as_transition().is_back() {
                self.queue_back(ui, document);
                return Ok(());
            }
            if let Some(name) = binding
                .as_transition()
                .resolve(|condition| Some(condition == self.preview_condition))
                .map_err(|error| format!("{error:?}"))?
            {
                self.queue_transition(ui, document, name);
            }
        }
        Ok(())
    }
    pub(in crate::scene_view) fn queue_transition(
        &mut self,
        ui: &egui::Ui,
        document: &Document,
        next: scene_logic::transition::SceneName<'_>,
    ) {
        self.pending_back = false;
        self.pending_scene = Some(Self::request_scene(
            ui.ctx(),
            document.root(),
            next,
            Self::texture_pool(&self.visuals.assets),
        ));
        ui.ctx().request_repaint();
    }

    pub(in crate::scene_view) fn queue_back(&mut self, ui: &egui::Ui, document: &Document) {
        if self.overlay_pass.is_some() {
            self.overlay_back_requested = true;
            return;
        }
        let Some(name) = self
            .scene_history
            .back_destination()
            .map(|name| name.as_str().to_owned())
        else {
            return;
        };
        if let Some(name) = scene_logic::transition::SceneName::new(&name) {
            self.queue_transition(ui, document, name);
            self.pending_back = true;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use scene_logic::edit::Kind;
    #[test]
    fn disabled_visual_blocks_the_background_even_without_an_enabled_hit() {
        let mut hit = PreviewHit {
            hits: vec![],
            fallback: Some(Target::Background(
                AssetRef::parse("background.main").unwrap(),
            )),
        };
        assert!(matches!(hit.top(), Some(Target::Background(_))));
        hit.hits.push(Hit {
            target: Target::Button(AssetRef::new(Kind::Button, "blocked").unwrap()),
            enabled: false,
        });
        assert!(hit.top().is_none());
        hit.hits[0].enabled = true;
        assert!(matches!(hit.top(), Some(Target::Button(_))));
    }
}
