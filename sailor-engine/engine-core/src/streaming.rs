//! Spatial grid chunks with an active radius around a focus point.
use glam::Vec3;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ChunkCoord { pub x: i32, pub z: i32 }

#[derive(Clone, Debug)]
pub struct Streamer { pub chunk_size: f32, pub radius: i32, active: HashSet<ChunkCoord>, focus: Option<ChunkCoord> }

#[derive(Default, Debug)]
pub struct StreamDelta { pub loaded: Vec<ChunkCoord>, pub unloaded: Vec<ChunkCoord> }

impl Streamer {
    pub fn new(chunk_size: f32, radius: i32) -> Self {
        assert!(chunk_size > 0.0 && chunk_size.is_finite() && radius >= 0);
        Self { chunk_size, radius, active: HashSet::new(), focus: None }
    }
    pub fn chunk_of(&self, p: Vec3) -> ChunkCoord {
        ChunkCoord { x: (p.x / self.chunk_size).floor() as i32, z: (p.z / self.chunk_size).floor() as i32 }
    }
    pub fn is_active(&self, c: ChunkCoord) -> bool { self.active.contains(&c) }
    pub fn active_count(&self) -> usize { self.active.len() }
    /// Recompute the active set only when the focus crosses a chunk boundary.
    pub fn update(&mut self, focus: Vec3) -> StreamDelta {
        let c = self.chunk_of(focus);
        if self.focus == Some(c) { return StreamDelta::default(); }
        self.focus = Some(c);
        let mut want = HashSet::new();
        for dx in -self.radius..=self.radius { for dz in -self.radius..=self.radius {
            want.insert(ChunkCoord { x: c.x.saturating_add(dx), z: c.z.saturating_add(dz) });
        } }
        let mut d = StreamDelta {
            loaded: want.difference(&self.active).copied().collect(),
            unloaded: self.active.difference(&want).copied().collect(),
        };
        d.loaded.sort_by_key(|c| (c.x, c.z)); d.unloaded.sort_by_key(|c| (c.x, c.z));
        self.active = want; d
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn crossing_a_boundary_loads_and_unloads_one_column() {
        let mut s = Streamer::new(16.0, 1);
        let first = s.update(Vec3::new(1.0, 0.0, 1.0));
        assert_eq!((first.loaded.len(), s.active_count()), (9, 9));
        assert!(s.update(Vec3::new(15.0, 0.0, 15.0)).loaded.is_empty(), "same chunk does nothing");
        let d = s.update(Vec3::new(17.0, 0.0, 1.0));
        assert_eq!((d.loaded.len(), d.unloaded.len()), (3, 3));
        assert!(d.loaded.iter().all(|c| c.x == 2) && d.unloaded.iter().all(|c| c.x == -1));
        assert!(s.is_active(ChunkCoord { x: 2, z: 0 }) && !s.is_active(ChunkCoord { x: -1, z: 0 }));
    }
    #[test]
    fn negative_coordinates_floor_correctly() {
        let s = Streamer::new(10.0, 0);
        assert_eq!(s.chunk_of(Vec3::new(-0.1, 0.0, -10.5)), ChunkCoord { x: -1, z: -2 });
    }
}
