use super::{GRID, MAX_POSITIONS};
use crate::Result;
use serde::{Deserialize, Serialize};

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum GridAction {
    Select,
    Remove,
}

#[derive(Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub(crate) enum GridEdit {
    Select,
    Full,
    Insert { index: usize },
    Remove { index: usize, next: Option<u8> },
}

pub(crate) fn grid_edit(grids: &[u8], grid: u8, action: GridAction) -> Result<GridEdit> {
    // Import, movement and draft restoration all normalize positions in ascending order.
    if !GRID.contains(&grid)
        || grids.len() > MAX_POSITIONS
        || !grids.iter().all(|n| GRID.contains(n))
        || !grids.windows(2).all(|pair| pair[0] < pair[1])
    {
        return Err("Invalid formation grid".into());
    }
    match (action, grids.binary_search(&grid)) {
        (GridAction::Select, Ok(_)) => Ok(GridEdit::Select),
        (GridAction::Select, Err(_)) if grids.len() == MAX_POSITIONS => Ok(GridEdit::Full),
        (GridAction::Select, Err(index)) => Ok(GridEdit::Insert { index }),
        (GridAction::Remove, Ok(index)) => Ok(GridEdit::Remove {
            index,
            next: grids.iter().copied().find(|&n| n != grid),
        }),
        (GridAction::Remove, Err(_)) => Err("Source grid is empty".into()),
    }
}
