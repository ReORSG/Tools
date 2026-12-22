use crate::scene_view::{Value, scene};
use scene_logic::{
    asset::PathUse, document::WindowBinding, uv::TextureSize, window::MAX_BASE_SIDE,
};
use std::path::Path;
use tools_core::{
    editor_resize::{ResizeAxes, resize_size},
    editor_transform::TransformDrag,
};

pub(super) struct WindowResize {
    size: [u32; 2],
    textures: Option<Vec<TextureSize>>,
}

impl WindowResize {
    pub(super) fn new(root: &Path, record: &Value, resources_ready: bool) -> Result<Self, String> {
        let binding = binding(record)?;
        // Resolve source dimensions only at the start of the drag. Missing-material placeholders
        // retain structural editing; available materials also validate their actual crop dimensions.
        let textures = if resources_ready {
            let sizes = binding
                .image_parts()
                .into_iter()
                .map(|source| {
                    let (pixels, _) = scene::image(root, source)?;
                    TextureSize::new(pixels.size[0], pixels.size[1])
                        .ok_or_else(|| "Invalid window texture".into())
                })
                .collect::<Result<Vec<_>, String>>()?;
            binding
                .layers(&sizes, scene::LIMITS)
                .map_err(|error| format!("{error:?}"))?;
            Some(sizes)
        } else {
            None
        };
        Ok(Self {
            size: binding.window.size,
            textures,
        })
    }

    pub(super) fn resize(
        &self,
        record: &Value,
        drag: TransformDrag,
        pointer: [f64; 2],
        axes: ResizeAxes,
        uniform: bool,
    ) -> Result<Option<Value>, String> {
        let Some([width, height]) =
            resize_size(drag, pointer, self.size, axes, uniform, MAX_BASE_SIDE)
        else {
            return Ok(None);
        };
        if record["size"]["width"] == width && record["size"]["height"] == height {
            return Ok(None);
        }
        let mut next = record.clone();
        next["size"]["width"] = width.into();
        next["size"]["height"] = height.into();
        let binding = binding(&next)?;
        if let Some(sizes) = &self.textures {
            binding
                .layers(sizes, scene::LIMITS)
                .map_err(|error| format!("{error:?}"))?;
        }
        Ok(Some(next))
    }
}

fn binding(record: &Value) -> Result<WindowBinding<'_>, String> {
    WindowBinding::parse(record, PathUse::Runtime, scene::LIMITS)
        .map_err(|error| format!("{error:?}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn resize_preserves_scale_and_fixed_slice_widths() {
        let record = json!({"file":"./assets/panel.png","px":0,"py":0,"sx":2,"sy":1.5,"rotate":0,
            "size":{"width":100,"height":60},"slice":{"left":10,"right":10,"top":5,"bottom":5},"fill":"repeat","alpha":"source"});
        let resize = WindowResize {
            size: [100, 60],
            textures: Some(vec![TextureSize::new(40, 30).unwrap()]),
        };
        let drag = TransformDrag::new([0.0; 2], [2.0, 1.5], 0.0, [100.0, 45.0]).unwrap();
        let updated = resize
            .resize(&record, drag, [150.0, 90.0], ResizeAxes::Horizontal, false)
            .unwrap()
            .unwrap();
        assert_eq!(updated["size"], json!({"width":150,"height":60}));
        assert_eq!(updated["sx"], record["sx"]);
        assert_eq!(updated["sy"], record["sy"]);
        assert_eq!(updated["slice"], record["slice"]);
        let updated = resize
            .resize(&record, drag, [150.0, 90.0], ResizeAxes::Vertical, false)
            .unwrap()
            .unwrap();
        assert_eq!(updated["size"], json!({"width":100,"height":120}));
        assert!(
            resize
                .resize(&record, drag, [10.0, 45.0], ResizeAxes::Horizontal, false)
                .is_err()
        );
    }

    #[test]
    fn independent_slice_resize_checks_real_end_dimensions() {
        let record = json!({"px":0,"py":0,"sx":1,"sy":1,"rotate":0,"size":{"width":100,"height":32},
            "slice_mode":"horizontal","slice_source_mode":"separate","slice_sources":{"left":{"file":"./assets/left.png"},"center":{"file":"./assets/center.png"},"right":{"file":"./assets/right.png"}},"fill":"repeat","alpha":"source"});
        let resize = WindowResize {
            size: [100, 32],
            textures: Some(vec![
                TextureSize::new(12, 16).unwrap(),
                TextureSize::new(8, 16).unwrap(),
                TextureSize::new(18, 16).unwrap(),
            ]),
        };
        let drag = TransformDrag::new([0.0; 2], [1.0; 2], 0.0, [50.0, 0.0]).unwrap();
        assert!(
            resize
                .resize(&record, drag, [15.0, 20.0], ResizeAxes::Horizontal, false)
                .is_err()
        );
        let updated = resize
            .resize(&record, drag, [20.0, 20.0], ResizeAxes::Horizontal, false)
            .unwrap()
            .unwrap();
        assert_eq!(updated["size"], json!({"width":40,"height":32}));
        assert_eq!(updated["slice_sources"], record["slice_sources"]);
    }
}
