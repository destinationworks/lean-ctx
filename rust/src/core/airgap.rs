// SPDX-License-Identifier: Apache-2.0
//! Air-gapped build policy of the `destinationworks/lean-ctx` fork.
//!
//! This build makes no network connection to a remote host on its own
//! account: no telemetry, no update or version checks, no model, catalog or
//! pricing downloads, no Cloud/Hive. Every code path that would open an
//! outbound connection of that kind asks [`check_url`] first, and the
//! guard tests at the bottom fail if one of those paths is compiled back in
//! or switched on.

use super::cloud_gate::is_loopback;

/// Whether this build is air-gapped (always, in this fork).
pub const ENABLED: bool = super::integrity::AIRGAPPED_BUILD;

/// The refusal printed or returned by every blocked egress path.
pub fn refusal(what: &str) -> String {
    format!("{what} is disabled in the destinationworks air-gapped build (no network egress)")
}

/// Allow a connection only to this machine (loopback); refuse every remote
/// host. Loopback stays open so local staging and the test suite work.
pub fn check_url(url: &str, what: &str) -> Result<(), String> {
    if !ENABLED || is_loopback(url) {
        Ok(())
    } else {
        Err(refusal(what))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn remote_hosts_are_refused_and_loopback_is_allowed() {
        assert!(ENABLED);
        for url in [
            "https://github.com/yvgude/lean-ctx/releases/download/models/triage-v1.onnx",
            "https://api.github.com/repos/x/y/releases/latest",
            "https://cloud.leanctx.com/api/v1/x",
            "https://huggingface.co/model.onnx",
            "https://openrouter.ai/api/v1/models",
            "http://192.168.1.10:8080/x",
            "http://localhost.evil.example/x",
        ] {
            assert!(check_url(url, "test").is_err(), "{url} must be refused");
        }
        for url in [
            "http://127.0.0.1:8080/x",
            "http://localhost:9/x",
            "http://[::1]:80/x",
        ] {
            assert!(check_url(url, "test").is_ok(), "{url} must be allowed");
        }
    }

    // ---- Guard tests: fail if an egress path is compiled in or enabled ----

    #[test]
    fn cloud_and_hive_stay_off() {
        assert!(!crate::core::cloud_gate::CLOUD_AVAILABLE);
        assert!(!crate::core::cloud_gate::available_locally());
        assert!(!crate::core::cloud_gate::available_for(
            "https://cloud.leanctx.com"
        ));
        assert!(!crate::core::cloud_gate::available_for(
            "http://127.0.0.1:1"
        ));
    }

    #[test]
    fn update_scheduler_is_off() {
        assert!(crate::core::update_scheduler::install_schedule(24).is_err());
    }

    #[test]
    fn default_features_are_slim_in_both_manifests() {
        for (name, manifest) in [
            ("rust/Cargo.toml", include_str!("../../Cargo.toml")),
            (
                "rust/crates/lean-ctx/Cargo.toml",
                include_str!("../../crates/lean-ctx/Cargo.toml"),
            ),
        ] {
            let start = manifest
                .find("\ndefault = [")
                .unwrap_or_else(|| panic!("{name}: no default feature list"));
            let body = &manifest[start..];
            let list = &body[..body.find(']').expect("unterminated default list")];
            let features: Vec<&str> = list
                .lines()
                .map(|l| l.split('#').next().unwrap_or("").trim())
                .filter_map(|l| l.strip_prefix('"').and_then(|l| l.split('"').next()))
                .collect();
            assert_eq!(
                features,
                ["tree-sitter"],
                "{name}: default build must stay slim"
            );
        }
    }

    /// Source guard: the files that carried phone-home traffic must not call
    /// an HTTP client any more. A merge from upstream that reintroduces a
    /// call fails here instead of silently shipping egress.
    #[test]
    fn disabled_modules_contain_no_http_client_calls() {
        const FORBIDDEN: &[&str] = &[
            "ureq::get(",
            "ureq::post(",
            "ureq::put(",
            "ureq::Agent",
            "https_agent()",
            "ureq_agent(",
            "reqwest::Client::new",
            "reqwest::Client::builder",
            "reqwest::get(",
            "TcpStream::connect",
        ];
        let modules = [
            (
                "telemetry_transport.rs",
                include_str!("../telemetry_transport.rs"),
            ),
            (
                "core/updater/github_api.rs",
                include_str!("updater/github_api.rs"),
            ),
            ("core/version_check.rs", include_str!("version_check.rs")),
            ("core/web/fetch.rs", include_str!("web/fetch.rs")),
            (
                "core/embeddings/download.rs",
                include_str!("embeddings/download.rs"),
            ),
            (
                "core/update_scheduler.rs",
                include_str!("update_scheduler.rs"),
            ),
            (
                "core/telemetry_consent.rs",
                include_str!("telemetry_consent.rs"),
            ),
            ("core/cloud_gate.rs", include_str!("cloud_gate.rs")),
        ];
        for (name, source) in modules {
            let production = source.split("#[cfg(test)]").next().unwrap_or(source);
            for pattern in FORBIDDEN {
                let hits: Vec<&str> = production
                    .lines()
                    .filter(|l| l.contains(pattern) && !l.trim_start().starts_with("//"))
                    .collect();
                assert!(hits.is_empty(), "{name} calls `{pattern}`: {hits:?}");
            }
        }
    }

    /// The origin line must identify the fork, never claim an official build.
    #[test]
    fn build_identity_is_the_airgapped_fork() {
        let line = crate::core::integrity::origin_line();
        assert!(
            line.contains(crate::core::integrity::AIRGAPPED_ORIGIN_MARKER),
            "{line}"
        );
        assert!(!line.contains("(official,"), "{line}");
    }
}
