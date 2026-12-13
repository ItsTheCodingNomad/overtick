use serde::{Deserialize, Serialize};
use smallvec::SmallVec;

use crate::constants::ResourceType;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum StoreCapacity {
    General(u32),
    PerResource(SmallVec<[(ResourceType, u32); 2]>),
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

    pub fn set_general_capacity(&mut self, capacity: u32) {
        self.capacity = StoreCapacity::General(capacity);
    }

    pub fn set_resource_capacity(&mut self, resource: ResourceType, capacity: u32) {
        if let StoreCapacity::PerResource(ref mut caps) = self.capacity {
            if let Some(entry) = caps.iter_mut().find(|(r, _)| *r == resource) {
                entry.1 = capacity;
            } else {
                caps.push((resource, capacity));
            }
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
            StoreCapacity::General(cap) => Some(*cap),
            StoreCapacity::PerResource(caps) => {
                caps.iter().find(|&&(r, _)| r == resource).map(|&(_, c)| c)
            }
        }
    }

    #[must_use]
    pub fn free_for(&self, resource: ResourceType) -> u32 {
        match &self.capacity {
            StoreCapacity::General(cap) => cap.saturating_sub(self.used()),
            StoreCapacity::PerResource(caps) => caps
                .iter()
                .find(|&&(r, _)| r == resource)
                .map_or(0, |&(_, c)| c.saturating_sub(self.amount(resource))),
        }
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
}
