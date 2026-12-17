//! One match and text presentation fold for live and projected connection facts.
use infiltrator_domain::connection_view::display_endpoint;
use infiltrator_domain::connection_view::{self, ConnectionView};
use zhuge_ui_core::text::{CaseSensitivity, SearchTextRun, project_text_runs};

/// Immutable search decision and highlighted original text for one connection row.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConnectionSearchRow {
    pub visible: bool,
    pub endpoint: Vec<SearchTextRun>,
    pub process_name: Vec<SearchTextRun>,
    pub process_rule: Vec<SearchTextRun>,
    /// Original matching observation, including metadata absent from the normal headline.
    pub matched_term: Vec<SearchTextRun>,
}

pub fn project_search_row<C: ConnectionView>(row: &C, query: &str) -> ConnectionSearchRow {
    let query = query.trim();
    let endpoint = display_endpoint(
        connection_view::connection_host(row),
        row.view_destination_port(),
    );
    let process = connection_view::process_display_name(row.view_process_path());
    let process_rule = if row.view_rule().is_empty() {
        process.clone()
    } else {
        format!("{process} · {}", row.view_rule())
    };
    let matched = connection_view::matching_term(row, query);
    let endpoint = project_text_runs(&endpoint, query, CaseSensitivity::UnicodeInsensitive);
    let process_rule = project_text_runs(&process_rule, query, CaseSensitivity::UnicodeInsensitive);
    // A pasted display endpoint can span the host and port, which the
    // legacy metadata fold searches as independent fields. Count the
    // displayed match on the same row, not as a second result.
    let endpoint_matches = endpoint.iter().any(|run| run.highlighted);
    let visible = query.is_empty() || endpoint_matches || matched.is_some();
    let matched_term = if endpoint_matches || process_rule.iter().any(|run| run.highlighted) {
        Vec::new()
    } else {
        matched
            .map(|term| project_text_runs(term, query, CaseSensitivity::UnicodeInsensitive))
            .unwrap_or_default()
    };
    ConnectionSearchRow {
        visible,
        endpoint,
        process_name: project_text_runs(&process, query, CaseSensitivity::UnicodeInsensitive),
        process_rule,
        matched_term,
    }
}
