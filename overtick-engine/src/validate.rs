pub use overtick_rules::{
    GlobalValidationCtx, GlobalView, IntentValidationCtx, VisibleRooms,
    validate_global_intent_snapshot, validate_global_intent_view, validate_intent,
    validate_intent_with_network, validate_visible_intent,
};
use overtick_types::{ErrorCode, GlobalIntent, UserId};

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
    let view = GlobalView {
        time: world.time,
        user,
        account: world.users.get(&user),
        room_in: |room_name| world.rooms.get(&room_name).map(|r| &r.state),
        orders: world.orders.values().collect(),
        power_creeps: world.power_creeps.values().collect(),
        flags: world.flags.values().collect(),
        terminal_network: world.terminal_network.as_ref(),
    };
    validate_global_intent_view(&view, intent, ctx)
}
