//! Constructors and lifecycle: `new`, `len`/`is_empty`, and the two
//! registration entry points that allocate stable `UnitId`s.

use cellgov_event::UnitId;
use cellgov_exec::ExecutionUnit;

use super::{RegisteredUnit, UnitRegistry};

impl UnitRegistry {
    /// Construct an empty registry.
    #[inline]
    pub fn new() -> Self {
        Self::default()
    }

    /// Number of registered units.
    #[inline]
    pub fn len(&self) -> usize {
        self.units.len()
    }

    /// Whether the registry holds any units.
    #[inline]
    pub fn is_empty(&self) -> bool {
        self.units.is_empty()
    }

    /// Register a unit; `factory` receives the allocated id and must
    /// return a unit whose `unit_id()` equals that id.
    ///
    /// # Panics
    ///
    /// Panics if the constructed unit's `unit_id()` disagrees with the
    /// assigned id.
    ///
    /// `next_id` only advances on successful construction; a factory
    /// panic leaves the counter untouched so a caller that retries
    /// after catching the unwind reuses the same id. A hole in the id
    /// sequence would silently change replay hashes.
    pub fn register_with<U, F>(&mut self, factory: F) -> UnitId
    where
        U: ExecutionUnit + Clone + 'static,
        F: FnOnce(UnitId) -> U,
    {
        let id = UnitId::new(self.next_id);
        let unit = factory(id);
        self.admit(id, Box::new(unit))
    }

    /// Register a unit produced by a boxed factory. Same id-allocation
    /// and factory-panic contract as [`Self::register_with`].
    pub fn register_dynamic(
        &mut self,
        factory: &dyn Fn(UnitId) -> Box<dyn RegisteredUnit>,
    ) -> UnitId {
        let id = UnitId::new(self.next_id);
        let unit = factory(id);
        self.admit(id, unit)
    }

    /// Register a boxed unit from a fallible factory.
    ///
    /// An error leaves both the registry and its monotonic id counter
    /// unchanged.
    pub fn try_register_dynamic<E>(
        &mut self,
        factory: &dyn Fn(UnitId) -> Result<Box<dyn RegisteredUnit>, E>,
    ) -> Result<UnitId, E> {
        let id = UnitId::new(self.next_id);
        let unit = factory(id)?;
        Ok(self.admit(id, unit))
    }

    /// Insert a constructed `unit` under `id` and advance `next_id`.
    ///
    /// The registration entry points call this only after the factory
    /// returns, so a factory panic or error leaves `next_id` untouched.
    ///
    /// # Panics
    ///
    /// Panics if `unit.unit_id()` disagrees with `id`.
    fn admit(&mut self, id: UnitId, unit: Box<dyn RegisteredUnit>) -> UnitId {
        assert_eq!(
            unit.unit_id(),
            id,
            "registered unit reported {} but registry assigned {}",
            unit.unit_id().raw(),
            id.raw(),
        );
        self.next_id += 1;
        let prev = self.units.insert(id, unit);
        self.mark_status(id);
        debug_assert!(
            prev.is_none(),
            "UnitRegistry: next_id {id:?} already had a unit -- monotonic counter wrapped or a \
             future refactor started recycling ids; duplicate insert would silently drop the \
             old unit"
        );
        id
    }
}

#[cfg(test)]
#[path = "tests/registration_tests.rs"]
mod tests;
