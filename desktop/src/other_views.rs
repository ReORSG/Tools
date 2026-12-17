mod gacha;
mod motion;
mod motion_actors;
mod motion_presets;
mod motion_preview;
pub(crate) use motion_preview::MotionPreview;
mod quest_routes;
pub use gacha::GachaEditor;
pub use motion::MotionEditor;
pub use quest_routes::RouteEditor;
use serde_json::Value;
use tools_desktop::Document;
fn set_text(doc: &mut Document, value: &Value, status: &mut String) {
    match serde_json::to_string_pretty(value) {
        Ok(text) => {
            doc.text = text;
            status.clear();
        }
        Err(error) => *status = error.to_string(),
    }
}
