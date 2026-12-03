//! Desktop rule-provider cache layout (DUAL-11-06/07).
//!
//! The desktop core is started with `-d <config dir>`, so mihomo's home
//! directory is exactly the directory that holds the profiles. mihomo caches
//! every downloaded (`type: http`) rule provider as
//! `<home>/rules/<md5(url)>` (`constant.Path.GetPathByHash("rules", url)`),
//! and an explicit `path:` resolves relative to the same home directory.

use infiltrator_contract::profile_configuration::RuleProviderDeclaration;
use std::path::{Path, PathBuf};

/// Directory mihomo uses for downloaded rule-provider files.
pub const PROVIDER_CACHE_DIR_NAME: &str = "rules";

/// mihomo's `GetPathByHash("rules", url)`: the lowercase hex MD5 of the URL.
pub fn provider_cache_file_name(url: &str) -> String {
    format!("{:x}", md5::compute(url.as_bytes()))
}

/// Which real location a candidate path came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProviderSourceKind {
    DeclaredFile,
    KernelCacheFile,
}

/// One on-disk location a provider's rules may live in, in read order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProviderSourceCandidate {
    pub path: PathBuf,
    pub kind: ProviderSourceKind,
}

fn resolve_declared(home: &Path, path: &str) -> PathBuf {
    let declared = Path::new(path);
    if declared.is_absolute() {
        declared.to_path_buf()
    } else {
        home.join(declared)
    }
}

/// On-disk candidates for `declaration`, resolved against the kernel home
/// (`-d <config dir>`, the directory that also holds the profiles).
///
/// An inline provider has no file; a `file`/`http` provider with an explicit
/// `path` reads that path first, then the kernel's `rules/<md5(url)>` cache.
pub fn provider_source_candidates(
    declaration: &RuleProviderDeclaration,
    home: &Path,
) -> Vec<ProviderSourceCandidate> {
    if declaration.is_inline() {
        return Vec::new();
    }
    let mut candidates = Vec::new();
    if let Some(path) = declaration.path.as_deref() {
        candidates.push(ProviderSourceCandidate {
            path: resolve_declared(home, path),
            kind: ProviderSourceKind::DeclaredFile,
        });
    }
    if declaration.is_remote()
        && let Some(url) = declaration.url.as_deref()
    {
        let cached = home
            .join(PROVIDER_CACHE_DIR_NAME)
            .join(provider_cache_file_name(url));
        if !candidates.iter().any(|candidate| candidate.path == cached) {
            candidates.push(ProviderSourceCandidate {
                path: cached,
                kind: ProviderSourceKind::KernelCacheFile,
            });
        }
    }
    candidates
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn declaration(name: &str, value: serde_json::Value) -> RuleProviderDeclaration {
        RuleProviderDeclaration::from_value(name, &value)
    }

    #[test]
    fn cache_name_matches_mihomo_url_hash() {
        // Reference values produced by mihomo's `utils.MakeHash` (hex MD5).
        assert_eq!(
            provider_cache_file_name("https://example.com/ads.mrs"),
            "a14446282dba250d073427778acf560b"
        );
        assert_eq!(
            provider_cache_file_name(
                "https://raw.githubusercontent.com/MetaCubeX/meta-rules-dat/meta/geo/geosite/cn.yaml"
            ),
            "07225f3cebe3fe2955706742c6cbe5b0"
        );
        assert_ne!(
            provider_cache_file_name("https://example.com/ads.mrs"),
            provider_cache_file_name("https://example.com/other.mrs")
        );
    }

    #[test]
    fn candidates_follow_mihomo_resolution_order() {
        let home = Path::new("/kernel");
        let remote = declaration("ads", json!({ "type": "http", "url": "https://e.com/a" }));
        let candidates = provider_source_candidates(&remote, home);
        assert_eq!(candidates.len(), 1);
        assert_eq!(candidates[0].kind, ProviderSourceKind::KernelCacheFile);
        assert_eq!(
            candidates[0].path,
            home.join("rules")
                .join(provider_cache_file_name("https://e.com/a"))
        );

        let with_path = declaration(
            "ads",
            json!({ "type": "http", "url": "https://e.com/a", "path": "cache/ads.yaml" }),
        );
        let candidates = provider_source_candidates(&with_path, home);
        assert_eq!(candidates.len(), 2);
        assert_eq!(candidates[0].kind, ProviderSourceKind::DeclaredFile);
        assert_eq!(candidates[0].path, home.join("cache/ads.yaml"));

        let local = declaration(
            "local",
            json!({ "type": "file", "path": "assets/local.yaml" }),
        );
        let candidates = provider_source_candidates(&local, home);
        assert_eq!(candidates.len(), 1);
        assert_eq!(candidates[0].kind, ProviderSourceKind::DeclaredFile);

        let inline = declaration("inline", json!({ "type": "inline", "payload": ["a.com"] }));
        assert!(provider_source_candidates(&inline, home).is_empty());
    }
}
