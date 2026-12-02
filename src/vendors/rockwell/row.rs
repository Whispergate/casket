//! Map Rockwell tag metadata onto protocol-neutral [`Row`]s.
//!
//! Everything Rockwell-specific about a tag row lives here: the CIP type word, its decoded type
//! name and dimension label, the module-area category implied by the name suffix, and the
//! index-write rule. Consumers see only [`Row`] plus [`TagRow::indexed_writable`].

use super::driver::{self, LogixTag};
use crate::data::{Access, Row};

/// A mapped tag row plus the Rockwell-only index rule.
pub struct TagRow {
    /// The protocol-neutral row, with `#`, `Type Word`, `Type`, `Dims` and `Category` cells.
    pub row: Row,
    /// True when the tag is one-dimensional, not struct-like, and of a writable scalar type, so
    /// individual elements are addressable and writable. A field of its own, never folded into
    /// the access label.
    pub indexed_writable: bool,
}

/// Access classification for a CIP type word alone, when no tag record is available.
#[must_use]
pub fn access_for_type(cip_type: u16) -> Access {
    if driver::is_writable_type(cip_type) {
        Access::ReadWrite
    } else {
        Access::ReadOnly
    }
}

/// Build the row for one tag. `value` is the decoded live value when one was read.
#[must_use]
pub fn tag_row(tag: &LogixTag, value: Option<&str>) -> TagRow {
    // TODO(access-flags): no per-tag access flag is on the wire today. `enumerate_tags` requests
    // attributes 1 (name) and 2 (type); the authoritative flag is Symbol Object 0x6B instance
    // attribute 10 (0x0A, "external access"), a USINT whose values are 0 = Read/Write,
    // 1 = Reserved, 2 = Read Only, 3 = None (pycomm3 `cip/status_info.py`, `logix_driver.py`).
    // Enabling it means: request attribute 10 as part of the same 0x55 attribute list, require
    // controller revision major >= 18 (pycomm3 `const.py`, "ExternalAccess attributed added in
    // v18"), map 0 -> Some(true), 2 | 3 -> Some(false), 1 or absent -> None, and widen the reply
    // parser by one USINT per symbol. Firmware compatibility is untested: some controllers reject
    // attribute lists they do not expect, which would break tag enumeration on every read. That
    // is why this stays at None until it is proven against real firmware, and why the fallback
    // below is the type word rather than a guess.
    let tag_writable: Option<bool> = None;
    let access = match tag_writable {
        Some(true) => Access::ReadWrite,
        Some(false) => Access::ReadOnly,
        None => access_for_type(tag.tag_type),
    };

    let (type_name, dims) = driver::type_parts(tag.tag_type);
    let indexed_writable = tag.dimensions == 1
        && !driver::is_struct_like(tag.tag_type)
        && driver::is_writable_type(tag.tag_type & !0x6000);

    let row = Row::new(tag.name.clone(), access)
        .with_value(value)
        .with_cell("#", tag.instance_id.to_string())
        .with_cell("Type Word", format!("0x{:04x}", tag.tag_type))
        .with_cell("Type", type_name)
        .with_cell("Dims", dims)
        .with_cell("Category", category(&tag.name));

    TagRow {
        row,
        indexed_writable,
    }
}

/// Module-area class implied by a Logix name suffix, `User` when the name has none.
///
/// `:I<n>` is input data, `:O<n>` output data, `:C<n>` configuration. This is a naming
/// convention, not a permission: it never decides whether a write is allowed.
#[must_use]
pub fn category(name: &str) -> &'static str {
    if let Some(pos) = name.rfind(':') {
        let suffix = &name[pos + 1..];
        let mut chars = suffix.chars();
        let first = chars.next().unwrap_or('_');
        let all_digits = !suffix.is_empty() && chars.all(|c| c.is_ascii_digit());
        if all_digits {
            return match first {
                'I' => "Input",
                'O' => "Output",
                'C' => "Config",
                _ => "User",
            };
        }
    }
    "User"
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tag(name: &str, tag_type: u16) -> LogixTag {
        LogixTag {
            name: name.to_string(),
            tag_type,
            dimensions: driver::symbol_dimensions(tag_type),
            instance_id: 7,
        }
    }

    #[test]
    fn dint_scalar_is_read_write_and_names_its_type() {
        let mapped = tag_row(&tag("Line1_Speed_SP", 0x00c4), Some("1500"));
        assert_eq!(mapped.row.access, Access::ReadWrite);
        assert_eq!(mapped.row.value.as_deref(), Some("1500"));
        assert_eq!(mapped.row.cell("Type"), Some("DINT"));
        assert_eq!(mapped.row.cell("Dims"), Some("-"));
        assert_eq!(mapped.row.cell("Type Word"), Some("0x00c4"));
        assert_eq!(mapped.row.cell("Category"), Some("User"));
        assert!(!mapped.indexed_writable);
    }

    #[test]
    fn dint_array_is_index_writable_but_not_a_plain_write() {
        let mapped = tag_row(&tag("Tank_Levels", 0x26c4), None);
        assert_eq!(mapped.row.cell("Dims"), Some("1D"));
        assert!(mapped.indexed_writable);
        assert!(!mapped.row.has_value());
    }

    #[test]
    fn struct_is_read_only_and_never_index_writable() {
        let mapped = tag_row(&tag("Tank_Config", 0x82a0), None);
        assert_eq!(mapped.row.access, Access::ReadOnly);
        assert!(!mapped.indexed_writable);
    }

    #[test]
    fn module_suffix_gives_category_without_changing_access() {
        let input = tag_row(&tag("Local:1:I0", 0x00c4), None);
        assert_eq!(input.row.cell("Category"), Some("Input"));
        assert_eq!(input.row.access, Access::ReadWrite);
        assert_eq!(category("Local:1:C0"), "Config");
        assert_eq!(category("Local:1:O0"), "Output");
        assert_eq!(category("Program:Main.Tag"), "User");
        assert_eq!(category("Tag:12"), "User");
    }
}
