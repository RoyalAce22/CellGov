//! A gap: a part of the console that the run does not have.

use crate::{Event, Field, Value};

/// A part that CellGov does not model, or that the user did not provide.
///
/// The text of a gap comes from `cellgov_log`. The addresses and the ids of one
/// case belong in the record that gives its details.
///
/// ```
/// use cellgov_diag::{Gap, System};
///
/// const FILES: Gap = Gap::not_modelled(System::Storage, "a storage transfer")
///     .when("flag bit 2 is clear")
///     .needs("the layout of the region");
/// assert_eq!(FILES.when, Some("flag bit 2 is clear"));
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Gap {
    /// Who can close the gap.
    pub kind: GapKind,
    /// The system with the gap.
    pub system: System,
    /// The missing part, as a noun phrase.
    pub thing: &'static str,
    /// The case that the gap is limited to, as a clause.
    pub when: Option<&'static str>,
    /// What the missing part depends on, as a noun phrase.
    pub needs: Option<&'static str>,
}

/// Who can close a [`Gap`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum GapKind {
    /// CellGov has no model of the part.
    NotModelled,
    /// CellGov can use the part, and the user did not give the file or the
    /// option for it.
    NotProvided,
}

/// A system of the console, or a part of CellGov, that a record is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum System {
    /// The boot as a whole.
    Boot,
    /// The GPU.
    Gpu,
    /// The hypervisor.
    Lv1,
    /// The kernel that CellGov gives a title.
    Lv2,
    /// Main storage.
    Memory,
    /// The registers of the devices.
    Mmio,
    /// The start functions of the modules.
    ModuleStart,
    /// The PPU.
    Ppu,
    /// The SPUs with their MFCs.
    Spu,
    /// The storage devices.
    Storage,
}

impl Gap {
    /// The gap of `thing`, which CellGov does not model.
    #[must_use]
    pub const fn not_modelled(system: System, thing: &'static str) -> Self {
        Self::new(GapKind::NotModelled, system, thing)
    }

    /// The gap of `thing`, which the user did not give.
    #[must_use]
    pub const fn not_provided(system: System, thing: &'static str) -> Self {
        Self::new(GapKind::NotProvided, system, thing)
    }

    const fn new(kind: GapKind, system: System, thing: &'static str) -> Self {
        Self {
            kind,
            system,
            thing,
            when: None,
            needs: None,
        }
    }

    /// The gap, limited to the case `when`.
    #[must_use]
    pub const fn when(mut self, when: &'static str) -> Self {
        self.when = Some(when);
        self
    }

    /// The gap, which depends on `needs`.
    #[must_use]
    pub const fn needs(mut self, needs: &'static str) -> Self {
        self.needs = Some(needs);
        self
    }

    /// The event that says the run continues without the part. Its only field
    /// is `gap`.
    #[must_use]
    pub fn event(self, name: &'static str) -> Event {
        Event {
            name,
            words: "{gap}",
            fields: vec![Field {
                name: "gap",
                value: Value::Gap(self),
            }],
            rows: Vec::new(),
        }
    }
}
