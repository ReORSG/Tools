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
