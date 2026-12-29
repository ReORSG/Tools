use super::*;
use serde_json::json;
use std::fs;

fn animation_root(label: &str) -> PathBuf {
    let root = std::env::temp_dir().join(format!("tools-animation-{label}-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    fs::create_dir_all(root.join("assets/animation")).unwrap();
    root
}

#[test]
fn identical_animation_textures_share_pixels_and_gpu_handles() {
    let ctx = egui::Context::default();
    let mut next = 0;
    let mut upload_pixel = |name| {
        upload(
            &ctx,
            name,
            scene::Pixels::new([1, 1], vec![10, 20, 30, 255]),
            &mut next,
        )
        .unwrap()
    };
    let first = upload_pixel("first");
    let second = upload_pixel("second");
    assert_ne!(first.id, second.id);
    assert_eq!(first.handle.id(), second.handle.id());
    assert!(Arc::ptr_eq(&first.pixels.rgba, &second.pixels.rgba));
    let weak = Arc::downgrade(&first.shared);
    drop(first);
    assert!(weak.upgrade().is_some());
    drop(second);
    assert!(weak.upgrade().is_none());
}

#[test]
fn widget_labels_render_and_reuse_raster_texture() {
    let root = animation_root("widget-label");
    let folder = root.join("assets/animation");
    fs::write(
        folder.join("label.ExportJson"),
        json!({
            "widgetTree":{"classname":"Panel","options":{"width":100,"height":80},
                "children":[{"classname":"Label","options":{"name":"caption","width":60,
                    "height":20,"text":"Loading","fontSize":16}}]},
            "animation":{"actionlist":[{"name":"action","actionnodelist":[
                {"name":"caption","actionframelist":[{"frameid":0},{"frameid":60,"positionx":10}]}
            ]}]}
        })
        .to_string(),
    )
    .unwrap();
    let mut animation = Animation::load(
        &root,
        &json!({"file":"./assets/animation/label.ExportJson","key":"action"}),
    )
    .unwrap();
    let ctx = egui::Context::default();
    let mut next = 0;
    let _ = ctx.run(egui::RawInput::default(), |ctx| {
        let (first, _) = animation.pose(&root, ctx, 0., &mut next).unwrap();
        assert_eq!(first.len(), 1);
        let (texture, pixels) = animation.gpu_pixels().next().unwrap();
        assert!(
            pixels
                .rgba
                .as_chunks::<4>()
                .0
                .iter()
                .any(|pixel| pixel[3] != 0)
        );
        let (later, _) = animation.pose(&root, ctx, 0.5, &mut next).unwrap();
        assert_eq!(later.len(), 1);
        assert_eq!(animation.gpu_pixels().next().unwrap().0, texture);
        assert_eq!(animation.gpu_pixels().count(), 1);
        let (finished, _) = animation.pose(&root, ctx, 2., &mut next).unwrap();
        assert!(animation.finished());
        assert_eq!(finished.len(), 1);
        assert_eq!(
            animation
                .pose(&root, ctx, 1000., &mut next)
                .unwrap()
                .0
                .len(),
            1
        );
        assert_eq!(animation.last_pose.as_ref().unwrap().0, 2.0);
        for key in ["unused-a", "unused-b"] {
            animation.textures.insert(
                key.into(),
                upload(
                    ctx,
                    key,
                    scene::Pixels::new([1, 1], vec![255; 4]),
                    &mut next,
                )
                .unwrap(),
            );
        }
        animation.retain_render_cache(&BTreeSet::from([texture]), 1, 1);
        assert_eq!(animation.textures.len(), 1);
        assert_eq!(animation.gpu_pixels().next().unwrap().0, texture);
    });
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn dynamic_chain_slots_skip_placeholder_pixels_and_render_independent_content() {
    let root = animation_root("dynamic-chain");
    let folder = root.join("assets/animation");
    let (_, png) = tools_platform::invoke(
        &json!({"root":root,"operation":"image_encode","dimensions":[4,4]}),
        &[255u8; 64][..],
    )
    .unwrap();
    fs::write(folder.join("chain0.png"), png).unwrap();
    fs::write(
        folder.join("chain0.plist"),
        r#"<plist><dict><key>frames</key><dict>
        <key>name_00.png</key><dict><key>frame</key><string>{{0,0},{1,1}}</string>
        <key>sourceColorRect</key><string>{{-2,-2},{1,1}}</string></dict>
        <key>normal.png</key><dict><key>frame</key><string>{{0,0},{4,4}}</string></dict>
        </dict></dict></plist>"#,
    )
    .unwrap();
    let export = json!({
        "config_file_path":["chain0.plist"],
        "config_png_path":["chain0.png"],
        "armature_data":[{"name":"test","bone_data":[
            {"name":"name00","display_data":[{"name":"name_00.png"}]},
            {"name":"name01","x":30,"display_data":[{"name":"name_00.png"}]},
            {"name":"background","display_data":[{"name":"normal.png"}]}
        ]}],
        "animation_data":[{"name":"test","mov_data":[{"name":"go","dr":60,"mov_bone_data":[
            {"name":"name00","frame_data":[{"fi":0,"dI":0},{"fi":30,"dI":-1}]}
        ]}]}]
    });
    fs::write(folder.join("chain.ExportJson"), export.to_string()).unwrap();
    let ctx = egui::Context::default();
    let mut animation = Animation::load(
        &root,
        &json!({"file":"./assets/animation/chain.ExportJson","key":"go"}),
    )
    .unwrap();
    assert_eq!(animation.dynamic_slots().count(), 2);
    assert!(scene::atlas_frame_names(&root, "animation/chain0.plist").is_err());
    let mut next = 0;
    assert_eq!(
        animation.pose(&root, &ctx, 0.0, &mut next).unwrap().0.len(),
        1
    );
    animation
        .set_dynamic_content(
            &ctx,
            "name00",
            Some(scene::Pixels::new([2, 1], vec![255; 8])),
            [0.5, 0.5],
            &mut next,
        )
        .unwrap();
    assert_eq!(
        animation.pose(&root, &ctx, 0.0, &mut next).unwrap().0.len(),
        2
    );
    assert_eq!(
        animation
            .pose(&root, &ctx, 0.75, &mut next)
            .unwrap()
            .0
            .len(),
        1
    );
    animation
        .set_dynamic_content(
            &ctx,
            "name01",
            Some(scene::Pixels::new([3, 1], vec![255; 12])),
            [0.5, 0.5],
            &mut next,
        )
        .unwrap();
    assert_eq!(
        animation
            .pose(&root, &ctx, 0.75, &mut next)
            .unwrap()
            .0
            .len(),
        2
    );
    fs::remove_dir_all(root).unwrap();
}

const GRAVITY: u8 = 0;
const RADIUS: u8 = 1;
const UNSUPPORTED: u8 = 2;

fn write_emitter(path: &Path, mode: u8) {
    let radii = if mode == GRAVITY {
        ""
    } else {
        "<key>maxRadius</key><real>20</real><key>minRadius</key><real>4</real>"
    };
    let plist = format!(
        r#"<?xml version="1.0"?><plist version="1.0"><dict>
        <key>emitterType</key><integer>{mode}</integer>{radii}
        <key>maxParticles</key><integer>2</integer>
        <key>particleLifespan</key><real>2</real>
        <key>textureFileName</key><string>textures/hero.png</string>
    </dict></plist>"#
    );
    fs::write(path, plist).unwrap();
}

fn animation_fixture(label: &str) -> (PathBuf, Value) {
    let root = animation_root(label);
    let folder = root.join("assets/animation");
    fs::create_dir_all(folder.join("textures")).unwrap();
    let (_, png) = tools_platform::invoke(
        &json!({"root":root,"operation":"image_encode","dimensions":[64,64]}),
        &[255u8; 64 * 64 * 4][..],
    )
    .unwrap();
    fs::write(folder.join("textures/hero.png"), png).unwrap();
    fs::write(folder.join("hero.plist"), r#"<?xml version="1.0"?><plist version="1.0"><dict>
        <key>frames</key><dict><key>body.png</key><dict><key>frame</key><string>{{0,0},{64,64}}</string></dict></dict>
        <key>metadata</key><dict><key>textureFileName</key><string>hero.png</string></dict>
    </dict></plist>"#).unwrap();
    let export = json!({
        "config_file_path":["spark.plist","spark.plist"],
        "config_png_path":["textures/hero.png"],
        "texture_data":[{"name":"body.png","plistFile":""}],
        "armature_data":[{"name":"hero","bone_data":[{"name":"body","display_data":[
            {"name":"sprites\\BODY.JPG","plist":"hero.plist"},{"name":"spark.plist","plist":"","displayType":2}
        ]}]}],
        "animation_data":[{"name":"hero","mov_data":[{"name":"flash","dr":300,
            "mov_bone_data":[{"name":"body","frame_data":[{"fi":0,"dI":0,"x":1000},{"fi":60,"dI":1}]}]
        }]}]
    });
    (root, export)
}

fn write_animation(root: &Path, name: &str, export: Value) -> Value {
    let file = format!("./assets/animation/{name}.ExportJson");
    fs::write(root.join(&file), export.to_string()).unwrap();
    json!({"file":file, "key":"flash"})
}

#[test]
fn explicit_atlas_switches_from_sprite_to_gravity_particle() {
    let (root, export) = animation_fixture("gravity");
    write_emitter(&root.join("assets/animation/spark.plist"), GRAVITY);
    let asset = write_animation(&root, "hero", export);
    let mut animation = Animation::load(&root, &asset).unwrap();
    assert_eq!(
        animation.frames,
        [("./assets/animation/hero.plist".into(), "body.png".into())]
    );
    let ctx = egui::Context::default();
    let mut next = 0;
    let (sprite, _) = animation.pose(&root, &ctx, 0.0, &mut next).unwrap();
    assert_eq!(sprite.len(), 1);
    let (particle, _) = animation.pose(&root, &ctx, 1.5, &mut next).unwrap();
    assert!(
        !particle.is_empty(),
        "particle display must render after its visible interval starts"
    );
    assert!(animation.emitters.contains_key("animation/spark.plist"));
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn preview_capture_contains_visible_sprite_pixels() {
    let (root, mut viewer_export) = animation_fixture("viewer");
    write_emitter(&root.join("assets/animation/spark.plist"), GRAVITY);
    let ctx = egui::Context::default();
    let mut preview = crate::asset_views::MotionPreview::default();
    viewer_export["texture_data"][0]["width"] = json!(12);
    let asset = write_animation(&root, "viewer", viewer_export);
    let _ = ctx.run(
        egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(900.0, 680.0),
            )),
            ..Default::default()
        },
        |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                preview.show_asset(ui, &root, asset.clone()).unwrap();
            });
        },
    );
    assert!(
        preview
            .capture()
            .as_ref()
            .unwrap()
            .rgba
            .chunks_exact(4)
            .any(|pixel| pixel[3] != 0),
        "preview must contain rendered sprite pixels"
    );
    fs::remove_dir_all(root).unwrap();
}

fn animation_with_background(label: &str, mode: u8) -> (PathBuf, Animation) {
    let (root, mut radius_export) = animation_fixture(label);
    write_emitter(&root.join("assets/animation/radius.plist"), mode);
    radius_export["config_file_path"] = json!(["hero.plist", "radius.plist"]);
    radius_export["armature_data"][0]["bone_data"][0]["display_data"][1] =
        json!({"name":"radius.plist","displayType":2});
    radius_export["armature_data"][0]["bone_data"]
        .as_array_mut()
        .unwrap()
        .push(
            json!({"name":"background","display_data":[{"name":"body.png","plist":"hero.plist"}]}),
        );
    let asset = write_animation(&root, "radius", radius_export);
    let animation = Animation::load(&root, &asset).unwrap();
    (root, animation)
}

#[test]
fn radius_particles_render_alongside_the_background_sprite() {
    let (root, mut radius) = animation_with_background("radius", RADIUS);
    let ctx = egui::Context::default();
    let mut next = 0;
    let (parts, _) = radius.pose(&root, &ctx, 1.5, &mut next).unwrap();
    assert!(
        parts.len() > 1,
        "Radius particles and the sprite must render"
    );
    assert!(radius.emitters.contains_key("animation/radius.plist"));
    assert_eq!(radius.warnings().count(), 0);
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn unsupported_emitter_preserves_the_sprite_and_warns_only_once() {
    let (root, mut radius) = animation_with_background("unsupported", UNSUPPORTED);
    let ctx = egui::Context::default();
    let mut next = 0;
    for time in [1.0, 1.5] {
        let (parts, _) = radius.pose(&root, &ctx, time, &mut next).unwrap();
        assert_eq!(
            parts.len(),
            1,
            "the sprite must render when a particle is unsupported"
        );
    }
    assert!(
        radius
            .unsupported_emitters
            .contains("animation/radius.plist")
    );
    assert_eq!(radius.warnings().count(), 1);
    assert!(
        radius
            .warnings()
            .next()
            .unwrap()
            .contains("UnsupportedMode")
    );
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn empty_atlas_reports_the_failing_path() {
    let root = animation_root("empty-atlas");
    let folder = root.join("assets/animation");
    fs::write(
        folder.join("empty.plist"),
        "<plist><dict><key>frames</key><dict/></dict></plist>",
    )
    .unwrap();
    let error = scene::atlas_frame_names(&root, "animation/empty.plist").unwrap_err();
    assert!(error.contains("assets/animation/empty.plist") && error.contains("MissingFrames"));
    fs::remove_dir_all(root).unwrap();
}
