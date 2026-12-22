use crate::scene_view::egui;
use tools_core::editor_resize::ResizeAxes;

const HANDLE_RADIUS: f32 = 10.0;
const EDGE_RADIUS: f32 = 5.0;
const ROTATION_DISTANCE: f32 = 55.0;
const EDGES: [(usize, usize); 4] = [(0, 1), (1, 3), (3, 2), (2, 0)];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Handle {
    Corner(usize),
    Edge(usize),
    Rotate,
}

impl Handle {
    pub(super) fn axes(self) -> Option<ResizeAxes> {
        match self {
            Self::Corner(_) => Some(ResizeAxes::Both),
            Self::Edge(0 | 2) => Some(ResizeAxes::Vertical),
            Self::Edge(_) => Some(ResizeAxes::Horizontal),
            Self::Rotate => None,
        }
    }
}

pub(super) struct Geometry {
    corners: [egui::Pos2; 4],
    midpoints: [egui::Pos2; 4],
    rotation: egui::Pos2,
}

impl Geometry {
    pub(super) fn new(corners: [egui::Pos2; 4], center: egui::Pos2, scale: f64) -> Self {
        let midpoints = EDGES.map(|(a, b)| corners[a].lerp(corners[b], 0.5));
        let top = midpoints[2];
        // Rotation handle = top midpoint + outward unit vector × logical distance.
        let rotation = top + (top - center).normalized() * (ROTATION_DISTANCE * scale as f32);
        Self {
            corners,
            midpoints,
            rotation,
        }
    }

    pub(super) fn draw(&self, painter: &egui::Painter) {
        let color = egui::Color32::LIGHT_BLUE;
        let stroke = egui::Stroke::new(1.0, color);
        for (a, b) in EDGES {
            painter.line_segment([self.corners[a], self.corners[b]], stroke);
        }
        for point in self.corners.into_iter().chain(self.midpoints) {
            painter.rect_filled(
                egui::Rect::from_center_size(point, egui::vec2(7.0, 7.0)),
                0.0,
                color,
            );
        }
        painter.line_segment([self.midpoints[2], self.rotation], stroke);
        painter.circle_filled(self.rotation, 4.0, color);
    }

    pub(super) fn hit(&self, point: egui::Pos2) -> Option<Handle> {
        let center_distance = point.distance(self.corners[0].lerp(self.corners[3], 0.5));
        let points = self
            .corners
            .into_iter()
            .enumerate()
            .map(|(i, p)| (Handle::Corner(i), p))
            .chain(
                self.midpoints
                    .into_iter()
                    .enumerate()
                    .map(|(i, p)| (Handle::Edge(i), p)),
            )
            .chain([(Handle::Rotate, self.rotation)]);
        // Nearest visible handle wins, including on small assets with overlapping hit regions.
        if let Some((handle, _)) = points
            .map(|(handle, p)| (handle, point.distance(p)))
            .filter(|(_, distance)| *distance <= HANDLE_RADIUS && *distance < center_distance)
            .min_by(|a, b| a.1.total_cmp(&b.1))
        {
            return Some(handle);
        }
        EDGES
            .into_iter()
            .enumerate()
            .map(|(index, (a, b))| {
                (
                    Handle::Edge(index),
                    segment_distance(point, self.corners[a], self.corners[b]),
                )
            })
            .filter(|(_, distance)| *distance <= EDGE_RADIUS && *distance < center_distance)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(handle, _)| handle)
    }

    pub(super) fn cursor(&self, handle: Handle) -> egui::CursorIcon {
        let x = (self.corners[1] - self.corners[0]).normalized();
        let y = (self.corners[2] - self.corners[0]).normalized();
        let direction = match handle {
            Handle::Rotate => return egui::CursorIcon::Crosshair,
            Handle::Edge(0 | 2) => y,
            Handle::Edge(_) => x,
            Handle::Corner(index) => {
                // Combine unit axis vectors so the cursor does not depend on the asset's aspect ratio.
                let sign_x = if index & 1 == 0 { -1.0 } else { 1.0 };
                let sign_y = if index & 2 == 0 { -1.0 } else { 1.0 };
                x * sign_x + y * sign_y
            }
        };
        resize_cursor(direction)
    }
}

fn segment_distance(point: egui::Pos2, start: egui::Pos2, end: egui::Pos2) -> f32 {
    let edge = end - start;
    let length_squared = edge.length_sq();
    if length_squared == 0.0 {
        return point.distance(start);
    }
    // Closest segment point = start + clamped projection coefficient × edge.
    let fraction = ((point - start).dot(edge) / length_squared).clamp(0.0, 1.0);
    point.distance(start + edge * fraction)
}

fn resize_cursor(direction: egui::Vec2) -> egui::CursorIcon {
    // Quantize the projected direction to the nearest of four undirected 45° axes.
    let angle = direction
        .y
        .atan2(direction.x)
        .rem_euclid(std::f32::consts::PI);
    match (angle / std::f32::consts::FRAC_PI_4).round() as usize % 4 {
        0 => egui::CursorIcon::ResizeHorizontal,
        1 => egui::CursorIcon::ResizeNwSe,
        2 => egui::CursorIcon::ResizeVertical,
        _ => egui::CursorIcon::ResizeNeSw,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frame_edges_and_rotated_corners_have_directional_cursors() {
        let corners = [
            egui::pos2(0.0, 100.0),
            egui::pos2(200.0, 100.0),
            egui::pos2(0.0, 0.0),
            egui::pos2(200.0, 0.0),
        ];
        let center = egui::pos2(100.0, 50.0);
        let geometry = Geometry::new(corners, center, 1.0);
        for (point, expected, cursor) in [
            (
                egui::pos2(200.0, 50.0),
                Handle::Edge(1),
                egui::CursorIcon::ResizeHorizontal,
            ),
            (
                egui::pos2(70.0, 0.0),
                Handle::Edge(2),
                egui::CursorIcon::ResizeVertical,
            ),
            (corners[0], Handle::Corner(0), egui::CursorIcon::ResizeNeSw),
            (corners[3], Handle::Corner(3), egui::CursorIcon::ResizeNeSw),
            (
                geometry.rotation,
                Handle::Rotate,
                egui::CursorIcon::Crosshair,
            ),
        ] {
            assert_eq!(geometry.hit(point), Some(expected));
            assert_eq!(geometry.cursor(expected), cursor);
        }
        assert_eq!(geometry.hit(center), None);
        let rotated = corners.map(|point| {
            let offset = point - center;
            center + egui::vec2(-offset.y, offset.x)
        });
        let rotated = Geometry::new(rotated, center, 1.0);
        assert_eq!(
            rotated.cursor(Handle::Edge(1)),
            egui::CursorIcon::ResizeVertical
        );
    }
}
