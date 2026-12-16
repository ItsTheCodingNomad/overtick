pub use overtick_rules::{
    GlobalValidationCtx, IntentValidationCtx, VisibleRooms, validate_global_intent_snapshot,
    validate_global_intent_view, validate_intent, validate_intent_with_network,
    validate_visible_intent,
};
use overtick_types::{ErrorCode, Flag, GlobalIntent, MarketOrder, PowerCreepAccount, UserId};

use crate::state::World;

#[must_use]
pub fn validation_ctx_for_world(world: &World) -> IntentValidationCtx {
    let mut ctx = IntentValidationCtx::with_world_limits(
        world.users_with_active_safe_mode(),
        world.users_at_gcl_cap(),
        world.user_construction_site_counts(),
    )
    .with_gcl_slots(world.user_remaining_gcl_slots())
    .with_room_status(world.room_status.clone());
    for room in world.rooms.values() {
        ctx.seed_room_entities(room);
    }
    ctx
}

pub fn validate_global_intent(
    world: &World,
    user: UserId,
    intent: &GlobalIntent,
    ctx: &GlobalValidationCtx,
) -> Result<(), ErrorCode> {
    let orders: Vec<&MarketOrder> = world.orders.values().collect();
    let pcs: Vec<&PowerCreepAccount> = world.power_creeps.values().collect();
    let flags: Vec<&Flag> = world.flags.values().collect();
    let (credits, power, user_resources) = world
        .users
        .get(&user)
        .map_or((0, 0, None), |u| (u.credits_milli, u.power, Some(&u.resources)));
    validate_global_intent_view(
        world.time,
        user,
        credits,
        power,
        user_resources,
        |room_name| world.rooms.get(&room_name),
        &orders,
        &pcs,
        &flags,
        world.terminal_network.as_ref(),
        intent,
        ctx,
    )
}
