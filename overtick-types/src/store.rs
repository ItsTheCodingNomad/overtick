use serde::{Deserialize, Serialize};
use smallvec::SmallVec;

use crate::constants::{LAB_ENERGY_CAPACITY, LAB_MINERAL_CAPACITY, ResourceType};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum StoreCapacity {
    General(u32),
    PerResource(SmallVec<[(ResourceType, u32); 2]>),
    /// Official empty `StructureLab` model: both `storeCapacity` (`total`) and
    /// `storeCapacityResource` (`per_resource`) coexist; any non-listed resource
    /// gets `total - sum(per_resource)` capacity.
    Hybrid {
        total: u32,
        per_resource: SmallVec<[(ResourceType, u32); 2]>,
    },
}

impl Default for StoreCapacity {
    fn default() -> Self {
        Self::General(0)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Store {
    held: SmallVec<[(ResourceType, u32); 4]>,
    capacity: StoreCapacity,
}

impl Store {
    #[must_use]
    pub fn with_general_capacity(capacity: u32) -> Self {
        Self { held: SmallVec::new(), capacity: StoreCapacity::General(capacity) }
    }

    #[must_use]
    pub fn with_resource_capacity(resource: ResourceType, capacity: u32) -> Self {
        let mut caps = SmallVec::new();
        caps.push((resource, capacity));
        Self { held: SmallVec::new(), capacity: StoreCapacity::PerResource(caps) }
    }

    #[must_use]
    pub fn with_capacities(capacity: StoreCapacity) -> Self {
        Self { held: SmallVec::new(), capacity }
    }

    /// Creates an empty `StructureLab` store matching official `@screeps/engine`:
    /// `storeCapacity: 5000`, `storeCapacityResource: { energy: 2000 }`.
    #[must_use]
    pub fn for_empty_lab() -> Self {
        let mut per_resource = SmallVec::new();
        per_resource.push((ResourceType::Energy, LAB_ENERGY_CAPACITY));
        Self {
            held: SmallVec::new(),
            capacity: StoreCapacity::Hybrid {
                total: LAB_ENERGY_CAPACITY + LAB_MINERAL_CAPACITY,
                per_resource,
            },
        }
    }

    /// Binds a `StructureLab` store to a specific mineral (`storeCapacity: null`,
    /// `storeCapacityResource: { energy: 2000, [mineral]: 3000 }`).
    pub fn bind_lab_mineral(&mut self, mineral: ResourceType) {
        if mineral == ResourceType::Energy {
            return;
        }
        let mut caps = SmallVec::new();
        caps.push((ResourceType::Energy, LAB_ENERGY_CAPACITY));
        caps.push((mineral, LAB_MINERAL_CAPACITY));
        self.capacity = StoreCapacity::PerResource(caps);
    }

    /// Reverts an empty-of-mineral `StructureLab` store back to hybrid capacity.
    pub fn unbind_lab_mineral(&mut self) {
        let mut per_resource = SmallVec::new();
        per_resource.push((ResourceType::Energy, LAB_ENERGY_CAPACITY));
        self.capacity = StoreCapacity::Hybrid {
            total: LAB_ENERGY_CAPACITY + LAB_MINERAL_CAPACITY,
            per_resource,
        };
    }

    #[must_use]
    pub fn amount(&self, resource: ResourceType) -> u32 {
        self.held.binary_search_by_key(&resource, |&(r, _)| r).map_or(0, |i| self.held[i].1)
    }

    #[must_use]
    pub fn used(&self) -> u32 {
        self.held.iter().map(|&(_, amt)| amt).sum()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.held.is_empty()
    }

    #[must_use]
    pub fn capacity_mode(&self) -> &StoreCapacity {
        &self.capacity
    }

    pub fn set_capacity(&mut self, capacity: StoreCapacity) {
        self.capacity = capacity;
    }

    pub fn set_general_capacity(&mut self, capacity: u32) {
        self.capacity = StoreCapacity::General(capacity);
    }

    pub fn set_resource_capacity(&mut self, resource: ResourceType, capacity: u32) {
        match &mut self.capacity {
            StoreCapacity::PerResource(caps) => {
                if let Some(entry) = caps.iter_mut().find(|(r, _)| *r == resource) {
                    entry.1 = capacity;
                } else {
                    caps.push((resource, capacity));
                }
            }
            StoreCapacity::Hybrid { per_resource, .. } => {
                if let Some(entry) = per_resource.iter_mut().find(|(r, _)| *r == resource) {
                    entry.1 = capacity;
                } else {
                    let mut caps = per_resource.clone();
                    caps.push((resource, capacity));
                    self.capacity = StoreCapacity::PerResource(caps);
                }
            }
            StoreCapacity::General(_) => {}
        }
    }

    pub fn remove_resource_capacity(&mut self, resource: ResourceType) {
        if let StoreCapacity::PerResource(ref mut caps) = self.capacity {
            caps.retain(|(r, _)| *r != resource);
        }
    }

    #[must_use]
    pub fn capacity_for(&self, resource: ResourceType) -> Option<u32> {
        match &self.capacity {
            StoreCapacity::General(cap) => (*cap > 0).then_some(*cap),
            StoreCapacity::PerResource(caps) => {
                caps.iter().find(|&&(r, _)| r == resource).and_then(|&(_, c)| (c > 0).then_some(c))
            }
            StoreCapacity::Hybrid { total, per_resource } => {
                if let Some(&(_, c)) = per_resource.iter().find(|&&(r, _)| r == resource) {
                    (c > 0).then_some(c)
                } else {
                    let dedicated: u32 = per_resource.iter().map(|&(_, c)| c).sum();
                    let rem = total.saturating_sub(dedicated);
                    (rem > 0).then_some(rem)
                }
            }
        }
    }

    /// Official `Store.getFreeCapacity(resource)` signed difference (may be negative when overfilled).
    #[must_use]
    pub fn free_for_signed(&self, resource: ResourceType) -> Option<i64> {
        let cap = i64::from(self.capacity_for(resource)?);
        let used = match &self.capacity {
            StoreCapacity::General(_) => i64::from(self.used()),
            StoreCapacity::PerResource(_) => i64::from(self.amount(resource)),
            StoreCapacity::Hybrid { per_resource, .. } => {
                if per_resource.iter().any(|&(r, _)| r == resource) {
                    i64::from(self.amount(resource))
                } else {
                    let other_used: u32 = self
                        .held
                        .iter()
                        .filter(|&&(r, _)| !per_resource.iter().any(|&(pr, _)| pr == r))
                        .map(|&(_, amt)| amt)
                        .sum();
                    i64::from(other_used)
                }
            }
        };
        Some(cap - used)
    }

    #[must_use]
    pub fn free_for(&self, resource: ResourceType) -> u32 {
        self.free_for_signed(resource).map_or(0, |v| u32::try_from(v.max(0)).unwrap_or(u32::MAX))
    }

    /// Adds up to `amount` without enforcing capacity; returns the new stored quantity.
    pub fn add_unchecked(&mut self, resource: ResourceType, amount: u32) -> u32 {
        if amount == 0 {
            return self.amount(resource);
        }
        match self.held.binary_search_by_key(&resource, |&(r, _)| r) {
            Ok(i) => {
                self.held[i].1 = self.held[i].1.saturating_add(amount);
                self.held[i].1
            }
            Err(i) => {
                self.held.insert(i, (resource, amount));
                amount
            }
        }
    }

    /// Adds up to capacity and returns the amount actually stored.
    pub fn add(&mut self, resource: ResourceType, amount: u32) -> u32 {
        let added = amount.min(self.free_for(resource));
        self.add_unchecked(resource, added);
        added
    }

    /// Removes up to `amount` and returns the amount actually removed.
    pub fn remove(&mut self, resource: ResourceType, amount: u32) -> u32 {
        if amount == 0 {
            return 0;
        }
        let Ok(i) = self.held.binary_search_by_key(&resource, |&(r, _)| r) else {
            return 0;
        };
        let taken = self.held[i].1.min(amount);
        self.held[i].1 -= taken;
        if self.held[i].1 == 0 {
            self.held.remove(i);
        }
        taken
    }

    pub fn iter(&self) -> impl Iterator<Item = (ResourceType, u32)> + '_ {
        self.held.iter().copied()
    }

    pub fn clear(&mut self) {
        self.held.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::Store;
    use crate::constants::ResourceType;

    #[test]
    fn general_store_respects_total_capacity() {
        let mut s = Store::with_general_capacity(50);
        assert_eq!(s.add(ResourceType::Energy, 30), 30);
        assert_eq!(s.add(ResourceType::Hydrogen, 30), 20);
        assert_eq!(s.used(), 50);
        assert_eq!(s.free_for(ResourceType::Energy), 0);
        assert_eq!(s.remove(ResourceType::Energy, 30), 30);
        assert_eq!(s.amount(ResourceType::Energy), 0);
        assert_eq!(s.used(), 20);
    }

    #[test]
    fn per_resource_store_rejects_other_resources() {
        let mut s = Store::with_resource_capacity(ResourceType::Energy, 300);
        assert_eq!(s.free_for(ResourceType::Hydrogen), 0);
        assert_eq!(s.add(ResourceType::Hydrogen, 10), 0);
        assert_eq!(s.add(ResourceType::Energy, 120), 120);
        assert_eq!(s.free_for(ResourceType::Energy), 180);
    }

    #[test]
    fn empty_lab_hybrid_capacity_and_zero_and_overfill() {
        let mut lab = Store::for_empty_lab();
        assert_eq!(lab.capacity_for(ResourceType::Energy), Some(2000));
        assert_eq!(lab.capacity_for(ResourceType::Hydrogen), Some(3000));
        assert_eq!(lab.free_for(ResourceType::Oxygen), 3000);
        lab.add(ResourceType::Energy, 500);
        assert_eq!(lab.free_for(ResourceType::Energy), 1500);
        assert_eq!(lab.free_for(ResourceType::Hydrogen), 3000);
        lab.bind_lab_mineral(ResourceType::Hydrogen);
        assert_eq!(lab.capacity_for(ResourceType::Hydrogen), Some(3000));
        assert_eq!(lab.capacity_for(ResourceType::Oxygen), None);

        let zero = Store::with_general_capacity(0);
        assert_eq!(zero.capacity_for(ResourceType::Energy), None);
        assert_eq!(zero.free_for_signed(ResourceType::Energy), None);

        let mut over = Store::with_general_capacity(100);
        over.add_unchecked(ResourceType::Energy, 150);
        assert_eq!(over.free_for_signed(ResourceType::Energy), Some(-50));
        assert_eq!(over.free_for(ResourceType::Energy), 0);
    }
}
