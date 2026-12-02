//! Protocol-neutral rows for presenting device data.
//!
//! A [`Row`] carries only what every protocol can produce: a label, an optional value, a
//! three-state access classification, and zero or more vendor metadata cells. Column widths,
//! padding, colour and glyph choices belong to the consumer, never to this module.
//!
//! This is the seam between a vendor driver and any surface that displays it: a CLI table, a TUI
//! pane and a web table all consume the same [`Row`] and decide only how to draw it.

/// Whether the device will accept a write for an item.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Access {
    /// The item exists and cannot be written.
    ReadOnly,
    /// The item can be written.
    ReadWrite,
    /// No authoritative source reported access, so no claim is made.
    #[default]
    Unknown,
}

impl Access {
    /// Short label for table output.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::ReadWrite => "RW",
            Self::ReadOnly => "RO",
            Self::Unknown => "?",
        }
    }
}

/// A vendor-specific extra column, identified by label so consumers can place or skip it.
///
/// The label is part of the contract between a vendor mapping and a surface: a surface asks for
/// `Type Word` or `Dims` by name and gets nothing if the protocol has no such concept.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cell {
    /// Column name, e.g. `Type Word`, `Dims`, `Category`.
    pub label: &'static str,
    /// Rendered text; empty is a legitimate value for an inapplicable cell.
    pub text: String,
}

impl Cell {
    #[must_use]
    pub fn new(label: &'static str, text: impl Into<String>) -> Self {
        Self {
            label,
            text: text.into(),
        }
    }
}

/// One displayable item from any protocol: a tag, a register, a node, a variable.
///
/// `value: None` is the single "no value" sentinel. The producer decides that nothing was read
/// (no live sample, undecodable type, withheld by policy) and each surface chooses its own glyph
/// for it; no surface may invent a second sentinel string.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    /// Primary identifier: tag path, register address, node id.
    pub label: String,
    /// Live value when one was read. `None` means "no value", never an empty string.
    pub value: Option<String>,
    /// Write permission as reported or inferred, `Unknown` when no source exists.
    pub access: Access,
    /// Vendor cells in producer order, e.g. `#`, `Type Word`, `Dims`, `Category`.
    pub meta: Vec<Cell>,
}

impl Row {
    #[must_use]
    pub fn new(label: impl Into<String>, access: Access) -> Self {
        Self {
            label: label.into(),
            value: None,
            access,
            meta: Vec::new(),
        }
    }

    #[must_use]
    pub fn with_value(mut self, value: Option<impl Into<String>>) -> Self {
        self.value = value.map(Into::into);
        self
    }

    #[must_use]
    pub fn with_cell(mut self, label: &'static str, text: impl Into<String>) -> Self {
        self.meta.push(Cell::new(label, text));
        self
    }

    /// The text of the vendor cell with this label, if the producer supplied one.
    #[must_use]
    pub fn cell(&self, label: &str) -> Option<&str> {
        self.meta
            .iter()
            .find(|cell| cell.label == label)
            .map(|cell| cell.text.as_str())
    }

    /// The value, or the caller's placeholder when no value was read.
    #[must_use]
    pub fn value_or<'a>(&'a self, placeholder: &'a str) -> &'a str {
        self.value.as_deref().unwrap_or(placeholder)
    }

    /// Whether a live value was read.
    #[must_use]
    pub const fn has_value(&self) -> bool {
        self.value.is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn access_labels_are_stable() {
        assert_eq!(Access::ReadWrite.label(), "RW");
        assert_eq!(Access::ReadOnly.label(), "RO");
        assert_eq!(Access::Unknown.label(), "?");
        assert_eq!(Access::default(), Access::Unknown);
    }

    #[test]
    fn absent_value_is_none_and_never_an_empty_string() {
        let row = Row::new("Tank_01.Level", Access::ReadOnly);
        assert!(!row.has_value());
        assert_eq!(row.value_or("-"), "-");
        let read = row.with_value(Some("42.5"));
        assert!(read.has_value());
        assert_eq!(read.value_or("-"), "42.5");
    }

    #[test]
    fn metadata_cells_are_looked_up_by_label() {
        let row = Row::new("x", Access::Unknown)
            .with_cell("Type Word", "0x00c4")
            .with_cell("Dims", "-");
        assert_eq!(row.cell("Type Word"), Some("0x00c4"));
        assert_eq!(row.cell("Dims"), Some("-"));
        assert_eq!(row.cell("Category"), None);
    }
}
