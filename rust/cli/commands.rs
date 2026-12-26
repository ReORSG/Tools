use crate::authoring::{audio, edit, scroll_edit, text, toggle_group};
use crate::documents::{controls, load_plan, scene_index, scene_preview, transition_validation};
use crate::geometry::{button, uv, window};
use crate::motion::{animation, fingerprint, widget};
use crate::presentation::{animation_sheet, isometric};
use crate::resources::{atlas, plist};

pub(super) fn dispatch(
    operation: Option<&str>,
    input: &str,
    limit: usize,
) -> Result<String, String> {
    match operation {
        Some("button-geometry") => button::geometry(input),
        Some("button-state-key") => button::state_key(input),
        Some("button-appearance-issues") => button::appearance_issues(input),
        Some("toggle-appearance-issues") => button::toggle_appearance_issues(input),
        Some("window-geometry") => window::geometry(input),
        Some("window-conversion-defaults") => window::conversion_defaults(input),
        Some("uv-convert") => uv::convert(input),
        Some("classify-buttons") => controls::classify_buttons(input),
        Some("quest-scene-buttons") => controls::quest_scene_buttons(input, limit),
        Some("validate-quest-routes") => controls::validate_routes(input),
        Some("scene-load-checks") => load_plan::diagnostics(input),
        Some("scene-load-results") => load_plan::inspection_results(input, limit),
        Some("validate-scene-ids") => scene_index::validate_ids(input),
        Some("validate-scene-output-fields") => scene_preview::validate_output_fields(input, limit),
        Some("resolve-scene-overlays") => scene_index::resolve_overlays(input),
        Some("validate-transition-bindings") => transition_validation::validate(input),
        Some("isometric-project") => isometric::project(input),
        Some("rename-references") => edit::rename_references(input),
        Some("rename-scene-asset") => edit::rename_scene_asset(input),
        Some("delete-plan") => edit::delete_plan(input),
        Some("delete-scene-assets") => edit::delete_scene_assets(input),
        Some("reorder-roots") => edit::reorder_roots(input),
        Some("insert-root") => edit::insert_root(input),
        Some("plan-show-image") => edit::plan_show_image(input),
        Some("plan-event-layers") => edit::plan_event_layers(input),
        Some("plan-reference-event") => edit::plan_reference_event(input),
        Some("edit-root-loading") => edit::edit_root_loading(input),
        Some("edit-audio-registration") => audio::edit_registration(input),
        Some("insert-exclusive-toggles") => edit::insert_exclusive_toggles(input),
        Some("duplicate-root") => edit::duplicate_root(input),
        Some("paste-roots") => edit::paste_roots(input),
        Some("convert-root") => edit::convert_root(input),
        Some("scroll-event-plan") => scroll_edit::event_plan(input),
        Some("edit-scroll-group") => scroll_edit::edit_group(input),
        Some("scroll-action-issues") => scroll_edit::action_issues(input),
        Some("atlas-restore") => atlas::restore(input),
        Some("atlas-restore-batch") => atlas::restore_batch(input),
        Some("atlas-frame-geometry") => atlas::frame_geometry_batch(input),
        Some("atlas-texture-candidates") => atlas::texture_candidates(input),
        Some("resolve-atlas-texture") => atlas::resolve_texture(input),
        Some("resolve-scene-material-paths") => atlas::resolve_scene_material_paths(input),
        Some("scene-asset-path") => load_plan::scene_asset_path(input),
        Some("scene-asset-path-errors") => load_plan::scene_asset_path_errors(input),
        Some("scene-image-source-errors") => load_plan::scene_image_source_errors(input),
        Some("retain-bgm") => audio::retain_bgm(input),
        Some("select-bgm") => audio::select_registration(input),
        Some("effect-reference-issues") => audio::effect_reference_issues(input),
        Some("pose-cache-preimage") => fingerprint::pose_preimage(input),
        Some("compare-animation-revisions") => fingerprint::animation_revision(input),
        Some("preview-scene-document") => scene_preview::preview_document(input, limit),
        Some("generated-document-references") => {
            scene_preview::generated_document_references(input, limit)
        }
        Some("animation-raster-frames") => animation::raster_frames(input),
        Some("animation-movement-layouts") => animation::movement_layouts(input),
        Some("animation-sheet-plan") => animation_sheet::plan(input),
        Some("ambiguous-animation-sprites") => animation::ambiguous_sprites(input),
        Some("armature-companion-names") => animation::armature_companion_names(input),
        Some("classify-exportjson") => animation::classify_exportjson(input),
        Some("read-exportjson") => {
            animation::read_exportjson(input, animation::ExportJsonOutput::Document)
        }
        Some("read-exportjson-kind") => {
            animation::read_exportjson(input, animation::ExportJsonOutput::Family)
        }
        Some("read-classified-exportjson") => {
            animation::read_exportjson(input, animation::ExportJsonOutput::Classified)
        }
        Some("read-exportjson-references") => animation::exportjson_references(input),
        Some("read-runtime-exportjson-references") => {
            animation::runtime_exportjson_references(input)
        }
        Some("read-motion-exportjson") => animation::motion_exportjson(input),
        Some("resolve-animation-dependencies") => animation::dependencies(input),
        Some("animation-bone-draws") => animation::bone_draws(input),
        Some("particle-texture-path") => plist::particle_texture_path(input),
        Some("animation-sprite-bounds") => animation::sprite_bounds(input),
        Some("animation-widget-matrices") => widget::matrices(input),
        Some("animation-widget-timings") => widget::timings(input),
        Some("text-raster-bounds") => text::raster_bounds(input),
        Some("text-raster-budget") => text::raster_budget(input),
        Some("validate-text-labels") => text::validate_labels(input),
        Some("scene-text-labels") => text::document_labels(input),
        Some("scroll-config-checks") => scroll_edit::config_checks(input),
        Some("scroll-visual-index") => scroll_edit::visual_index(input),
        Some("draft-show-links") => scene_logic::json::parse_value_with_limit(input, limit)
            .and_then(|roots| {
                let roots = roots.as_array().ok_or("Invalid Scene draft roots")?;
                serde_json::to_string(&scene_logic::document::draft_show_links(roots))
                    .map_err(|error| error.to_string())
            }),
        Some("configure-toggle-group") => toggle_group::configure(input),
        Some("set-toggle-initial") => toggle_group::initial(input),
        None | Some(_) => Err("Unknown SceneLogic operation".into()),
    }
}
