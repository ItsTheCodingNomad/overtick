use crate::coords::{TILE_COUNT, WALL, WPos, is_near_border_pos};

pub(crate) static ALL_OBSTACLE: [u8; TILE_COUNT] = [WALL; TILE_COUNT];

#[derive(Debug, Clone, Copy)]
pub(crate) struct JumpGoal {
    pub(crate) pos: WPos,
    pub(crate) range: u32,
}

/// Direct view of one room's column-major (`x * 50 + y`) cost table for interior JPS jumps.
pub(crate) struct JumpRoom<'c> {
    pub(crate) costs: &'c [u8; TILE_COUNT],
    pub(crate) base_x: u32,
    pub(crate) base_y: u32,
}

impl JumpRoom<'_> {
    #[inline]
    pub(crate) fn index(&self, p: WPos) -> usize {
        let x = p.x.wrapping_sub(self.base_x);
        let y = p.y.wrapping_sub(self.base_y);
        debug_assert!(x < 50 && y < 50, "jump left its room");
        (x * 50 + y) as usize
    }

    #[inline]
    fn at(&self, i: usize, offset: isize) -> u8 {
        self.costs[i.wrapping_add_signed(offset)]
    }

    fn border_steps(c: u32, d: i32, base: u32) -> u32 {
        let local = c.wrapping_sub(base);
        if d == 0 {
            u32::MAX
        } else if is_near_border_pos(local) {
            0
        } else if d > 0 {
            48 - local
        } else {
            local - 1
        }
    }
}

pub(crate) fn heuristic(goals: &[JumpGoal], flee: bool, p: WPos) -> u32 {
    if flee {
        let mut ret = 0;
        for g in goals {
            let dist = p.range_to(g.pos);
            if dist < g.range {
                ret = ret.max(g.range - dist);
            }
        }
        ret
    } else {
        let mut ret = u32::MAX;
        for g in goals {
            let dist = p.range_to(g.pos);
            if dist > g.range {
                ret = ret.min(dist - g.range);
            } else {
                ret = 0;
            }
        }
        ret
    }
}

fn axis_edge_blocked(a: u32, na: u32, b: u32, nb: u32) -> Option<bool> {
    match a % 50 {
        0 => Some((na % 50 == 49 && b != nb) || a == na),
        49 => Some((na.is_multiple_of(50) && b != nb) || a == na),
        _ => None,
    }
}

/// Official `pf.cc` origin-step edge rule: forbids sliding along an exit edge or crossing diagonally.
pub(crate) fn is_blocked_edge_step(pos: WPos, n: WPos) -> bool {
    axis_edge_blocked(pos.x, n.x, pos.y, n.y).unwrap_or(false)
        || axis_edge_blocked(pos.y, n.y, pos.x, n.x).unwrap_or(false)
}

fn x_border_neighbors(pos: WPos, dx: i32, exit_dir: i32) -> ([WPos; 3], usize) {
    if dx == exit_dir {
        ([pos.add(exit_dir, 0), WPos::NULL, WPos::NULL], 1)
    } else if dx == -exit_dir {
        ([pos.add(-exit_dir, -1), pos.add(-exit_dir, 0), pos.add(-exit_dir, 1)], 3)
    } else {
        ([WPos::NULL; 3], 0)
    }
}

fn y_border_neighbors(pos: WPos, dy: i32, exit_dir: i32) -> ([WPos; 3], usize) {
    if dy == exit_dir {
        ([pos.add(0, exit_dir), WPos::NULL, WPos::NULL], 1)
    } else if dy == -exit_dir {
        ([pos.add(-1, -exit_dir), pos.add(0, -exit_dir), pos.add(1, -exit_dir)], 3)
    } else {
        ([WPos::NULL; 3], 0)
    }
}

/// Official `pf.cc` border-tile expansion: only moves through or away from the exit are legal.
pub(crate) fn border_neighbors(pos: WPos, dx: i32, dy: i32) -> ([WPos; 3], usize) {
    let x_res = match pos.x % 50 {
        0 => Some(x_border_neighbors(pos, dx, -1)),
        49 => Some(x_border_neighbors(pos, dx, 1)),
        _ => None,
    };
    if let Some(res) = x_res
        && res.1 > 0
    {
        return res;
    }
    match pos.y % 50 {
        0 => y_border_neighbors(pos, dy, -1),
        49 => y_border_neighbors(pos, dy, 1),
        _ => x_res.unwrap_or(([WPos::NULL; 3], 0)),
    }
}

struct JumpEnv<'a> {
    room: &'a JumpRoom<'a>,
    goals: &'a [JumpGoal],
    flee: bool,
    cost: u8,
}

pub(crate) fn jump_in_room(
    r: &JumpRoom<'_>,
    goals: &[JumpGoal],
    flee: bool,
    cost: u8,
    pos: WPos,
    dx: i32,
    dy: i32,
) -> WPos {
    let env = JumpEnv { room: r, goals, flee, cost };
    if dx != 0 {
        if dy != 0 { jump_xy(&env, pos, dx, dy) } else { jump_axis::<true>(&env, pos, dx) }
    } else {
        jump_axis::<false>(&env, pos, dy)
    }
}

fn jump_steps(env: &JumpEnv<'_>, pos: WPos, dx: i32, dy: i32) -> u32 {
    let border = JumpRoom::border_steps(pos.x, dx, env.room.base_x).min(JumpRoom::border_steps(
        pos.y,
        dy,
        env.room.base_y,
    ));
    if env.flee {
        return border;
    }
    let mut steps = i64::from(border);
    for g in env.goals {
        let (mut lo, mut hi) = (0i64, i64::MAX);
        for (c, d, gc) in [(pos.x, dx, g.pos.x), (pos.y, dy, g.pos.y)] {
            let off = i64::from(gc) - i64::from(c);
            if d == 0 {
                if off.abs() > i64::from(g.range) {
                    hi = -1;
                }
            } else {
                let mid = i64::from(d) * off;
                lo = lo.max(mid - i64::from(g.range));
                hi = hi.min(mid + i64::from(g.range));
            }
        }
        if lo <= hi {
            steps = steps.min(lo);
        }
    }
    steps as u32
}

#[inline]
const fn axis_spec<const X_AXIS: bool>(d: i32) -> (i32, i32, isize, isize) {
    if X_AXIS { (d, 0, (d as isize) * 50, 1) } else { (0, d, d as isize, 50) }
}

#[inline]
fn axis_has_forced(next: (u8, u8), prev: (u8, u8), cost: u8) -> bool {
    (next.0 != WALL && prev.0 != cost) || (next.1 != WALL && prev.1 != cost)
}

#[inline]
fn jump_axis<const X_AXIS: bool>(env: &JumpEnv<'_>, pos: WPos, d: i32) -> WPos {
    let (dx, dy, step_stride, side_stride) = axis_spec::<X_AXIS>(d);
    let steps = jump_steps(env, pos, dx, dy);
    let mut i = env.room.index(pos);
    let mut prev = (env.room.at(i, -side_stride), env.room.at(i, side_stride));
    let mut k = 0u32;
    loop {
        let cur = pos.add((k as i32) * dx, (k as i32) * dy);
        if k == steps || (env.flee && heuristic(env.goals, env.flee, cur) == 0) {
            return cur;
        }
        let next =
            (env.room.at(i, step_stride - side_stride), env.room.at(i, step_stride + side_stride));
        if axis_has_forced(next, prev, env.cost) {
            return cur;
        }
        prev = next;
        i = i.wrapping_add_signed(step_stride);
        k += 1;

        let jump_cost = env.room.at(i, 0);
        if jump_cost == WALL {
            return WPos::NULL;
        }
        if jump_cost != env.cost {
            return pos.add((k as i32) * dx, (k as i32) * dy);
        }
    }
}

#[inline]
fn diag_has_forced(env: &JumpEnv<'_>, i: usize, step: (isize, isize), prev: (u8, u8)) -> bool {
    let (sx, sy) = step;
    (env.room.at(i, sy - sx) != WALL && prev.0 != env.cost)
        || (env.room.at(i, sx - sy) != WALL && prev.1 != env.cost)
}

#[inline]
fn diag_has_cardinal_jump(env: &JumpEnv<'_>, pos: WPos, dir: (i32, i32), prev: (u8, u8)) -> bool {
    let (dx, dy) = dir;
    (prev.1 != WALL
        && (prev.1 != env.cost || !jump_axis::<true>(env, pos.add(dx, 0), dx).is_null()))
        || (prev.0 != WALL
            && (prev.0 != env.cost || !jump_axis::<false>(env, pos.add(0, dy), dy).is_null()))
}

fn jump_xy(env: &JumpEnv<'_>, mut pos: WPos, dx: i32, dy: i32) -> WPos {
    let steps = jump_steps(env, pos, dx, dy);
    let step = ((dx as isize) * 50, dy as isize);
    let mut i = env.room.index(pos);
    let mut prev = (env.room.at(i, -step.0), env.room.at(i, -step.1));
    let mut k = 0u32;
    loop {
        if k == steps || (env.flee && heuristic(env.goals, env.flee, pos) == 0) {
            return pos;
        }
        if diag_has_forced(env, i, step, prev) {
            return pos;
        }
        prev = (env.room.at(i, step.1), env.room.at(i, step.0));
        if diag_has_cardinal_jump(env, pos, (dx, dy), prev) {
            return pos;
        }
        pos = pos.add(dx, dy);
        i = i.wrapping_add_signed(step.0 + step.1);
        k += 1;

        let jump_cost = env.room.at(i, 0);
        if jump_cost == WALL {
            return WPos::NULL;
        }
        if jump_cost != env.cost {
            return pos;
        }
    }
}
