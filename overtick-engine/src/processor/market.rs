use std::collections::BTreeSet;

use overtick_types::{
    EffectId, GlobalIntent, MarketAction, MarketOrder, MarketTransaction, ObjId, OrderType,
    PowerId, ResourceType, RoomName, StructureType, UserId,
    constants::{
        MARKET_ORDER_LIFE_TIME_TICKS, TERMINAL_COOLDOWN, market_fee_milli, terminal_energy_cost,
    },
};

use crate::state::World;

struct PendingDeal {
    order_id: ObjId,
    amount: u32,
    target_room: RoomName,
}

#[derive(Default)]
struct MarketTickScratch {
    skipped_orders: BTreeSet<ObjId>,
    cancelled_orders: BTreeSet<ObjId>,
    new_orders: Vec<MarketOrder>,
    deals: Vec<PendingDeal>,
}

pub(crate) fn process_global_market(
    world: &mut World,
    time: u32,
    intents: &[(UserId, GlobalIntent)],
) {
    let mut scratch = MarketTickScratch::default();
    // Official global-intents/market.js executes per-tick stages in fixed order:
    // createOrder -> changeOrderPrice -> extendOrder -> cancelOrder -> deal.
    let mut ordered: Vec<(u8, UserId, &MarketAction)> = intents
        .iter()
        .filter_map(|(user, intent)| match intent {
            GlobalIntent::Market(action) => Some((market_action_stage(action), *user, action)),
            _ => None,
        })
        .collect();
    ordered.sort_by_key(|&(stage, ..)| stage);
    for (_, user, action) in ordered {
        dispatch_market_action(world, time, user, action, &mut scratch);
    }

    scratch.deals.sort_by_key(|d| {
        world.orders.get(&d.order_id).map_or(u32::MAX, |o| d.target_room.distance_to(o.room_name))
    });

    for deal in scratch.deals {
        exec_deal(world, time, &deal);
    }

    refresh_existing_orders(world, time, &scratch.cancelled_orders);

    // Newly created orders enter the book inactive and activate on the next tick (official parity).
    for order in scratch.new_orders {
        world.orders.insert(order.id, order);
    }
}

fn market_action_stage(action: &MarketAction) -> u8 {
    match action {
        MarketAction::CreateOrder { .. } => 0,
        MarketAction::ChangeOrderPrice { .. } => 1,
        MarketAction::ExtendOrder { .. } => 2,
        MarketAction::CancelOrder { .. } => 3,
        MarketAction::Deal { .. } => 4,
    }
}

fn dispatch_market_action(
    world: &mut World,
    time: u32,
    user: UserId,
    action: &MarketAction,
    scratch: &mut MarketTickScratch,
) {
    match action {
        MarketAction::CreateOrder {
            order_type,
            resource_type,
            price_milli,
            total_amount,
            room_name,
        } => {
            if let Some(order) = exec_create_order(
                world,
                time,
                user,
                *order_type,
                *resource_type,
                *price_milli,
                *total_amount,
                *room_name,
            ) {
                scratch.new_orders.push(order);
            }
        }
        MarketAction::ChangeOrderPrice { order_id, new_price_milli } => {
            exec_change_order_price(
                world,
                user,
                *order_id,
                *new_price_milli,
                &mut scratch.skipped_orders,
            );
        }
        MarketAction::ExtendOrder { order_id, add_amount } => {
            exec_extend_order(world, user, *order_id, *add_amount);
        }
        MarketAction::CancelOrder(order_id) => {
            if let Some(order) = world.orders.get_mut(order_id)
                && order.user == Some(user)
            {
                order.remaining_amount = 0;
                scratch.cancelled_orders.insert(*order_id);
            }
        }
        MarketAction::Deal { order_id, amount, target_room } => {
            if *amount > 0
                && !scratch.skipped_orders.contains(order_id)
                && world.orders.contains_key(order_id)
                && room_terminal_owner(world, *target_room) == Some(user)
            {
                scratch.deals.push(PendingDeal {
                    order_id: *order_id,
                    amount: *amount,
                    target_room: *target_room,
                });
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn exec_create_order(
    world: &mut World,
    time: u32,
    user: UserId,
    order_type: OrderType,
    resource_type: ResourceType,
    price_milli: u64,
    total_amount: u32,
    room_name: RoomName,
) -> Option<MarketOrder> {
    if price_milli == 0 || total_amount == 0 || room_terminal_owner(world, room_name) != Some(user)
    {
        return None;
    }
    let fee = market_fee_milli(price_milli, total_amount);
    let u = world.users.get_mut(&user)?;
    if u.credits_milli < fee {
        return None;
    }
    u.credits_milli -= fee;
    let id = world.alloc_global_id(time);
    Some(MarketOrder {
        id,
        user: Some(user),
        order_type,
        resource_type,
        room_name,
        price_milli,
        total_amount,
        remaining_amount: total_amount,
        amount: 0,
        active: false,
        created: time,
    })
}

fn exec_change_order_price(
    world: &mut World,
    user: UserId,
    order_id: ObjId,
    new_price_milli: u64,
    skipped_orders: &mut BTreeSet<ObjId>,
) {
    if new_price_milli == 0 {
        return;
    }
    let Some((old_price, remaining)) = world
        .orders
        .get(&order_id)
        .filter(|o| o.user == Some(user))
        .map(|o| (o.price_milli, o.remaining_amount))
    else {
        return;
    };
    if new_price_milli != old_price {
        skipped_orders.insert(order_id);
    }
    if new_price_milli > old_price {
        let fee = market_fee_milli(new_price_milli - old_price, remaining);
        let Some(u) = world.users.get_mut(&user) else {
            return;
        };
        if u.credits_milli < fee {
            return;
        }
        u.credits_milli -= fee;
    }
    if let Some(order) = world.orders.get_mut(&order_id) {
        order.price_milli = new_price_milli;
    }
}

fn exec_extend_order(world: &mut World, user: UserId, order_id: ObjId, add_amount: u32) {
    if add_amount == 0 {
        return;
    }
    let Some(price_milli) =
        world.orders.get(&order_id).filter(|o| o.user == Some(user)).map(|o| o.price_milli)
    else {
        return;
    };
    let fee = market_fee_milli(price_milli, add_amount);
    let Some(u) = world.users.get_mut(&user) else {
        return;
    };
    if u.credits_milli < fee {
        return;
    }
    u.credits_milli -= fee;
    if let Some(order) = world.orders.get_mut(&order_id) {
        order.remaining_amount = order.remaining_amount.saturating_add(add_amount);
        order.total_amount = order.total_amount.saturating_add(add_amount);
    }
}

struct DealPlan {
    order_id: ObjId,
    seller_room: RoomName,
    buyer_room: RoomName,
    fee_room: RoomName,
    seller_user: Option<UserId>,
    buyer_user: Option<UserId>,
    resource: ResourceType,
    amount: u32,
    deal_cost: u64,
    transfer_cost: u32,
    cooldown: u32,
}

fn exec_deal(world: &mut World, time: u32, deal: &PendingDeal) {
    let Some(plan) = plan_deal(world, time, deal) else {
        return;
    };
    commit_deal(world, time, &plan);
}

fn plan_deal(world: &World, time: u32, deal: &PendingDeal) -> Option<DealPlan> {
    let order = world.orders.get(&deal.order_id)?;
    let target_term = find_room_terminal(world, deal.target_room)?;
    let order_term = find_room_terminal(world, order.room_name)?;
    if terminal_cooldown_time(target_term) > time {
        return None;
    }
    let (seller_room, buyer_room, seller_term, buyer_term) = match order.order_type {
        OrderType::Sell => (order.room_name, deal.target_room, Some(order_term), Some(target_term)),
        OrderType::Buy => (deal.target_room, order.room_name, Some(target_term), Some(order_term)),
    };
    if !world.has_terminal_connection(seller_room, buyer_room) {
        return None;
    }
    let seller_user = seller_term.and_then(|t| t.owner);
    let buyer_user = buyer_term.and_then(|t| t.owner);
    let amount = clamp_terminal_capacity(
        seller_term,
        buyer_term,
        order.resource_type,
        deal.amount.min(order.remaining_amount),
    );
    if amount == 0 {
        return None;
    }
    let (amount, deal_cost) = clamp_by_buyer_credits(world, buyer_user, amount, order.price_milli)?;
    let mult = operate_terminal_multiplier(world, deal.target_room, target_term.id, time);
    let dist = seller_room.distance_to(buyer_room);
    let base_cost = terminal_energy_cost(amount, dist);
    let transfer_cost = (f64::from(base_cost) * mult).ceil() as u32;
    let cooldown = (f64::from(TERMINAL_COOLDOWN) * mult).round() as u32;

    let fee_is_seller = deal.target_room == seller_room;
    let required_energy = if fee_is_seller && order.resource_type == ResourceType::Energy {
        amount.saturating_add(transfer_cost)
    } else {
        transfer_cost
    };
    if target_term.store.amount(ResourceType::Energy) < required_energy {
        return None;
    }

    Some(DealPlan {
        order_id: order.id,
        seller_room,
        buyer_room,
        fee_room: deal.target_room,
        seller_user,
        buyer_user,
        resource: order.resource_type,
        amount,
        deal_cost,
        transfer_cost,
        cooldown,
    })
}

fn clamp_terminal_capacity(
    seller: Option<&overtick_types::Structure>,
    buyer: Option<&overtick_types::Structure>,
    resource: ResourceType,
    mut amount: u32,
) -> u32 {
    if let Some(st) = seller
        && st.owner.is_some()
    {
        amount = amount.min(st.store.amount(resource));
    }
    if let Some(bt) = buyer
        && bt.owner.is_some()
    {
        amount = amount.min(bt.store.free_for(resource));
    }
    amount
}

fn clamp_by_buyer_credits(
    world: &World,
    buyer_user: Option<UserId>,
    amount: u32,
    price_milli: u64,
) -> Option<(u32, u64)> {
    let mut deal_cost = u64::from(amount).saturating_mul(price_milli);
    let mut final_amount = amount;
    if let Some(uid) = buyer_user {
        let money = world.users.get(&uid).map_or(0, |u| u.credits_milli);
        deal_cost = deal_cost.min(money);
        final_amount = (deal_cost / price_milli) as u32;
        deal_cost = u64::from(final_amount).saturating_mul(price_milli);
        if final_amount == 0 {
            return None;
        }
    }
    Some((final_amount, deal_cost))
}

fn commit_deal(world: &mut World, time: u32, plan: &DealPlan) {
    if plan.seller_user.is_some()
        && let Some(seller) = find_room_terminal_mut(world, plan.seller_room)
    {
        seller.store.remove(plan.resource, plan.amount);
    }
    if plan.buyer_user.is_some()
        && let Some(buyer) = find_room_terminal_mut(world, plan.buyer_room)
    {
        buyer.store.add(plan.resource, plan.amount);
    }
    if let Some(fee_term) = find_room_terminal_mut(world, plan.fee_room) {
        fee_term.store.remove(ResourceType::Energy, plan.transfer_cost);
        if let overtick_types::StructureData::Terminal { ref mut cooldown_time } = fee_term.data {
            *cooldown_time = time + plan.cooldown;
        }
    }
    if let Some(uid) = plan.seller_user
        && let Some(u) = world.users.get_mut(&uid)
    {
        u.credits_milli = u.credits_milli.saturating_add(plan.deal_cost);
    }
    if let Some(uid) = plan.buyer_user
        && let Some(u) = world.users.get_mut(&uid)
    {
        u.credits_milli = u.credits_milli.saturating_sub(plan.deal_cost);
    }
    if let Some(order) = world.orders.get_mut(&plan.order_id) {
        order.amount = order.amount.saturating_sub(plan.amount);
        order.remaining_amount = order.remaining_amount.saturating_sub(plan.amount);
    }
    world.active_rooms.insert(plan.seller_room);
    world.active_rooms.insert(plan.buyer_room);
    world.transactions.push(MarketTransaction {
        time,
        sender: plan.seller_user,
        recipient: plan.buyer_user,
        resource_type: plan.resource,
        amount: plan.amount,
        from: plan.seller_room,
        to: plan.buyer_room,
        order_id: Some(plan.order_id),
    });
}

fn refresh_existing_orders(world: &mut World, time: u32, cancelled: &BTreeSet<ObjId>) {
    for id in cancelled {
        world.orders.remove(id);
    }
    let ids: Vec<ObjId> = world.orders.keys().copied().collect();
    for id in ids {
        let Some(order) = world.orders.get(&id) else {
            continue;
        };
        let Some(owner) = order.user else {
            continue;
        };
        if time.saturating_sub(order.created) > MARKET_ORDER_LIFE_TIME_TICKS {
            let refund =
                (u128::from(order.remaining_amount) * u128::from(order.price_milli) / 20) as u64;
            if refund > 0
                && let Some(u) = world.users.get_mut(&owner)
            {
                u.credits_milli = u.credits_milli.saturating_add(refund);
            }
            world.orders.remove(&id);
            continue;
        }
        let (new_active, new_amount) = compute_order_availability(world, owner, order);
        if let Some(order_mut) = world.orders.get_mut(&id) {
            order_mut.active = new_active;
            order_mut.amount = new_amount;
        }
    }
}

fn compute_order_availability(world: &World, owner: UserId, order: &MarketOrder) -> (bool, u32) {
    let term = find_room_terminal(world, order.room_name);
    let owned_term = term.filter(|t| t.owner == Some(owner));
    match order.order_type {
        OrderType::Sell => {
            let stock = owned_term.map_or(0, |t| t.store.amount(order.resource_type));
            let avail = stock.min(order.remaining_amount);
            (avail > 0, avail)
        }
        OrderType::Buy => {
            let money = world.users.get(&owner).map_or(0, |u| u.credits_milli);
            let affordable = (money / order.price_milli).min(u64::from(u32::MAX)) as u32;
            let mut amount = affordable.min(order.remaining_amount);
            if let Some(t) = term
                && t.owner.is_some()
            {
                amount = amount.min(t.store.free_for(order.resource_type));
            }
            (owned_term.is_some() && amount > 0, amount)
        }
    }
}

pub(crate) fn find_room_terminal(
    world: &World,
    room_name: RoomName,
) -> Option<&overtick_types::Structure> {
    world
        .rooms
        .get(&room_name)?
        .structures
        .iter()
        .find(|s| s.structure_type() == StructureType::Terminal)
}

fn find_room_terminal_mut(
    world: &mut World,
    room_name: RoomName,
) -> Option<&mut overtick_types::Structure> {
    world
        .rooms
        .get_mut(&room_name)?
        .structures
        .iter_mut()
        .find(|s| s.structure_type() == StructureType::Terminal)
}

pub(crate) fn room_terminal_owner(world: &World, room_name: RoomName) -> Option<UserId> {
    find_room_terminal(world, room_name).and_then(|t| t.owner)
}

pub(crate) fn terminal_cooldown_time(term: &overtick_types::Structure) -> u32 {
    match term.data {
        overtick_types::StructureData::Terminal { cooldown_time } => cooldown_time,
        _ => 0,
    }
}

fn operate_terminal_multiplier(
    world: &World,
    room_name: RoomName,
    term_id: ObjId,
    time: u32,
) -> f64 {
    let Some(room) = world.rooms.get(&room_name) else {
        return 1.0;
    };
    room.effects
        .get(&term_id)
        .and_then(|list| {
            list.iter().find(|e| {
                e.id == EffectId::PWR_OPERATE_TERMINAL && e.end_time > time && e.level >= 1
            })
        })
        .map_or(1.0, |e| PowerId::OperateTerminal.info().effect_for(e.level))
}
