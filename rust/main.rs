use std::io::{self, Read, Write};
use std::process::ExitCode;

mod animation;
mod animation_particles;
mod animation_sheet;
mod atlas;
mod audio;
mod audio_policy;
mod button;
mod controls;
mod edit;
mod fingerprint;
mod isometric;
mod load_plan;
mod migration;
mod plist;
mod scene_index;
mod scroll_edit;
mod scroll_policy;
mod text;
mod text_label;
mod toggle_group;
mod transition_validation;
mod uv;
mod widget;
mod window;
mod window_raster;

// Match the Scene files accepted by server/storage.py.
const SCENE_FILE_LIMIT: usize = 32 * 1024 * 1024;

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> io::Result<()> {
    let mut input = String::new();
    let operation = std::env::args().nth(1);
    let plist = match operation.as_deref() {
        Some("decode-binary-plist") => Some(plist::decode_binary(
            io::stdin().lock(),
            plist::ReadMode::Document,
        )),
        Some("read-binary-atlas") => Some(plist::decode_binary(
            io::stdin().lock(),
            plist::ReadMode::Atlas,
        )),
        Some("check-binary-scene-atlas") => Some(plist::decode_binary(
            io::stdin().lock(),
            plist::ReadMode::SceneAtlas,
        )),
        Some("decode-xml-plist") => Some(plist::decode_xml(
            io::stdin().lock(),
            plist::ReadMode::Document,
        )),
        Some("read-xml-atlas") => Some(plist::decode_xml(
            io::stdin().lock(),
            plist::ReadMode::Atlas,
        )),
        Some("check-xml-scene-atlas") => Some(plist::decode_xml(
            io::stdin().lock(),
            plist::ReadMode::SceneAtlas,
        )),
        _ => None,
    };
    if let Some(document) = plist {
        return serde_json::to_writer(io::stdout().lock(), &document?).map_err(io::Error::other);
    }
    let limit = if matches!(
        operation.as_deref(),
        Some(
            "read-exportjson"
                | "read-exportjson-kind"
                | "read-exportjson-references"
                | "read-classified-exportjson"
        )
    ) {
        animation::EXPORT_JSON_LIMIT
    } else if operation.as_deref() == Some("read-runtime-exportjson-references") {
        animation::EXPORT_JSON_LIMIT + 1 + scene_logic::json::MAX_JSON_BYTES
    } else if matches!(
        operation.as_deref(),
        Some("read-motion-exportjson" | "animation-movement-layouts")
    ) {
        animation::MOTION_EXPORT_LIMIT
    } else if matches!(
        operation.as_deref(),
        Some("rewrite-generated-sources" | "scene-load-results")
    ) {
        SCENE_FILE_LIMIT + 1 + scene_logic::json::MAX_JSON_BYTES
    } else if matches!(
        operation.as_deref(),
        None | Some(
            "upgrade-scene"
                | "preview-scene-document"
                | "generated-scene-references"
                | "generated-image-records"
                | "generated-document-references"
                | "scene-text-labels"
                | "quest-scene-buttons"
                | "draft-show-links"
        )
    ) {
        SCENE_FILE_LIMIT
    } else if operation.as_deref() == Some("classify-buttons") {
        64 * 1024 * 1024
    } else if operation.as_deref() == Some("validate-quest-routes") {
        // A saved route key may occur once in the rows and twice in the ambiguous button list.
        32 * 1024 * 1024
    } else {
        scene_logic::json::MAX_JSON_BYTES
    };
    io::stdin()
        .take(limit as u64 + 1)
        .read_to_string(&mut input)?;
    if input.len() > limit {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "SceneLogic input size limit exceeded",
        ));
    }
    let output = match operation.as_deref() {
        Some("button-geometry") => button::geometry(&input),
        Some("button-state-key") => button::state_key(&input),
        Some("button-appearance-issues") => button::appearance_issues(&input),
        Some("toggle-appearance-issues") => button::toggle_appearance_issues(&input),
        Some("window-geometry") => window::geometry(&input),
        Some("window-conversion-defaults") => window::conversion_defaults(&input),
        Some("uv-convert") => uv::convert(&input),
        Some("classify-buttons") => controls::classify_buttons(&input),
        Some("quest-scene-buttons") => controls::quest_scene_buttons(&input, limit),
        Some("validate-quest-routes") => controls::validate_routes(&input),
        Some("scene-load-checks") => load_plan::diagnostics(&input),
        Some("scene-load-results") => load_plan::inspection_results(&input, limit),
        Some("validate-scene-ids") => scene_index::validate_ids(&input),
        Some("resolve-scene-overlays") => scene_index::resolve_overlays(&input),
        Some("validate-transition-bindings") => transition_validation::validate(&input),
        Some("isometric-project") => isometric::project(&input),
        Some("rename-references") => edit::rename_references(&input),
        Some("rename-scene-asset") => edit::rename_scene_asset(&input),
        Some("delete-plan") => edit::delete_plan(&input),
        Some("delete-scene-assets") => edit::delete_scene_assets(&input),
        Some("reorder-roots") => edit::reorder_roots(&input),
        Some("insert-root") => edit::insert_root(&input),
        Some("plan-show-image") => edit::plan_show_image(&input),
        Some("plan-event-layers") => edit::plan_event_layers(&input),
        Some("plan-reference-event") => edit::plan_reference_event(&input),
        Some("edit-root-loading") => edit::edit_root_loading(&input),
        Some("edit-audio-registration") => audio::edit_registration(&input),
        Some("insert-exclusive-toggles") => edit::insert_exclusive_toggles(&input),
        Some("duplicate-root") => edit::duplicate_root(&input),
        Some("paste-roots") => edit::paste_roots(&input),
        Some("convert-root") => edit::convert_root(&input),
        Some("scroll-event-plan") => scroll_edit::event_plan(&input),
        Some("edit-scroll-group") => scroll_edit::edit_group(&input),
        Some("scroll-action-issues") => scroll_edit::action_issues(&input),
        Some("atlas-restore") => atlas::restore(&input),
        Some("atlas-restore-batch") => atlas::restore_batch(&input),
        Some("atlas-frame-geometry") => atlas::frame_geometry_batch(&input),
        Some("atlas-texture-candidates") => atlas::texture_candidates(&input),
        Some("resolve-atlas-texture") => atlas::resolve_texture(&input),
        Some("resolve-scene-material-paths") => atlas::resolve_scene_material_paths(&input),
        Some("scene-asset-path") => load_plan::scene_asset_path(&input),
        Some("scene-asset-path-errors") => load_plan::scene_asset_path_errors(&input),
        Some("scene-image-source-errors") => load_plan::scene_image_source_errors(&input),
        Some("retain-bgm") => audio::retain_bgm(&input),
        Some("select-bgm") => audio::select_registration(&input),
        Some("effect-reference-issues") => audio::effect_reference_issues(&input),
        Some("pose-cache-preimage") => fingerprint::pose_preimage(&input),
        Some("compare-animation-revisions") => fingerprint::animation_revision(&input),
        Some("rewrite-generated-sources") => migration::rewrite_sources(&input, SCENE_FILE_LIMIT),
        Some("preview-scene-document") => migration::preview_document(&input, limit),
        Some("generated-scene-references") => migration::generated_references(&input),
        Some("generated-source-identity") => migration::generated_identity(&input),
        Some("generated-rgba-headers") => migration::generated_rgba_headers(&input),
        Some("generated-image-records") => migration::generated_image_records(&input, limit),
        Some("generated-document-references") => {
            migration::generated_document_references(&input, limit)
        }
        Some("select-generated-source") => migration::select_generated_source(&input),
        Some("select-generated-sources") => migration::select_generated_sources(&input),
        Some("animation-raster-frames") => animation::raster_frames(&input),
        Some("animation-movement-layouts") => animation::movement_layouts(&input),
        Some("animation-sheet-plan") => animation_sheet::plan(&input),
        Some("ambiguous-animation-sprites") => animation::ambiguous_sprites(&input),
        Some("armature-companion-names") => animation::armature_companion_names(&input),
        Some("classify-exportjson") => animation::classify_exportjson(&input),
        Some("read-exportjson") => {
            animation::read_exportjson(&input, animation::ExportJsonOutput::Document)
        }
        Some("read-exportjson-kind") => {
            animation::read_exportjson(&input, animation::ExportJsonOutput::Family)
        }
        Some("read-classified-exportjson") => {
            animation::read_exportjson(&input, animation::ExportJsonOutput::Classified)
        }
        Some("read-exportjson-references") => animation::exportjson_references(&input),
        Some("read-runtime-exportjson-references") => {
            animation::runtime_exportjson_references(&input)
        }
        Some("read-motion-exportjson") => animation::motion_exportjson(&input),
        Some("resolve-animation-dependencies") => animation::dependencies(&input),
        Some("animation-bone-draws") => animation::bone_draws(&input),
        Some("particle-texture-path") => plist::particle_texture_path(&input),
        Some("animation-sprite-bounds") => animation::sprite_bounds(&input),
        Some("animation-widget-matrices") => widget::matrices(&input),
        Some("animation-widget-timings") => widget::timings(&input),
        Some("text-raster-bounds") => text::raster_bounds(&input),
        Some("text-raster-budget") => text::raster_budget(&input),
        Some("validate-text-labels") => text::validate_labels(&input),
        Some("scene-text-labels") => text::document_labels(&input),
        Some("scroll-config-checks") => scroll_edit::config_checks(&input),
        Some("scroll-visual-index") => scroll_edit::visual_index(&input),
        Some("draft-show-links") => scene_logic::json::parse_value_with_limit(&input, limit)
            .and_then(|roots| {
                let roots = roots.as_array().ok_or("Invalid Scene draft roots")?;
                serde_json::to_string(&scene_logic::document::draft_show_links(roots))
                    .map_err(|error| error.to_string())
            }),
        Some("configure-toggle-group") => toggle_group::configure(&input),
        Some("set-toggle-initial") => toggle_group::initial(&input),
        None | Some("upgrade-scene") => {
            scene_logic::migration::upgrade_document_with_limit(&input, limit)
                .map(|(document, _)| document.to_string())
                .map_err(|error| format!("{error:?}"))
        }
        Some(_) => Err("Unknown SceneLogic operation".into()),
    }
    .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
    io::stdout().lock().write_all(output.as_bytes())?;
    Ok(())
}
