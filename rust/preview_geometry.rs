use scene_logic::button::{ButtonVisual, pressed_transform};
use scene_logic::drawing::{ContentBounds, Placement, Rect, frontmost_hit_path};
use scene_logic::geometry::{Affine, SCENE_HEIGHT, SCENE_WIDTH, Viewport};
use scene_logic::scroll::ScrollViewport;
use scene_logic::uv::{TextureSize, UvRect};
use std::cell::{Cell, RefCell};

pub const WORLD_TO_CANVAS: Affine =
    Affine([1.0, 0.0, 0.0, -1.0, SCENE_WIDTH / 2.0, SCENE_HEIGHT / 2.0]);
pub const RASTER_TO_LOCAL: Affine = Affine([1.0, 0.0, 0.0, -1.0, 0.0, 0.0]);

pub(crate) fn round_editor(value: f64) -> f64 {
    // Match Math.round: negative half-integers round toward positive infinity.
    if value.fract() == -0.5 {
        value.ceil()
    } else {
        value.round()
    }
}

pub(crate) fn preview_viewport() -> Option<Viewport> {
    Viewport::show_all([SCENE_WIDTH, SCENE_HEIGHT], [0.0; 4])
}

pub(crate) fn canvas_raster_transform(draw: Affine) -> Option<Affine> {
    canvas_raster_plan(hit_placement(draw, [0.0; 4])).map(|(matrix, _)| matrix)
}

fn canvas_raster_plan(placement: Placement) -> Option<(Affine, Rect)> {
    let (matrix, clip) = placement.draw_on_surface(preview_viewport()?)?;
    Some((matrix.compose(RASTER_TO_LOCAL), clip))
}

pub(crate) fn sprite_placement_matrix() -> Affine {
    SPRITE_INPUT.get()
}

pub(crate) fn sprite_local_bounds([left, bottom, right, top]: [f64; 4]) -> Rect {
    // Local size is the difference between far and near edges.
    Rect {
        origin: [left, bottom],
        size: [right - left, top - bottom],
    }
}

thread_local! {
    static SPRITE: Cell<Affine> = const { Cell::new(Affine::IDENTITY) };
    static SPRITE_CANVAS: Cell<Option<(Affine, Rect)>> = const { Cell::new(None) };
    static SPRITE_INPUT: Cell<Affine> = const { Cell::new(Affine::IDENTITY) };
    static SPRITE_DESTINATION: Cell<[f64; 4]> = const { Cell::new([0.0; 4]) };
    static SPRITE_CORNERS: Cell<[[f64; 2]; 4]> = const { Cell::new([[0.0; 2]; 4]) };
    static EDIT_HANDLES: Cell<[[f64; 2]; 2]> = const { Cell::new([[0.0; 2]; 2]) };
    static COVER: Cell<[f64; 4]> = const { Cell::new([0.0; 4]) };
    static CAMERA: Cell<Affine> = const { Cell::new(Affine::IDENTITY) };
    static POINTER: Cell<[f64; 4]> = const { Cell::new([0.0; 4]) };
    static RASTER_KEY: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
    static MARQUEE: RefCell<Vec<usize>> = const { RefCell::new(Vec::new()) };
    static MARQUEE_RECT: Cell<[f64; 4]> = const { Cell::new([0.0; 4]) };
}

#[unsafe(no_mangle)]
pub extern "C" fn preview_raster_key() -> usize {
    super::preview_layout::with_input(|bytes| {
        let Some(value) = std::str::from_utf8(bytes)
            .ok()
            .and_then(|text| scene_logic::json::parse_value(text).ok())
        else {
            return 0;
        };
        let Ok(key) = scene_logic::json::canonical_bytes(value) else {
            return 0;
        };
        let length = key.len();
        RASTER_KEY.replace(key);
        length
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn preview_raster_key_bytes() -> *const u8 {
    RASTER_KEY.with_borrow(|key| key.as_ptr())
}

#[unsafe(no_mangle)]
pub extern "C" fn editor_camera(zoom: f64, pan_x: f64, pan_y: f64) {
    let center = [SCENE_WIDTH / 2.0, SCENE_HEIGHT / 2.0];
    // Canvas position = center + zoom * (scene canvas position - center + pan).
    let camera = Affine::placement(center, [zoom; 2], 0.0, [false; 2]).compose(Affine::placement(
        [pan_x - center[0], pan_y - center[1]],
        [1.0; 2],
        0.0,
        [false; 2],
    ));
    CAMERA.set(camera);
}

#[unsafe(no_mangle)]
pub extern "C" fn editor_camera_value(index: usize) -> f64 {
    CAMERA.get().0[index]
}

#[unsafe(no_mangle)]
pub extern "C" fn editor_camera_pan(
    origin: f64,
    client_delta: f64,
    css_extent: f64,
    zoom: f64,
    axis: usize,
) -> f64 {
    let Some(&extent) = [SCENE_WIDTH, SCENE_HEIGHT].get(axis) else {
        return f64::NAN;
    };
    // Pan = original pan + CSS displacement × logical extent / (CSS extent × zoom).
    (origin + client_delta * extent / (css_extent * zoom)).clamp(-extent, extent)
}

#[unsafe(no_mangle)]
pub extern "C" fn editor_camera_zoom(zoom: f64, action: u32) -> f64 {
    const MIN_ZOOM: f64 = 0.25;
    const MAX_ZOOM: f64 = 4.0;
    const BUTTON_FACTOR: f64 = 1.25;
    const WHEEL_OUT_FACTOR: f64 = 0.9;
    const WHEEL_IN_FACTOR: f64 = 1.1;
    // New zoom = current zoom × the input-specific factor, bounded to the editor range.
    match action {
        0 => (zoom / BUTTON_FACTOR).max(MIN_ZOOM),
        1 => (zoom * BUTTON_FACTOR).min(MAX_ZOOM),
        2 => (zoom * WHEEL_OUT_FACTOR).clamp(MIN_ZOOM, MAX_ZOOM),
        3 => (zoom * WHEEL_IN_FACTOR).clamp(MIN_ZOOM, MAX_ZOOM),
        _ => zoom,
    }
}

pub(crate) fn editor_canvas_bounds() -> Option<[[f64; 2]; 2]> {
    let camera = CAMERA.get();
    Some([
        camera.unproject([0.0; 2])?,
        camera.unproject([SCENE_WIDTH, SCENE_HEIGHT])?,
    ])
}

#[unsafe(no_mangle)]
pub extern "C" fn editor_pointer(x: f64, y: f64) {
    let [x, y] = CAMERA.get().unproject([x, y]).unwrap_or([f64::NAN; 2]);
    let [wx, wy] = WORLD_TO_CANVAS.unproject([x, y]).unwrap_or([f64::NAN; 2]);
    POINTER.set([x, y, wx, wy]);
}

#[unsafe(no_mangle)]
pub extern "C" fn editor_client_pointer(
    x: f64,
    y: f64,
    left: f64,
    top: f64,
    width: f64,
    height: f64,
) {
    // Backing coordinate = (client coordinate - canvas origin) * backing extent / CSS extent.
    editor_pointer(
        (x - left) * SCENE_WIDTH / width,
        (y - top) * SCENE_HEIGHT / height,
    );
}

#[unsafe(no_mangle)]
pub extern "C" fn editor_pointer_value(index: usize) -> f64 {
    POINTER.get()[index]
}

#[unsafe(no_mangle)]
pub extern "C" fn sprite_geometry(
    px: f64,
    py: f64,
    sx: f64,
    sy: f64,
    angle: f64,
    flip: u32,
    press: f64,
) {
    let matrix = Affine::placement([px, py], [sx, sy], angle, [flip & 1 != 0, flip & 2 != 0]);
    SPRITE_INPUT.set(matrix);
    let draw = pressed_transform(matrix, press).unwrap_or(matrix);
    SPRITE.set(draw);
    SPRITE_CANVAS.set(canvas_raster_plan(hit_placement(draw, [0.0; 4])));
}

#[unsafe(no_mangle)]
pub extern "C" fn button_press_scale(scale: f64) -> f64 {
    pressed_transform(Affine::IDENTITY, scale).map_or(f64::NAN, |matrix| matrix.0[0])
}

#[unsafe(no_mangle)]
pub extern "C" fn button_uses_pressed_image(has_scale: u32, scale: f64) -> u32 {
    let visual = ButtonVisual::select(true, (has_scale != 0).then_some(scale));
    u32::from(matches!(visual, ButtonVisual::PressedImage))
}

#[unsafe(no_mangle)]
pub extern "C" fn sprite_matrix(index: usize) -> f64 {
    SPRITE_CANVAS
        .get()
        .map_or(0.0, |(matrix, _)| matrix.0[index])
}

#[unsafe(no_mangle)]
pub extern "C" fn sprite_clip(index: usize) -> f64 {
    SPRITE_CANVAS.get().map_or(0.0, |(_, clip)| {
        let [left, top] = clip.origin;
        let [width, height] = clip.size;
        [left, top, width, height][index]
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn sprite_draw_ready() -> u32 {
    u32::from(SPRITE_CANVAS.get().is_some())
}

#[unsafe(no_mangle)]
pub extern "C" fn sprite_apply_scroll(x: f64, y: f64) -> u32 {
    let Some(group) = super::preview_scroll::active_viewport() else {
        return 0;
    };
    let mut placement = hit_placement(SPRITE_INPUT.get(), [0.0; 4]);
    placement.draw = SPRITE.get();
    let Some(placement) = group.place(placement, super::preview_scroll::reverse_scroll_x([x, y]))
    else {
        return 0;
    };
    let canvas = canvas_raster_plan(placement);
    SPRITE_CANVAS.set(canvas);
    u32::from(canvas.is_some())
}

#[unsafe(no_mangle)]
pub extern "C" fn sprite_raster_destination(left: f64, bottom: f64, right: f64, top: f64) {
    let rect = sprite_local_bounds([left, bottom, right, top]);
    let [width, height] = rect.size;
    // Raster Y grows down from the local top edge.
    let [x, y] = RASTER_TO_LOCAL.project([left, top]);
    SPRITE_DESTINATION.set([x, y, width, height]);
}

#[unsafe(no_mangle)]
pub extern "C" fn sprite_raster_value(index: usize) -> f64 {
    SPRITE_DESTINATION.get()[index]
}

#[unsafe(no_mangle)]
pub extern "C" fn sprite_project(x: f64, y: f64, axis: usize) -> f64 {
    WORLD_TO_CANVAS.compose(SPRITE.get()).project([x, y])[axis]
}

#[unsafe(no_mangle)]
pub extern "C" fn sprite_corners(left: f64, bottom: f64, right: f64, top: f64, top_first: u32) {
    let corners = sprite_local_bounds([left, bottom, right, top]).corners();
    let outline = if top_first != 0 {
        [2, 3, 1, 0]
    } else {
        [0, 1, 3, 2]
    };
    let matrix = WORLD_TO_CANVAS.compose(SPRITE.get());
    SPRITE_CORNERS.set(outline.map(|index| matrix.project(corners[index])));
}

#[unsafe(no_mangle)]
pub extern "C" fn sprite_corner(index: usize, axis: usize) -> f64 {
    SPRITE_CORNERS.get()[index][axis]
}

#[unsafe(no_mangle)]
pub extern "C" fn editor_handles(left: f64, bottom: f64, right: f64, top: f64) {
    const ROTATION_HANDLE_DISTANCE: f64 = 55.0;
    sprite_corners(left, bottom, right, top, 1);
    let corners = SPRITE_CORNERS.get();
    let center = WORLD_TO_CANVAS
        .compose(SPRITE_INPUT.get())
        .project([0.0; 2]);
    // Top midpoint = average of top corners; rotation handle = midpoint + unit outward vector × distance.
    let top: [f64; 2] = std::array::from_fn(|axis| (corners[0][axis] + corners[1][axis]) / 2.0);
    let normal = [top[0] - center[0], top[1] - center[1]];
    let length = normal[0].hypot(normal[1]);
    let rotation = if length == 0.0 {
        top
    } else {
        std::array::from_fn(|axis| top[axis] + normal[axis] / length * ROTATION_HANDLE_DISTANCE)
    };
    EDIT_HANDLES.set([top, rotation]);
}

#[unsafe(no_mangle)]
pub extern "C" fn editor_handle_value(index: usize, axis: usize) -> f64 {
    EDIT_HANDLES.get()[index][axis]
}

#[unsafe(no_mangle)]
pub extern "C" fn editor_handle_hit(x: f64, y: f64, zoom: f64) -> i32 {
    const HIT_RADIUS: f64 = 14.0;
    const MIN_ZOOM: f64 = 0.25;
    // Scene-space hit radius = screen-space radius / zoom.
    let radius = HIT_RADIUS / zoom.max(MIN_ZOOM);
    let hit = |point: [f64; 2]| (point[0] - x).hypot(point[1] - y) <= radius;
    if hit(EDIT_HANDLES.get()[1]) {
        return 4;
    }
    SPRITE_CORNERS
        .get()
        .into_iter()
        .position(hit)
        .map_or(-1, |index| index as i32)
}

#[unsafe(no_mangle)]
pub extern "C" fn sprite_hit(x: f64, y: f64, left: f64, bottom: f64, right: f64, top: f64) -> u32 {
    let rect = sprite_local_bounds([left, bottom, right, top]);
    u32::from(
        WORLD_TO_CANVAS
            .compose(SPRITE_INPUT.get())
            .unproject([x, y])
            .is_some_and(|point| rect.contains(point)),
    )
}

type ScrollHit = ([f64; 2], [f64; 2], [bool; 2], [f64; 2]);
type SpriteHit = ([f64; 5], [bool; 2], [f64; 4], Option<ScrollHit>);

#[unsafe(no_mangle)]
pub extern "C" fn preview_sprite_pick_path() -> i32 {
    let Some(view) = preview_viewport() else {
        return -1;
    };
    super::preview_layout::with_input(|bytes| {
        let Ok((nodes, points)) =
            serde_json::from_slice::<(Vec<serde_json::Value>, Vec<[f64; 2]>)>(bytes)
        else {
            return -1;
        };
        let placements: Vec<_> = nodes
            .into_iter()
            // Keep original indices when an editable draft has invalid geometry.
            .map(|node| serde_json::from_value(node).ok().and_then(sprite_placement))
            .collect();
        let entries = placements
            .iter()
            .enumerate()
            .filter_map(|(index, placement)| Some((index, placement.as_ref()?)));
        frontmost_hit_path(entries, view, &points)
            .and_then(|hit| i32::try_from(hit).ok())
            .unwrap_or(-1)
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn editor_marquee_pick() -> i32 {
    MARQUEE.with_borrow_mut(Vec::clear);
    super::preview_layout::with_input(|bytes| {
        let Ok((start, end, nodes)) =
            serde_json::from_slice::<([f64; 2], [f64; 2], Vec<serde_json::Value>)>(bytes)
        else {
            return -1;
        };
        let [near, far] = marquee_bounds(start, end);
        let picked: Vec<_> = nodes
            .into_iter()
            .enumerate()
            .filter_map(|(index, node)| {
                let placement = sprite_placement(serde_json::from_value(node).ok()?)?;
                let mut bounds = ContentBounds::default();
                bounds
                    .include_transformed(
                        placement.local_bounds,
                        WORLD_TO_CANVAS.compose(placement.draw),
                    )
                    .ok()?;
                let rect = bounds.rect().ok()??;
                // Editor marquee selection includes edge contact and degenerate selection rectangles.
                (0..2)
                    .all(|axis| {
                        rect.origin[axis] <= far[axis]
                            && rect.origin[axis] + rect.size[axis] >= near[axis]
                    })
                    .then_some(index)
            })
            .collect();
        let count = i32::try_from(picked.len()).unwrap_or(-1);
        MARQUEE.replace(picked);
        count
    })
}

fn marquee_bounds(start: [f64; 2], end: [f64; 2]) -> [[f64; 2]; 2] {
    // Selection bounds are the minimum and maximum of both pointer coordinates.
    [
        std::array::from_fn(|axis| start[axis].min(end[axis])),
        std::array::from_fn(|axis| start[axis].max(end[axis])),
    ]
}

#[unsafe(no_mangle)]
pub extern "C" fn editor_marquee_rect(start_x: f64, start_y: f64, end_x: f64, end_y: f64) {
    let [near, far] = marquee_bounds([start_x, start_y], [end_x, end_y]);
    // Selection rectangle extent = far edge − near edge.
    MARQUEE_RECT.set([near[0], near[1], far[0] - near[0], far[1] - near[1]]);
}

#[unsafe(no_mangle)]
pub extern "C" fn editor_marquee_rect_value(index: usize) -> f64 {
    MARQUEE_RECT.get()[index]
}

#[unsafe(no_mangle)]
pub extern "C" fn editor_marquee_index(index: usize) -> usize {
    MARQUEE.with_borrow(|picked| picked[index])
}

fn sprite_placement(
    ([px, py, sx, sy, angle], flip, bounds, scroll): SpriteHit,
) -> Option<Placement> {
    let matrix = Affine::placement([px, py], [sx, sy], angle, flip);
    let placement = hit_placement(matrix, bounds);
    if let Some((center, size, axes, offset)) = scroll {
        let group = ScrollViewport::new(center, size, axes)?;
        return group.place(placement, super::preview_scroll::reverse_scroll_x(offset));
    }
    Some(placement)
}

fn hit_placement(matrix: Affine, bounds: [f64; 4]) -> Placement {
    Placement {
        draw: matrix,
        input: matrix,
        local_bounds: sprite_local_bounds(bounds),
        scroll_clip: None,
        visible: true,
        enabled: true,
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn backdrop_geometry(width: u32, height: u32) -> u32 {
    let Some(texture) = TextureSize::new(width, height) else {
        return 0;
    };
    let [u0, v0, u1, v1] = UvRect::background_cover(texture).edges();
    let [width, height] = texture.extent();
    COVER.set([
        u0 * width,
        v0 * height,
        (u1 - u0) * width,
        (v1 - v0) * height,
    ]);
    1
}

#[unsafe(no_mangle)]
pub extern "C" fn backdrop_source(index: usize) -> f64 {
    COVER.get()[index]
}
