//! Other applications' search results, as provider-agnostic launcher data.
//!
//! Search providers are discovered and called by a platform backend: on Linux
//! that is `compass-search-provider` over the session bus, which this crate
//! cannot depend on. The types here are the part every platform and the UI can
//! share. Provider results stay separate from root-search hits: they carry no
//! score and are never interleaved into ranking.

use serde::{Deserialize, Serialize};

/// One application that answered a search.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SearchProvider {
    /// Stable provider id, the `.search-provider.ini` file name without its
    /// suffix. Activation names the provider by this.
    pub id: String,
    /// Human-readable name for a section heading.
    pub name: String,
    /// The application's desktop file id, when its description names one.
    pub desktop_id: Option<String>,
}

/// One result a provider returned, without a score: providers return their own
/// order, and Compass does not rank them against local results.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProviderResult {
    /// Provider-local result id. Passed back to activate this result.
    pub id: String,
    /// Primary line of the row.
    pub name: String,
    /// Secondary line, when the provider sent one.
    pub description: Option<String>,
}

/// One provider's non-empty answer to a query.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProviderResults {
    /// Who answered.
    pub provider: SearchProvider,
    /// Results in the provider's own order.
    pub results: Vec<ProviderResult>,
}

impl SearchProvider {
    /// A provider's display name from its desktop id, or its id when it has
    /// none. The desktop id's `.desktop` suffix is not part of a name.
    #[must_use]
    pub fn display_name(id: &str, desktop_id: Option<&str>) -> String {
        desktop_id
            .map(|desktop| desktop.strip_suffix(".desktop").unwrap_or(desktop))
            .filter(|name| !name.is_empty())
            .unwrap_or(id)
            .to_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn provider_names_prefer_the_desktop_id_without_its_suffix() {
        assert_eq!(
            SearchProvider::display_name("org.tunaos.letters", Some("org.tunaos.letters.desktop")),
            "org.tunaos.letters"
        );
        assert_eq!(
            SearchProvider::display_name("org.tunaos.letters", None),
            "org.tunaos.letters"
        );
        assert_eq!(
            SearchProvider::display_name("org.tunaos.letters", Some(".desktop")),
            "org.tunaos.letters"
        );
    }

    #[test]
    fn provider_results_round_trip_through_the_wire_shape() {
        let results = ProviderResults {
            provider: SearchProvider {
                id: "letters".to_owned(),
                name: "Letters".to_owned(),
                desktop_id: Some("org.tunaos.letters.desktop".to_owned()),
            },
            results: vec![ProviderResult {
                id: "doc-1".to_owned(),
                name: "Quarterly report".to_owned(),
                description: Some("~/Documents/report.odt".to_owned()),
            }],
        };
        let json = serde_json::to_string(&results).unwrap();
        assert_eq!(
            serde_json::from_str::<ProviderResults>(&json).unwrap(),
            results
        );
    }
}
