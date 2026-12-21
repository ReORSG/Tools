use super::*;

pub(in crate::scene_view) struct DrawBatch {
    pub dim_below: bool,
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
            if batch.dim_below {
                painter.rect_filled(rect, 0.0, egui::Color32::from_black_alpha(153));
            }
            crate::gpu_canvas::draw_meshes(
                painter,
                rect,
                surface,
                batch.plans.iter().map(|(_, plan)| plan),
                &batch.textures,
            )?;
        }
        return Ok(());
    }
    // Texture IDs belong to each Scene instance. Rebind the used IDs into a
    // single draw list so custom blending samples all lower layers.
    let mut plans = Vec::new();
    let mut pixels = BTreeMap::new();
    for batch in batches {
        if batch.dim_below {
            let id = u32::try_from(pixels.len()).map_err(|_| "Overlay texture ID overflow")?;
            static DIM_PIXEL: std::sync::OnceLock<scene::Pixels> = std::sync::OnceLock::new();
            pixels.insert(
                id,
                DIM_PIXEL
                    .get_or_init(|| scene::Pixels::new([1, 1], vec![255, 255, 255, 255]))
                    .clone(),
            );
            plans.push((
                AssetRef::parse("background.main").expect("fixed asset reference"),
                dim_plan(surface, id),
            ));
        }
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

fn dim_plan(surface: Surface, texture: u32) -> scene_logic::drawing::DrawPlan {
    use scene_logic::drawing::{DrawPlan, Quad};
    DrawPlan {
        scissor: [
            0.0,
            0.0,
            f64::from(surface.framebuffer[0]),
            f64::from(surface.framebuffer[1]),
        ],
        quads: vec![Quad {
            texture,
            vertices: [
                [-1., 1., 0., 0.],
                [-1., -1., 0., 1.],
                [1., -1., 1., 1.],
                [-1., 1., 0., 0.],
                [1., -1., 1., 1.],
                [1., 1., 1., 0.],
            ],
            uv: scene_logic::uv::UvRect::FULL,
            tiled: false,
            tint: [0., 0., 0., 0.60],
            blend: scene_logic::animation::DEFAULT_BLEND,
        }],
    }
}
