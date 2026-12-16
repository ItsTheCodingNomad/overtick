use std::collections::BTreeMap;

use overtick_types::{ConstructionSite, ErrorCode, Intent, RoomAction, RoomName, UserId};

/// Records an accepted room intent; a user keeps only their last `activateSafeMode` per tick.
pub fn push_accepted(
    accepted: &mut BTreeMap<RoomName, Vec<(UserId, Intent)>>,
    room: RoomName,
    user: UserId,
    intent: Intent,
) {
    if intent.is_safe_mode_activation() {
        for list in accepted.values_mut() {
            list.retain(|(u, prev)| !(*u == user && prev.is_safe_mode_activation()));
        }
    }
    accepted.entry(room).or_default().push((user, intent));
}

/// Without vision a user can still remove their own site (`Game.constructionSites`).
pub fn validate_blind_intent<'a>(
    user: UserId,
    intent: &Intent,
    sites_in_room: impl IntoIterator<Item = &'a ConstructionSite>,
) -> Result<(), ErrorCode> {
    match intent {
        Intent::Room(RoomAction::RemoveConstructionSite(id))
            if sites_in_room.into_iter().any(|s| s.id == *id && s.owner == user) =>
        {
            Ok(())
        }
        _ => Err(ErrorCode::NotFound),
    }
}

/// Driver `make.js`/`data.js`: the requested id, else the owner's default; it must be public.
#[must_use]
pub fn foreign_segment_id(
    requested: Option<u8>,
    default_public: Option<u8>,
    is_public: impl Fn(u8) -> bool,
) -> Option<u8> {
    requested.or(default_public).filter(|&id| is_public(id))
}

#[cfg(test)]
mod tests {
    use overtick_types::{ControllerAction, ObjId, Pos, StructureType};

    use super::*;

    fn safe_mode(actor: u64) -> Intent {
        Intent::Controller {
            actor: ObjId::from_u64(actor),
            action: ControllerAction::ActivateSafeMode,
        }
    }

    #[test]
    fn push_accepted_keeps_only_last_safe_mode_per_user() {
        let (a, b): (RoomName, RoomName) = ("W1N1".parse().unwrap(), "W2N2".parse().unwrap());
        let mut acc = BTreeMap::new();
        push_accepted(&mut acc, a, UserId(1), safe_mode(1));
        push_accepted(&mut acc, a, UserId(2), safe_mode(2));
        push_accepted(&mut acc, b, UserId(1), safe_mode(3));
        assert_eq!(acc[&a], vec![(UserId(2), safe_mode(2))]);
        assert_eq!(acc[&b], vec![(UserId(1), safe_mode(3))]);
    }

    #[test]
    fn blind_intent_only_removes_own_site() {
        let site = ConstructionSite {
            id: ObjId::from_u64(7),
            pos: Pos::new(10, 10).unwrap(),
            owner: UserId(1),
            structure_type: StructureType::Road,
            progress: 0,
            progress_total: 300,
            name: None,
        };
        let remove = Intent::Room(RoomAction::RemoveConstructionSite(site.id));
        assert_eq!(validate_blind_intent(UserId(1), &remove, [&site]), Ok(()));
        assert_eq!(validate_blind_intent(UserId(2), &remove, [&site]), Err(ErrorCode::NotFound));
        assert_eq!(
            validate_blind_intent(UserId(1), &safe_mode(1), [&site]),
            Err(ErrorCode::NotFound)
        );
    }

    #[test]
    fn foreign_segment_falls_back_to_default_only() {
        let public = |id| id == 3 || id == 5;
        assert_eq!(foreign_segment_id(Some(5), Some(3), public), Some(5));
        assert_eq!(foreign_segment_id(None, Some(3), public), Some(3));
        assert_eq!(foreign_segment_id(None, None, public), None);
        assert_eq!(foreign_segment_id(Some(4), Some(3), public), None);
    }
}
