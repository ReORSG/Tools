use crate::motion::animation;

// Match the Scene files accepted by server/storage.py.
const SCENE_FILE_LIMIT: usize = 32 * 1024 * 1024;

pub(super) fn limit(operation: Option<&str>) -> usize {
    if matches!(
        operation,
        Some(
            "read-exportjson"
                | "read-exportjson-kind"
                | "read-exportjson-references"
                | "read-classified-exportjson"
        )
    ) {
        animation::EXPORT_JSON_LIMIT
    } else if operation == Some("read-runtime-exportjson-references") {
        animation::EXPORT_JSON_LIMIT + 1 + scene_logic::json::MAX_JSON_BYTES
    } else if matches!(
        operation,
        Some("read-motion-exportjson" | "animation-movement-layouts")
    ) {
        animation::MOTION_EXPORT_LIMIT
    } else if matches!(operation, Some("scene-load-results")) {
        SCENE_FILE_LIMIT + 1 + scene_logic::json::MAX_JSON_BYTES
    } else if matches!(
        operation,
        Some(
            "preview-scene-document"
                | "generated-document-references"
                | "validate-scene-output-fields"
                | "scene-text-labels"
                | "quest-scene-buttons"
                | "draft-show-links"
        )
    ) {
        SCENE_FILE_LIMIT
    } else if operation == Some("classify-buttons") {
        64 * 1024 * 1024
    } else if operation == Some("validate-quest-routes") {
        // A saved route key may occur once in the rows and twice in the ambiguous button list.
        32 * 1024 * 1024
    } else {
        scene_logic::json::MAX_JSON_BYTES
    }
}
