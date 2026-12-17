//! Decorate only the endpoint already painted in a live Connections row.
use infiltrator_presentation::connection_search::ConnectionSearchRow;
use nsh_base::theme;
use nsh_core::prelude::*;
use std::ops::Range;

/// Replay the shared endpoint runs only if they reconstruct the exact visible
/// prefix, with no substitutions. Hidden match metadata never enters the row.
pub(super) fn endpoint_ranges(
    endpoint: &str,
    search: Option<&ConnectionSearchRow>,
) -> Vec<Range<usize>> {
    let Some(search) = search else {
        return Vec::new();
    };
    let mut marks = Vec::new();
    let mut remaining = endpoint;
    for run in &search.endpoint {
        let Some(rest) = remaining.strip_prefix(run.text.as_str()) else {
            return Vec::new();
        };
        if run.highlighted && !run.text.is_empty() {
            marks.push(endpoint.len() - remaining.len()..endpoint.len() - rest.len());
        }
        remaining = rest;
    }
    if remaining.is_empty() {
        marks
    } else {
        Vec::new()
    }
}

/// Keep a single paragraph and its original accessible name. Its marked
/// pieces are proper UTF-8 slices; NSH lays them out at UTF-16 span offsets.
pub(super) fn headline(label: String, marks: Vec<Range<usize>>) -> Text {
    if marks.is_empty() {
        return text(label).text_color(|| theme().foreground);
    }
    let mut spans = Vec::with_capacity(marks.len() * 2 + 1);
    let mut offset = 0;
    for range in marks {
        if offset < range.start {
            spans.push(text(label[offset..range.start].to_owned()));
        }
        offset = range.end;
        spans.push(
            text(label[range].to_owned())
                .bg(highlight_fill)
                .text_color(|| highlight_fill().map(|fill| fill.readable_text()))
                .underline(),
        );
    }
    if offset < label.len() {
        spans.push(text(label[offset..].to_owned()));
    }
    text("")
        .label(label)
        .text_color(|| theme().foreground)
        .children(spans)
}

// As on Rules, choose readable ink against the same opaque theme fill.
fn highlight_fill() -> AdaptiveColor {
    theme().primary.map(|color| color.alpha(1.0))
}
