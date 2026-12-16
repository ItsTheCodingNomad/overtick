#![forbid(unsafe_code)]

pub mod helpers;
pub mod pipeline;
pub mod validate;

pub use helpers::{
    can_place_construction_site, check_construction_site_placement, has_fortify_effect,
    has_stronger_power_effect, is_invulnerable, lab_mineral, power_target_pos,
    terminal_cooldown_time, tile_accepts_site,
};
pub use pipeline::{MELEE_SLOT, RANGED_SLOT, creep_action_pipeline, prune_creep_actions};
pub use validate::{
    GlobalValidationCtx, IntentValidationCtx, VisibleRooms, validate_global_intent_snapshot,
    validate_global_intent_view, validate_intent, validate_intent_with_network,
    validate_visible_intent,
};
