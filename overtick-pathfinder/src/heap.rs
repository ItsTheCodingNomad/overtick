use crate::coords::TILE_COUNT;

const OPEN: u8 = 1;
const CLOSED: u8 = 2;

#[derive(Default)]
pub(crate) struct OpenClosed {
    state: Vec<u8>,
}

impl OpenClosed {
    /// Readies room `room`'s tiles, reused from an earlier search, as neither open nor closed.
    pub(crate) fn room(&mut self, room: usize) {
        let end = (room + 1) * TILE_COUNT;
        if self.state.len() < end {
            self.state.resize(end, 0);
        }
        self.state[room * TILE_COUNT..end].fill(0);
    }

    #[inline]
    pub(crate) fn is_open(&self, i: usize) -> bool {
        self.state[i] == OPEN
    }

    #[inline]
    pub(crate) fn is_closed(&self, i: usize) -> bool {
        self.state[i] == CLOSED
    }

    #[inline]
    pub(crate) fn open(&mut self, i: usize) {
        self.state[i] = OPEN;
    }

    #[inline]
    pub(crate) fn close(&mut self, i: usize) {
        self.state[i] = CLOSED;
    }
}

/// 1-based binary heap matching official Screeps `pf.h` (`<=` up, `>=` down tie-breaking).
/// A node is in the heap at most once (while open), so `slot` finds it in O(1) for `update`.
pub(crate) struct Heap {
    entries: Vec<(u32, u32)>,
    slot: Vec<u32>,
}

impl Default for Heap {
    fn default() -> Self {
        let mut entries = Vec::with_capacity(256);
        entries.push((0, 0));
        Self { entries, slot: Vec::new() }
    }
}

impl Heap {
    pub(crate) fn room(&mut self, room: usize) {
        let end = (room + 1) * TILE_COUNT;
        if self.slot.len() < end {
            self.slot.resize(end, 0);
        }
    }

    pub(crate) fn clear(&mut self) {
        self.entries.truncate(1);
    }

    #[inline]
    pub(crate) fn priority(&self, node: u32) -> u32 {
        self.entries[self.slot[node as usize] as usize].0
    }

    pub(crate) fn pop(&mut self) -> Option<(u32, u32)> {
        if self.entries.len() <= 1 {
            return None;
        }
        let (prio, node) = self.entries[1];
        let last = self.entries.pop()?;
        let size = self.entries.len() - 1;
        if size == 0 {
            return Some((node, prio));
        }
        let mut uu = 1;
        loop {
            let l = uu << 1;
            let r = l + 1;
            let vv = if r <= size {
                let (lp, rp) = (self.entries[l].0, self.entries[r].0);
                let to_l = last.0 >= lp;
                let to_r = (if to_l { lp } else { last.0 }) >= rp;
                if !to_l && !to_r {
                    break;
                }
                l + usize::from(to_r)
            } else if l <= size && last.0 >= self.entries[l].0 {
                l
            } else {
                break;
            };
            self.entries[uu] = self.entries[vv];
            self.slot[self.entries[uu].1 as usize] = uu as u32;
            uu = vv;
        }
        self.entries[uu] = last;
        self.slot[last.1 as usize] = uu as u32;
        Some((node, prio))
    }

    #[inline]
    pub(crate) fn insert(&mut self, node: u32, prio: u32) {
        self.entries.push((prio, node));
        self.bubble_up(self.entries.len() - 1);
    }

    #[inline]
    pub(crate) fn update(&mut self, node: u32, prio: u32) {
        let i = self.slot[node as usize] as usize;
        self.entries[i].0 = prio;
        self.bubble_up(i);
    }

    fn bubble_up(&mut self, mut i: usize) {
        let e = self.entries[i];
        while i != 1 && e.0 <= self.entries[i >> 1].0 {
            self.entries[i] = self.entries[i >> 1];
            self.slot[self.entries[i].1 as usize] = i as u32;
            i >>= 1;
        }
        self.entries[i] = e;
        self.slot[e.1 as usize] = i as u32;
    }
}
