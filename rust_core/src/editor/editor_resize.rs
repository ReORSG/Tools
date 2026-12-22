use super::editor_transform::TransformDrag;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ResizeAxes {
    Both,
    Horizontal,
    Vertical,
}

impl ResizeAxes {
    pub fn includes(self, axis: usize) -> bool {
        match self {
            Self::Both => true,
            Self::Horizontal => axis == 0,
            Self::Vertical => axis == 1,
        }
    }
}

pub fn resize_size(
    drag: TransformDrag,
    pointer: [f64; 2],
    size: [u32; 2],
    axes: ResizeAxes,
    uniform: bool,
    max_side: u32,
) -> Option<[u32; 2]> {
    let mut ratio = drag.ratio(pointer)?;
    if max_side == 0 {
        return None;
    }
    if uniform && axes == ResizeAxes::Both {
        ratio = [ratio[0].min(ratio[1]); 2];
    }
    // New base dimension = nearest-even(initial dimension × pointer displacement ratio).
    Some(std::array::from_fn(|axis| {
        if axes.includes(axis) {
            (f64::from(size[axis]) * ratio[axis])
                .round_ties_even()
                .clamp(1.0, f64::from(max_side)) as u32
        } else {
            size[axis]
        }
    }))
}
