use eframe::egui;
use scene_logic::{drawing::Surface, edit::AssetRef};
use std::collections::BTreeMap;
use tools_desktop::scene;
pub(crate) fn render_gpu(
    painter: &egui::Painter,
    rect: egui::Rect,
    surface: Surface,
    plans: &[(&AssetRef, scene_logic::drawing::DrawPlan)],
    pixels: &BTreeMap<u32, &scene::Pixels>,
    renderer: &mut Option<tools_platform::gpu::Renderer>,
    texture: &mut Option<egui::TextureHandle>,
) -> Result<scene::Pixels, String> {
    let digests: BTreeMap<_, _> = pixels
        .iter()
        .map(|(id, pixels)| (*id, pixels.digest()))
        .collect();
    let mut quads = Vec::new();
    for (_, plan) in plans {
        let [x, y, w, h] = plan.scissor.map(|number| number.max(0.0) as u32);
        let scissor = [
            x,
            surface.framebuffer[1].saturating_sub(y).saturating_sub(h),
            w,
            h,
        ];
        for quad in &plan.quads {
            let data = pixels
                .get(&quad.texture)
                .ok_or("Scene GPU texture unavailable")?;
            quads.push(tools_platform::gpu::SceneQuad {
                size: data.size,
                pixels: &data.rgba,
                digest: digests[&quad.texture],
                vertices: quad.vertices,
                tint: quad.tint,
                blend: quad.blend,
                scissor,
            });
        }
    }
    if renderer.is_none() {
        *renderer = Some(tools_platform::gpu::Renderer::new().map_err(|e| e.to_string())?);
    }
    let rgba = renderer
        .as_mut()
        .unwrap()
        .draw_scene(surface.framebuffer, &quads)
        .map_err(|e| e.to_string())?;
    let image =
        egui::ColorImage::from_rgba_unmultiplied(surface.framebuffer.map(|n| n as usize), &rgba);
    if let Some(texture) = texture {
        texture.set(image, egui::TextureOptions::LINEAR);
    } else {
        *texture = Some(painter.ctx().load_texture(
            "scene-composite",
            image,
            egui::TextureOptions::LINEAR,
        ));
    }
    painter.image(
        texture.as_ref().unwrap().id(),
        rect,
        egui::Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1.0, 1.0)),
        egui::Color32::WHITE,
    );
    Ok(scene::Pixels::new(surface.framebuffer, rgba))
}

#[derive(Default)]
pub(crate) struct SceneComposite {
    texture: Option<egui::TextureHandle>,
    surface: Option<Surface>,
    plans: Vec<scene_logic::drawing::DrawPlan>,
    sources: BTreeMap<u32, scene::Pixels>,
}

impl SceneComposite {
    pub(crate) fn draw(
        &mut self,
        painter: &egui::Painter,
        rect: egui::Rect,
        surface: Surface,
        plans: &[(&AssetRef, scene_logic::drawing::DrawPlan)],
        pixels: &BTreeMap<u32, &scene::Pixels>,
        renderer: &mut Option<tools_platform::gpu::Renderer>,
    ) -> Result<(), String> {
        if self.surface == Some(surface)
            && self.plans.iter().eq(plans.iter().map(|(_, plan)| plan))
            && self.sources.len() == pixels.len()
            && pixels.iter().all(|(id, pixels)| {
                self.sources
                    .get(id)
                    .is_some_and(|previous| std::sync::Arc::ptr_eq(&previous.rgba, &pixels.rgba))
            })
            && let Some(texture) = &self.texture
        {
            painter.image(
                texture.id(),
                rect,
                egui::Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1.0, 1.0)),
                egui::Color32::WHITE,
            );
            return Ok(());
        }
        render_gpu(
            painter,
            rect,
            surface,
            plans,
            pixels,
            renderer,
            &mut self.texture,
        )?;
        self.surface = Some(surface);
        self.plans = plans.iter().map(|(_, plan)| plan.clone()).collect();
        self.sources = pixels
            .iter()
            .map(|(id, pixels)| (*id, (*pixels).clone()))
            .collect();
        Ok(())
    }
}
