//! Uniform spatial hash used to find colliders near a point or along a segment
//! without scanning every collider in the arena.

use std::collections::HashMap;

use bevy::prelude::*;

use crate::collision::Collider;

const CELL_SIZE: f32 = 64.0;

#[derive(Clone, Copy)]
pub(crate) struct SpatialEntry {
    pub entity: Option<Entity>,
    pub position: Vec2,
    pub collider: Collider,
}

/// Entries are bucketed by their centre, so queries pad by the largest extent seen.
#[derive(Default)]
pub(crate) struct SpatialGrid {
    cells: HashMap<IVec2, Vec<usize>>,
    entries: Vec<SpatialEntry>,
    max_extent: Vec2,
}

fn cell_of(position: Vec2) -> IVec2 {
    IVec2::new(
        (position.x / CELL_SIZE).floor() as i32,
        (position.y / CELL_SIZE).floor() as i32,
    )
}

fn half_extent(collider: Collider) -> Vec2 {
    match collider {
        Collider::Circle { radius } => Vec2::splat(radius),
        Collider::Aabb { half } => half,
    }
}

impl SpatialGrid {
    pub(crate) fn clear(&mut self) {
        self.entries.clear();
        self.max_extent = Vec2::ZERO;
        for entries in self.cells.values_mut() {
            entries.clear();
        }
    }

    pub(crate) fn insert(&mut self, entity: Option<Entity>, position: Vec2, collider: Collider) {
        let index = self.entries.len();
        self.max_extent = self.max_extent.max(half_extent(collider));
        self.entries.push(SpatialEntry {
            entity,
            position,
            collider,
        });
        self.cells.entry(cell_of(position)).or_default().push(index);
    }

    /// Visits every entry that could touch the swept segment `start..end`.
    pub(crate) fn for_segment_candidates(
        &self,
        start: Vec2,
        end: Vec2,
        projectile_radius: f32,
        mut visit: impl FnMut(&SpatialEntry),
    ) {
        self.any_segment_candidate(start, end, projectile_radius, |entry| {
            visit(entry);
            false
        });
    }

    /// Like [`Self::for_segment_candidates`], but stops at the first entry `test` accepts.
    pub(crate) fn any_segment_candidate(
        &self,
        start: Vec2,
        end: Vec2,
        projectile_radius: f32,
        test: impl FnMut(&SpatialEntry) -> bool,
    ) -> bool {
        let padding = self.max_extent + Vec2::splat(projectile_radius);
        self.any_in_box(start.min(end) - padding, start.max(end) + padding, test)
    }

    /// Visits every entry that could overlap a circle at `center`.
    pub(crate) fn for_circle_candidates(
        &self,
        center: Vec2,
        radius: f32,
        mut visit: impl FnMut(&SpatialEntry),
    ) {
        let padding = self.max_extent + Vec2::splat(radius);
        self.any_in_box(center - padding, center + padding, |entry| {
            visit(entry);
            false
        });
    }

    fn any_in_box(
        &self,
        min: Vec2,
        max: Vec2,
        mut test: impl FnMut(&SpatialEntry) -> bool,
    ) -> bool {
        let (min_cell, max_cell) = (cell_of(min), cell_of(max));
        for y in min_cell.y..=max_cell.y {
            for x in min_cell.x..=max_cell.x {
                let Some(indices) = self.cells.get(&IVec2::new(x, y)) else {
                    continue;
                };
                if indices.iter().any(|&index| test(&self.entries[index])) {
                    return true;
                }
            }
        }
        false
    }
}

#[cfg(test)]
#[path = "../tests/unit/spatial.rs"]
mod tests;
