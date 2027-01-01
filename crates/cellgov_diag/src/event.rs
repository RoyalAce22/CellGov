//! An event: its name, its fixed words and its fields.

use std::borrow::Cow;

use crate::Gap;

/// What occurred. [`event!`](crate::event!) builds one.
#[derive(Debug, Clone, PartialEq)]
pub struct Event {
    /// The kind of the event, which stays the same when its words change.
    pub name: &'static str,
    /// The text for a reader, with a `{field}` placeholder for each value. A
    /// placeholder has the syntax of [`std::format!`].
    pub words: &'static str,
    /// The values of this one event.
    pub fields: Vec<Field>,
    /// The parts of the event that have a line each, such as the entries of a
    /// table.
    pub rows: Vec<Event>,
}

impl Event {
    /// The event with `rows` below it.
    #[must_use]
    pub fn with_rows(mut self, rows: impl IntoIterator<Item = Event>) -> Self {
        self.rows.extend(rows);
        self
    }

    /// The value of the field `name`, or `None` if the event has no such field.
    #[must_use]
    pub fn field(&self, name: &str) -> Option<&Value> {
        let mut fields = self.fields.iter();
        fields.find(|f| f.name == name).map(|f| &f.value)
    }
}

/// One named value of an [`Event`].
#[derive(Debug, Clone, PartialEq)]
pub struct Field {
    /// The name, which the words of the event use too.
    pub name: &'static str,
    /// The value.
    pub value: Value,
}

/// The value of a [`Field`].
#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    /// A count, an address or an identifier.
    Unsigned(u64),
    /// A number that can be negative.
    Signed(i64),
    /// A measure of the host, such as a percentage.
    Real(f64),
    /// Yes or no.
    Flag(bool),
    /// A name, a path or the text of an error.
    Text(Cow<'static, str>),
    /// A missing part. [`Gap::event`] builds the event.
    Gap(Gap),
}

macro_rules! value_from {
    ($($from:ty => |$value:ident| $to:expr;)*) => {$(
        impl From<$from> for Value {
            fn from($value: $from) -> Self {
                $to
            }
        }
    )*};
}

value_from! {
    u8 => |n| Self::Unsigned(n.into());
    u32 => |n| Self::Unsigned(n.into());
    u64 => |n| Self::Unsigned(n);
    usize => |n| Self::Unsigned(n as u64);
    i32 => |n| Self::Signed(n.into());
    f64 => |n| Self::Real(n);
    bool => |yes| Self::Flag(yes);
    &'static str => |text| Self::Text(text.into());
    String => |text| Self::Text(text.into());
}

/// Builds an [`Event`] from its name, its words and its fields.
///
/// A field is `name = value`, or `name` alone for a variable of that name. The
/// words are a literal, and each field has a placeholder in them. The compiler
/// refuses a field without a placeholder, and a placeholder without a field.
///
/// ```
/// let step_cap = cellgov_diag::event!("step_cap", "max_steps: {max}", max = 40_u64);
/// assert_eq!(step_cap.field("max"), Some(&cellgov_diag::Value::Unsigned(40)));
/// ```
///
/// ```compile_fail
/// let max = 40_u64;
/// cellgov_diag::event!("step_cap", "max_steps: {max}");
/// ```
///
/// ```compile_fail
/// cellgov_diag::event!("step_cap", "max_steps", max = 40_u64);
/// ```
#[macro_export]
macro_rules! event {
    (@value $field:ident) => { $field };
    (@value $field:ident = $value:expr) => { $value };
    ($name:literal, $words:literal $(, $field:ident $(= $value:expr)?)* $(,)?) => {{
        if false {
            // `concat!` stops the words from reading a variable that is no field.
            let _ = ::core::format_args!(
                ::core::concat!($words)
                $(, $field = $crate::event!(@value $field $(= $value)?))*
            );
        }
        $crate::Event {
            name: $name,
            words: $words,
            fields: ::std::vec![$($crate::Field {
                name: ::core::stringify!($field),
                value: $crate::Value::from($crate::event!(@value $field $(= $value)?)),
            }),*],
            rows: ::std::vec::Vec::new(),
        }
    }};
}
