//
// Copyright (c) 2025-2026 rustmailer.com (https://rustmailer.com)
//
// This file is part of the Bichon Email Archiving Project
//
// This program is free software: you can redistribute it and/or modify
// it under the terms of the GNU Affero General Public License as published by
// the Free Software Foundation, either version 3 of the License, or
// (at your option) any later version.
//
// This program is distributed in the hope that it will be useful,
// but WITHOUT ANY WARRANTY; without even the implied warranty of
// MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the
// GNU Affero General Public License for more details.
//
// You should have received a copy of the GNU Affero General Public License
// along with this program.  If not, see <http://www.gnu.org/licenses/>.

//! CORS policy shared by the community and Pro route trees.
//!
//! The secure default is "no cross-origin access at all". The WebUI is served
//! from the same origin as the API, so it never needs CORS headers — but the
//! browser does send `Origin` on same-origin non-GET requests, and a strict
//! CORS layer would reject those. [`SameOriginPassthrough`] therefore removes
//! the header for requests that came from the app's own origin, before
//! [`cors_middleware`] sees them. Requests from anywhere else are checked
//! against `BICHON_CORS_ORIGINS`.

use std::collections::HashSet;

use bichon_core::settings::cli::SETTINGS;
use poem::http::{header, HeaderName, Method};
use poem::middleware::{Cors, Middleware};
use poem::{Endpoint, IntoResponse, Request, Response, Result};

use crate::common::timeout::TIMEOUT_HEADER;

/// Build the CORS layer.
///
/// - No configured origins: cross-origin requests are rejected outright.
/// - Otherwise: only exact matches are allowed, and only they may carry
///   credentials. The request `Origin` is echoed back for those matches; it is
///   never reflected for an origin that is not on the list.
/// - Debug builds additionally accept loopback origins so the Vite dev server
///   (`localhost:5173` and friends) works without configuring CORS. Release
///   builds never do; a remote site cannot forge a loopback `Origin`.
pub fn cors_middleware(origins: Option<HashSet<String>>, max_age: i32) -> Cors {
    let origins: Vec<String> = origins.unwrap_or_default().into_iter().collect();
    if origins.is_empty() {
        tracing::info!(
            "BICHON_CORS_ORIGINS is not set: cross-origin API access is disabled"
        );
    } else {
        tracing::debug!("CORS: allowed origins = {:?}", origins);
    }
    let allow_dev_loopback = cfg!(debug_assertions);
    if allow_dev_loopback {
        tracing::info!(
            "debug build: loopback origins are allowed (Vite dev server support)"
        );
    }

    let allow_credentials = !origins.is_empty();
    Cors::new()
        .allow_origins_fn(move |origin| {
            let allowed = origins.iter().any(|allowed| allowed == origin)
                || (allow_dev_loopback && is_loopback_origin(origin));
            if !allowed {
                tracing::debug!(
                    origin,
                    "CORS: origin rejected; if this is your WebUI behind a proxy that rewrites Host, \
                     set BICHON_PUBLIC_URL or list the origin in BICHON_CORS_ORIGINS"
                );
            }
            allowed
        })
        .allow_credentials(allow_credentials)
        .allow_methods(&[
            Method::GET,
            Method::POST,
            Method::PUT,
            Method::DELETE,
            Method::OPTIONS,
            Method::HEAD,
            Method::PATCH,
        ])
        .allow_headers(vec!["Content-Type", "Authorization", TIMEOUT_HEADER])
        .expose_headers(vec!["Accept"])
        .max_age(max_age)
}

/// Removes the `Origin` header from same-origin requests so the CORS layer
/// treats them as non-CORS requests. Without this, a strict CORS policy would
/// reject the WebUI's own POST/PUT/DELETE requests, which browsers mark with
/// `Origin` even though no cross-origin access is involved.
pub struct SameOriginPassthrough {
    public_origin: Option<(String, String)>,
}

impl SameOriginPassthrough {
    /// Use the configured public URL as an additional self-origin. This covers
    /// reverse proxies that rewrite `Host` to an internal address while
    /// forwarding (or not forwarding) `X-Forwarded-Host`.
    pub fn from_settings() -> Self {
        Self::new(&SETTINGS.bichon_public_url)
    }

    pub fn new(public_url: &str) -> Self {
        let public_origin = public_url.trim().split_once("://").and_then(|(scheme, rest)| {
            let authority = rest.split('/').next().unwrap_or("").trim();
            if authority.is_empty() {
                None
            } else {
                Some((scheme.to_ascii_lowercase(), authority.to_ascii_lowercase()))
            }
        });
        Self { public_origin }
    }

    fn is_same_origin(&self, req: &Request) -> bool {
        let Some(origin) = req.headers().get(header::ORIGIN).and_then(|v| v.to_str().ok()) else {
            return false;
        };
        let Some((scheme, authority)) = origin.split_once("://") else {
            // "null" (sandboxed documents) and malformed values are never
            // treated as self.
            return false;
        };
        let scheme = scheme.to_ascii_lowercase();

        // Browsers compute `Sec-Fetch-Site` from the page origin and the
        // request URL; pages cannot set it. `same-origin` therefore proves
        // the request came from our own WebUI even when a reverse proxy
        // rewrites `Host` and forwards no `X-Forwarded-Host` (the common
        // Docker + nginx default, where `proxy_pass` sets Host to the
        // upstream container name). Older browsers without Fetch Metadata
        // still fall through to the Host checks below.
        if req
            .headers()
            .get(HeaderName::from_static("sec-fetch-site"))
            .and_then(|v| v.to_str().ok())
            .is_some_and(|site| site.eq_ignore_ascii_case("same-origin"))
        {
            return true;
        }

        let forwarded_host = HeaderName::from_static("x-forwarded-host");
        let candidates = [
            req.headers().get(header::HOST).and_then(|v| v.to_str().ok()),
            req.headers().get(&forwarded_host).and_then(|v| v.to_str().ok()),
            // HTTP/2 carries the authority in the request URI, not as a Host
            // header. A browser talking HTTP/2 directly (built-in TLS or an
            // h2-terminating proxy) would otherwise fail the Host check.
            req.uri().authority().map(|a| a.as_str()),
            req.original_uri().authority().map(|a| a.as_str()),
        ];
        if candidates
            .into_iter()
            .flatten()
            .any(|host| authority_matches(&scheme, authority, host))
        {
            return true;
        }

        // Referer fallback for clients without Fetch Metadata. Bichon serves
        // `Referrer-Policy: no-referrer`, so browsers usually omit it, but a
        // proxy may forward it; a cross-site page cannot forge it.
        if let Some(referer) = req.headers().get(header::REFERER).and_then(|v| v.to_str().ok()) {
            if let Some((ref_scheme, ref_rest)) = referer.split_once("://") {
                let ref_authority = ref_rest.split('/').next().unwrap_or("");
                if ref_scheme.eq_ignore_ascii_case(&scheme)
                    && normalize(&scheme, authority) == normalize(&scheme, ref_authority)
                {
                    return true;
                }
            }
        }

        match &self.public_origin {
            Some((public_scheme, public_authority)) => {
                public_scheme == &scheme
                    && normalize(&scheme, authority) == normalize(&scheme, public_authority)
            }
            None => false,
        }
    }
}

/// True for `http(s)://localhost[:port]`, `http(s)://127.0.0.1[:port]`,
/// `http(s)://[::1][:port]` and `*.localhost`. Used only in debug builds, to
/// let the Vite dev server talk to the API without a CORS entry.
fn is_loopback_origin(origin: &str) -> bool {
    let Some((scheme, rest)) = origin.split_once("://") else {
        return false;
    };
    if !matches!(scheme.to_ascii_lowercase().as_str(), "http" | "https") {
        return false;
    }
    let authority = rest.trim_end_matches('/');
    let host = if let Some(stripped) = authority.strip_prefix('[') {
        stripped.split(']').next().unwrap_or("")
    } else {
        match authority.rsplit_once(':') {
            Some((host, port)) if !port.is_empty() && port.chars().all(|c| c.is_ascii_digit()) => {
                host
            }
            _ => authority,
        }
    };
    let host = host.to_ascii_lowercase();
    host == "localhost"
        || host == "127.0.0.1"
        || host == "::1"
        || host.ends_with(".localhost")
}

fn authority_matches(scheme: &str, origin_authority: &str, candidate: &str) -> bool {
    // `X-Forwarded-Host` may contain a comma-separated chain; the first entry
    // is the client-facing host.
    let candidate = candidate.split(',').next().unwrap_or("").trim();
    !candidate.is_empty() && normalize(scheme, origin_authority) == normalize(scheme, candidate)
}

/// Lower-case the authority and drop the scheme's default port so that
/// `https://example.com`, `https://example.com:443` and a `Host` header of
/// `example.com` all compare equal.
fn normalize(scheme: &str, authority: &str) -> String {
    let mut authority = authority.trim().trim_end_matches('/').to_ascii_lowercase();
    let default_port = match scheme {
        "https" => Some(":443"),
        "http" => Some(":80"),
        _ => None,
    };
    if let Some(port) = default_port {
        if let Some(stripped) = authority.strip_suffix(port) {
            authority = stripped.to_string();
        }
    }
    authority
}

impl<E: Endpoint> Middleware<E> for SameOriginPassthrough {
    type Output = SameOriginPassthroughEndpoint<E>;

    fn transform(&self, ep: E) -> Self::Output {
        SameOriginPassthroughEndpoint {
            inner: ep,
            public_origin: self.public_origin.clone(),
        }
    }
}

pub struct SameOriginPassthroughEndpoint<E> {
    inner: E,
    public_origin: Option<(String, String)>,
}

impl<E: Endpoint> Endpoint for SameOriginPassthroughEndpoint<E> {
    type Output = Response;

    async fn call(&self, mut req: Request) -> Result<Self::Output> {
        let passthrough = SameOriginPassthrough {
            public_origin: self.public_origin.clone(),
        };
        if passthrough.is_same_origin(&req) {
            req.headers_mut().remove(header::ORIGIN);
        }
        self.inner.call(req).await.map(IntoResponse::into_response)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn same_origin(public_url: &str, origin: &str, host: Option<&str>, forwarded: Option<&str>) -> bool {
        let mut builder = Request::builder()
            .uri_str("/")
            .header(header::ORIGIN, origin);
        if let Some(host) = host {
            builder = builder.header(header::HOST, host);
        }
        if let Some(forwarded) = forwarded {
            builder = builder.header("x-forwarded-host", forwarded);
        }
        SameOriginPassthrough::new(public_url).is_same_origin(&builder.finish())
    }

    #[test]
    fn host_authority_is_self() {
        assert!(same_origin("http://localhost:15630", "http://127.0.0.1:15630", Some("127.0.0.1:15630"), None));
        assert!(same_origin("http://localhost:15630", "https://archive.example.com", Some("archive.example.com"), None));
        assert!(!same_origin("http://localhost:15630", "https://evil.example", Some("archive.example.com"), None));
    }

    #[test]
    fn default_ports_are_normalized() {
        assert!(same_origin("http://localhost", "https://archive.example.com", Some("archive.example.com:443"), None));
        assert!(same_origin("http://localhost", "http://archive.example.com", Some("archive.example.com:80"), None));
        assert!(!same_origin("http://localhost", "https://archive.example.com", Some("archive.example.com:80"), None));
    }

    #[test]
    fn forwarded_host_and_public_url_are_accepted() {
        assert!(same_origin("http://localhost", "https://archive.example.com", Some("10.0.0.5:15630"), Some("archive.example.com")));
        assert!(same_origin("https://archive.example.com", "https://archive.example.com", Some("10.0.0.5:15630"), None));
        assert!(!same_origin("https://archive.example.com", "http://archive.example.com", Some("10.0.0.5:15630"), None));
    }

    #[test]
    fn loopback_origins_are_recognised_precisely() {
        for origin in [
            "http://localhost:5173",
            "https://localhost",
            "http://127.0.0.1:4173",
            "http://[::1]:5173",
            "http://vite.localhost:5173",
        ] {
            assert!(is_loopback_origin(origin), "{origin} must be loopback");
        }
        for origin in [
            "https://app.example",
            "http://localhost.evil.com",
            "http://10.0.0.5:5173",
            "http://evil.example:5173",
            "file://localhost/x",
        ] {
            assert!(!is_loopback_origin(origin), "{origin} must not be loopback");
        }
    }

    #[test]
    fn null_and_malformed_origins_are_not_self() {
        assert!(!same_origin("http://localhost", "null", Some("archive.example.com"), None));
        assert!(!same_origin("http://localhost", "archive.example.com", Some("archive.example.com"), None));
    }

    #[test]
    fn http2_uri_authority_is_self_without_host_header() {
        let req = Request::builder()
            .method(Method::POST)
            .uri_str("https://archive.example.com/api/login")
            .header(header::ORIGIN, "https://archive.example.com")
            .finish();
        assert!(
            SameOriginPassthrough::new("http://localhost:15630").is_same_origin(&req),
            "HTTP/2 requests have no Host header; the :authority in the URI must count"
        );
        // An Origin that is not the URI authority is still cross-origin.
        let evil = Request::builder()
            .method(Method::POST)
            .uri_str("https://archive.example.com/api/login")
            .header(header::ORIGIN, "https://evil.example")
            .finish();
        assert!(!SameOriginPassthrough::new("http://localhost:15630").is_same_origin(&evil));
    }

    #[test]
    fn fetch_metadata_same_origin_survives_a_rewritten_host() {
        // Docker + nginx default: proxy_pass rewrites Host to the upstream
        // container name and forwards no X-Forwarded-Host.
        let builder = |fetch_site: &str| {
            Request::builder()
                .method(Method::POST)
                .uri_str("/api/login")
                .header(header::ORIGIN, "https://archive.example.com")
                .header(header::HOST, "bichon:15630")
                .header("sec-fetch-site", fetch_site)
                .finish()
        };
        let passthrough = SameOriginPassthrough::new("http://localhost:15630");
        assert!(
            passthrough.is_same_origin(&builder("same-origin")),
            "a browser-certified same-origin request must pass despite the rewritten Host"
        );
        assert!(
            !passthrough.is_same_origin(&builder("cross-site")),
            "cross-site requests must stay rejected"
        );
        assert!(
            !passthrough.is_same_origin(&builder("same-site")),
            "same-site is not same-origin"
        );
    }

    #[test]
    fn referer_origin_matches_origin_but_cross_site_referer_does_not() {
        let build = |referer: &str| {
            Request::builder()
                .method(Method::POST)
                .uri_str("/api/login")
                .header(header::ORIGIN, "https://archive.example.com")
                .header(header::HOST, "bichon:15630")
                .header(header::REFERER, referer)
                .finish()
        };
        let passthrough = SameOriginPassthrough::new("http://localhost:15630");
        assert!(passthrough.is_same_origin(&build("https://archive.example.com/login")));
        assert!(!passthrough.is_same_origin(&build("https://evil.example/archive.example.com")));
        assert!(!passthrough.is_same_origin(&build("http://archive.example.com/login")));
    }
}
