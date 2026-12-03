//! Explicit top-level layout policy for the neutral YAML formatter.
//!
//! The formatter must never invent an engine-specific key order. A caller
//! either asks it to preserve the document's physical top-level order or
//! supplies the exact order owned by the target adapter.

/// Which top-level key order the formatter applies.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum YamlLayoutPolicy {
    /// Keep every top-level block in the order it already appears.
    PreserveTopLevelOrder,
    /// Move known top-level keys into the supplied canonical order; keys
    /// outside that table keep their relative order after the known ones.
    ReorderTopLevelKeys(&'static [&'static str]),
}
