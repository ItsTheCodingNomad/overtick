use crate::SearchOpts;

/// `PathFinder.search` options as bot code passes them, before
/// `@screeps/driver/lib/path-finder.js` coerces them; `None` is an option left out.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct DriverOpts {
    pub plain_cost: Option<f64>,
    pub swamp_cost: Option<f64>,
    pub flee: Option<bool>,
    pub max_ops: Option<f64>,
    pub max_rooms: Option<f64>,
    pub max_cost: Option<f64>,
    pub heuristic_weight: Option<f64>,
}

impl DriverOpts {
    #[must_use]
    pub fn resolve(&self) -> SearchOpts {
        let d = SearchOpts::default();
        SearchOpts {
            plain_cost: int_or(self.plain_cost, d.plain_cost.into()).min(254.0) as u8,
            swamp_cost: int_or(self.swamp_cost, d.swamp_cost.into()).min(254.0) as u8,
            flee: self.flee.unwrap_or(d.flee),
            max_ops: int_or(self.max_ops, d.max_ops.into()) as u32,
            max_rooms: int_or(self.max_rooms, d.max_rooms as f64).min(64.0) as usize,
            max_cost: int_or(self.max_cost, d.max_cost.into()) as u32,
            heuristic_weight: self
                .heuristic_weight
                .filter(|w| *w != 0.0 && !w.is_nan())
                .map_or(d.heuristic_weight, |w| w.clamp(1.0, 9.0)),
        }
    }
}

/// A goal's range as the driver takes it: `Math.max(0, range | 0)`.
#[must_use]
pub fn goal_range(range: f64) -> u32 {
    to_int32(range).max(0) as u32
}

/// `Math.max(1, (v | 0) || def)`: past 2^31 a value wraps negative and so becomes 1.
fn int_or(v: Option<f64>, def: f64) -> f64 {
    match v.map_or(0, to_int32) {
        0 => def,
        i => f64::from(i),
    }
    .max(1.0)
}

/// ECMAScript `ToInt32`.
fn to_int32(v: f64) -> i32 {
    if v.is_finite() { v.trunc().rem_euclid(4_294_967_296.0) as u32 as i32 } else { 0 }
}
