//! The names of the numbers in a log.
//!
//! Each wrapper is one kind of number. It shows the name that
//! `cellgov_ps3_abi` gives the number, and the number: `CELL_ESRCH
//! (0x80010005)`. A number with no name shows alone.

use std::fmt;

use cellgov_diag::Value;
use cellgov_ps3_abi::lv1::call;
use cellgov_ps3_abi::lv2::errno::{self, CELL_OK};
use cellgov_ps3_abi::lv2::prx::{
    CELL_PRX_ERROR_ALREADY_STOPPED, CELL_PRX_ERROR_ALREADY_STOPPING, CELL_PRX_ERROR_CAN_NOT_STOP,
    CELL_PRX_ERROR_ELF_IS_REGISTERED, CELL_PRX_ERROR_ERROR, CELL_PRX_ERROR_NOT_REMOVABLE,
    CELL_PRX_ERROR_NOT_STARTED, CELL_PRX_ERROR_UNKNOWN_MODULE,
};
use cellgov_ps3_abi::lv2::ss::SS_ACCESS_CONTROL_UNKNOWN_PKG_ID;
use cellgov_ps3_abi::lv2::syscall;
use cellgov_ps3_abi::lv2::usbd::SYS_USBD_ERROR_PRODUCT_NOT_REGISTERED;

/// A number and its name.
type Row<N> = (N, &'static str);

/// Each constant with its name.
macro_rules! rows {
    ($($constant:ident),* $(,)?) => {
        &[$(($constant, stringify!($constant))),*]
    };
}

/// The error codes that [`errno::lookup`] does not have.
const OTHER_ERRORS: &[Row<u32>] = &[
    (CELL_OK.code, CELL_OK.symbol),
    (
        SS_ACCESS_CONTROL_UNKNOWN_PKG_ID,
        stringify!(SS_ACCESS_CONTROL_UNKNOWN_PKG_ID),
    ),
    (
        SYS_USBD_ERROR_PRODUCT_NOT_REGISTERED.code,
        SYS_USBD_ERROR_PRODUCT_NOT_REGISTERED.symbol,
    ),
];
const PRX_ERRORS: &[Row<u32>] = rows![
    CELL_PRX_ERROR_ALREADY_STOPPED,
    CELL_PRX_ERROR_ALREADY_STOPPING,
    CELL_PRX_ERROR_CAN_NOT_STOP,
    CELL_PRX_ERROR_ELF_IS_REGISTERED,
    CELL_PRX_ERROR_ERROR,
    CELL_PRX_ERROR_NOT_REMOVABLE,
    CELL_PRX_ERROR_NOT_STARTED,
    CELL_PRX_ERROR_UNKNOWN_MODULE,
];

/// The name to show for a number that has two names of one kind.
const PREFERRED_ERRORS: &[Row<u32>] = &[];
const PREFERRED_SYSTEM_CALLS: &[Row<u64>] = &[];
const PREFERRED_HYPERCALLS: &[Row<u64>] = &[];

fn name_in<N: PartialEq>(rows: &[Row<N>], number: &N) -> Option<&'static str> {
    rows.iter().find(|row| row.0 == *number).map(|row| row.1)
}

/// An error code of LV2: `CELL_ESRCH (0x80010005)`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CellError(pub u32);

impl CellError {
    /// The code in `r3`, the result of a system call, or `None` if `r3` is not
    /// a sign-extended 32-bit code.
    pub fn of_r3(r3: u64) -> Option<Self> {
        let code = r3 as u32;
        (code as i32 as i64 as u64 == r3).then_some(Self(code))
    }

    /// The name of the code.
    pub fn name(self) -> Option<&'static str> {
        name_in(PREFERRED_ERRORS, &self.0)
            .or_else(|| errno::lookup(self.0).map(|row| row.symbol))
            .or_else(|| name_in(OTHER_ERRORS, &self.0))
            .or_else(|| name_in(PRX_ERRORS, &self.0))
    }
}

/// The number of a system call of LV2: `sys_process_exit (22)`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SystemCall(pub u64);

impl SystemCall {
    /// The name of the call, or its constant if no source names the call.
    pub fn name(self) -> Option<&'static str> {
        name_in(PREFERRED_SYSTEM_CALLS, &self.0)
            .or_else(|| syscall::lookup(self.0).map(|row| row.name.unwrap_or(row.constant)))
    }
}

/// The number of a hypercall of LV1: `did_update_interrupt_mask (31)`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Hypercall(pub u64);

impl Hypercall {
    /// The name of the call.
    pub fn name(self) -> Option<&'static str> {
        let unlisted = || {
            let mut rows = call::UNLISTED_ALIASES.iter();
            rows.find(|row| u64::from(row.0) == self.0)
        };
        name_in(PREFERRED_HYPERCALLS, &self.0)
            .or_else(|| call::lookup(self.0).map(|row| row.name))
            .or_else(|| unlisted().map(|row| row.1.name))
    }
}

/// Shows each wrapper, and makes it the value of a field of an event.
macro_rules! show {
    ($($wrapper:ident => $number:literal;)*) => {$(
        impl fmt::Display for $wrapper {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                match self.name() {
                    Some(name) => write!(f, concat!("{} (", $number, ")"), name, self.0),
                    None => write!(f, $number, self.0),
                }
            }
        }

        impl From<$wrapper> for Value {
            fn from(number: $wrapper) -> Self {
                number.to_string().into()
            }
        }
    )*};
}

show! {
    CellError => "{:#x}";
    SystemCall => "{}";
    Hypercall => "{}";
}

#[cfg(test)]
#[path = "tests/names_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "tests/names_cover_tests.rs"]
mod cover_tests;
