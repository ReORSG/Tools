use super::*;

pub(in crate::scene_view) struct DrawBatch {
    pub plans: Vec<(AssetRef, scene_logic::drawing::DrawPlan)>,
    pub textures: BTreeMap<u32, egui::TextureId>,
    pub pixels: BTreeMap<u32, scene::Pixels>,
}

pub(in crate::scene_view) fn draw_batches(
    painter: &egui::Painter,
    rect: egui::Rect,
    surface: Surface,
    batches: Vec<DrawBatch>,
    composite: &mut crate::gpu_canvas::SceneComposite,
    renderer: &mut Option<tools_platform::gpu::Renderer>,
) -> Result<(), String> {
    let custom_blend = batches
        .iter()
        .flat_map(|batch| &batch.plans)
        .any(|(_, plan)| {
            plan.quads
                .iter()
                .any(|quad| quad.blend != scene_logic::animation::DEFAULT_BLEND)
        });
    if !custom_blend {
        for batch in batches {
            draw_meshes(painter, rect, surface, batch)?;
        }
        return Ok(());
    }
    // Texture IDs belong to each Scene instance. Rebind the used IDs into a
    // single draw list so custom blending samples all lower layers.
    let mut plans = Vec::new();
    let mut pixels = BTreeMap::new();
    for batch in batches {
        let mut ids = BTreeMap::new();
        for (reference, mut plan) in batch.plans {
            for quad in &mut plan.quads {
                let id = match ids.get(&quad.texture) {
                    Some(id) => *id,
                    None => {
                        let id = u32::try_from(pixels.len())
                            .map_err(|_| "Overlay texture ID overflow")?;
                        let image = batch
                            .pixels
                            .get(&quad.texture)
                            .ok_or("Overlay texture unavailable")?;
                        pixels.insert(id, image.clone());
                        ids.insert(quad.texture, id);
                        id
                    }
                };
                quad.texture = id;
            }
            plans.push((reference, plan));
        }
    }
    let plans = plans
        .iter()
        .map(|(reference, plan)| (reference, plan.clone()))
        .collect::<Vec<_>>();
    let pixels = pixels.iter().map(|(id, image)| (*id, image)).collect();
    composite.draw(painter, rect, surface, &plans, &pixels, renderer)
}

fn draw_meshes(
    painter: &egui::Painter,
    rect: egui::Rect,
    surface: Surface,
    batch: DrawBatch,
) -> Result<(), String> {
    let ratio = f64::from(painter.ctx().pixels_per_point());
    for (_, plan) in batch.plans {
        let [x, y, w, h] = plan.scissor;
        let clip = egui::Rect::from_min_size(
            rect.min
                + egui::vec2(
                    (x / ratio) as f32,
                    ((f64::from(surface.framebuffer[1]) - y - h) / ratio) as f32,
                ),
            egui::vec2((w / ratio) as f32, (h / ratio) as f32),
        );
        let painter = painter.with_clip_rect(clip.intersect(rect));
        for quad in plan.quads {
            let texture = batch
                .textures
                .get(&quad.texture)
                .ok_or("Scene texture unavailable")?;
            let mut mesh = egui::Mesh::with_texture(*texture);
            for [x, y, u, v] in quad.vertices {
                // Invert clip projection: x=(x+1)*width/2, y=(1-y)*height/2.
                let pos = rect.min
                    + egui::vec2(
                        ((x + 1.0) * surface.css[0] / 2.0) as f32,
                        ((1.0 - y) * surface.css[1] / 2.0) as f32,
                    );
                mesh.vertices.push(egui::epaint::Vertex {
                    pos,
                    uv: egui::pos2(u as f32, v as f32),
                    color: egui::Color32::from_rgba_unmultiplied(
                        (quad.tint[0] * 255.0).round() as u8,
                        (quad.tint[1] * 255.0).round() as u8,
                        (quad.tint[2] * 255.0).round() as u8,
                        (quad.tint[3] * 255.0).round() as u8,
                    ),
                });
            }
            mesh.indices.extend(0..6);
            painter.add(egui::Shape::mesh(mesh));
        }
    }
    Ok(())
}
