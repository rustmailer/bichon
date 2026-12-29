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

use crate::{
    raise_error,
    {
        error::{code::ErrorCode, BichonResult},
        imap::session::SessionStream,
        settings::runtime,
    },
};
use rustls::{
    client::danger::{ServerCertVerified, ServerCertVerifier},
    pki_types::CertificateDer,
    ClientConfig, RootCertStore,
};
use std::{
    io::BufReader,
    path::Path,
    sync::{Arc, LazyLock, RwLock},
    time::{Duration, Instant, SystemTime},
};

/// Upper bound for one custom CA file. Real enterprise bundles are a few
/// hundred KiB at most; this only stops a misconfigured path from making every
/// IMAP connection read a huge file.
const CA_BUNDLE_MAX_BYTES: u64 = 4 * 1024 * 1024;

/// The platform trust store can change outside the process (MDM policy,
/// package upgrades). Re-read it at most this often; custom bundles are
/// invalidated by their metadata instead.
const SYSTEM_CA_CACHE_TTL: Duration = Duration::from_secs(300);

/// Certificate counts reported for the currently configured IMAP trust
/// settings. `None` means that source is not configured. The CA path may be a
/// PEM bundle or a directory of PEM files.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct TrustProbe {
    pub ca_path_certificates: Option<u32>,
    pub system_ca_certificates: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct TrustSettings {
    ca_path: Option<String>,
    use_system_ca: bool,
}

struct BuiltTrust {
    roots: RootCertStore,
    probe: TrustProbe,
}

impl std::fmt::Debug for BuiltTrust {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("BuiltTrust")
            .field("probe", &self.probe)
            .finish_non_exhaustive()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum PathStamp {
    File {
        len: u64,
        modified: Option<SystemTime>,
    },
    /// Fingerprint of the directory contents. It changes when a CA file is
    /// added, removed or replaced, so a configured directory does not need a
    /// TTL to pick up rotation.
    Directory { digest: u64 },
}

struct CachedTrust {
    settings: TrustSettings,
    stamp: Option<PathStamp>,
    built_at: Instant,
    trust: Arc<BuiltTrust>,
}

static TRUST_CACHE: LazyLock<RwLock<Option<CachedTrust>>> = LazyLock::new(|| RwLock::new(None));

fn current_settings() -> TrustSettings {
    TrustSettings {
        ca_path: runtime::imap_ca_path(),
        use_system_ca: runtime::imap_use_system_ca(),
    }
}

fn path_stamp(path: &Path) -> Option<PathStamp> {
    let meta = std::fs::metadata(path).ok()?;
    if meta.is_file() {
        return Some(PathStamp::File {
            len: meta.len(),
            modified: meta.modified().ok(),
        });
    }
    if !meta.is_dir() {
        return None;
    }

    use std::hash::{Hash, Hasher};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    let mut entries: Vec<_> = std::fs::read_dir(path)
        .ok()?
        .filter_map(|entry| entry.ok())
        .collect();
    entries.sort_by_key(|entry| entry.file_name());
    for entry in entries {
        let Ok(meta) = std::fs::metadata(entry.path()) else {
            continue;
        };
        if !meta.is_file() {
            continue;
        }
        entry.file_name().hash(&mut hasher);
        meta.len().hash(&mut hasher);
        meta.modified().ok().hash(&mut hasher);
    }
    Some(PathStamp::Directory {
        digest: hasher.finish(),
    })
}

fn read_certificate_file(
    path: &Path,
    meta: &std::fs::Metadata,
    require_at_least_one: bool,
) -> Result<Vec<CertificateDer<'static>>, String> {
    if meta.len() > CA_BUNDLE_MAX_BYTES {
        return Err(format!(
            "file is larger than {} MiB: {}",
            CA_BUNDLE_MAX_BYTES / (1024 * 1024),
            path.display()
        ));
    }
    let data = std::fs::read(path).map_err(|e| format!("cannot read '{}': {e}", path.display()))?;
    let mut reader = BufReader::new(data.as_slice());
    let mut certs = Vec::new();
    for item in rustls_pemfile::certs(&mut reader) {
        certs.push(item.map_err(|e| format!("invalid PEM in '{}': {e}", path.display()))?);
    }
    if require_at_least_one && certs.is_empty() {
        return Err(format!("no certificates found in '{}'", path.display()));
    }
    Ok(certs)
}

fn parse_ca_directory(dir: &Path) -> Result<Vec<CertificateDer<'static>>, String> {
    let entries = std::fs::read_dir(dir)
        .map_err(|e| format!("cannot read directory '{}': {e}", dir.display()))?;
    let mut files = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for entry in entries {
        let entry = entry.map_err(|e| format!("cannot read directory '{}': {e}", dir.display()))?;
        let path = entry.path();
        let meta = match std::fs::metadata(&path) {
            Ok(meta) => meta,
            Err(error) => {
                tracing::warn!("custom CA directory: skipping '{}': {error}", path.display());
                continue;
            }
        };
        if !meta.is_file() {
            continue;
        }
        // Setups like /etc/ssl/certs contain symlinks to the same file;
        // count each target once.
        let identity = std::fs::canonicalize(&path).unwrap_or_else(|_| path.clone());
        if !seen.insert(identity) {
            continue;
        }
        files.push((path, meta));
    }
    files.sort_by(|left, right| left.0.cmp(&right.0));

    let mut certs = Vec::new();
    for (path, meta) in files {
        let found = read_certificate_file(&path, &meta, false)?;
        if found.is_empty() {
            tracing::debug!(
                "custom CA directory: '{}' contains no certificates",
                path.display()
            );
            continue;
        }
        certs.extend(found);
    }
    if certs.is_empty() {
        return Err(format!(
            "no certificates found in directory '{}'",
            dir.display()
        ));
    }
    Ok(certs)
}

fn parse_ca_bundle(path: &Path) -> Result<Vec<CertificateDer<'static>>, String> {
    if !path.is_absolute() {
        return Err(format!(
            "custom CA path must be absolute: {}",
            path.display()
        ));
    }
    let meta = std::fs::metadata(path)
        .map_err(|e| format!("cannot read '{}': {e}", path.display()))?;
    if meta.is_dir() {
        return parse_ca_directory(path);
    }
    if !meta.is_file() {
        return Err(format!(
            "not a regular file or directory: {}",
            path.display()
        ));
    }
    read_certificate_file(path, &meta, true)
}

fn build_trust(settings: &TrustSettings) -> Result<BuiltTrust, String> {
    // The bundled Mozilla roots stay in place as the baseline. Custom and
    // platform roots are additive: an enterprise deployment should never lose
    // the public roots it already relied on.
    let mut roots = RootCertStore {
        roots: webpki_roots::TLS_SERVER_ROOTS.into(),
    };

    let system_ca_certificates = if settings.use_system_ca {
        let result = rustls_native_certs::load_native_certs();
        for error in &result.errors {
            tracing::warn!("system CA store: {error}");
        }
        let (added, ignored) = roots.add_parsable_certificates(result.certs);
        if ignored > 0 {
            tracing::warn!("system CA store: {ignored} certificates ignored");
        }
        if added == 0 {
            let detail = result
                .errors
                .first()
                .map(|e| format!(": {e}"))
                .unwrap_or_default();
            return Err(format!(
                "no usable certificates in the system trust store{detail}"
            ));
        }
        Some(added as u32)
    } else {
        None
    };

    let ca_path_certificates = if let Some(path) = settings.ca_path.as_deref() {
        let certs = parse_ca_bundle(Path::new(path))?;
        let (added, ignored) = roots.add_parsable_certificates(certs);
        if ignored > 0 {
            tracing::warn!("custom CA path '{path}': {ignored} certificates ignored");
        }
        if added == 0 {
            return Err(format!("no usable certificates in '{path}'"));
        }
        Some(added as u32)
    } else {
        None
    };

    Ok(BuiltTrust {
        roots,
        probe: TrustProbe {
            ca_path_certificates,
            system_ca_certificates,
        },
    })
}

fn cached_trust_for(settings: TrustSettings) -> Result<Arc<BuiltTrust>, String> {
    let stamp = settings
        .ca_path
        .as_deref()
        .and_then(|path| path_stamp(Path::new(path)));

    {
        let cache = TRUST_CACHE.read().unwrap();
        if let Some(cached) = cache.as_ref() {
            let fresh = !settings.use_system_ca
                || cached.built_at.elapsed() < SYSTEM_CA_CACHE_TTL;
            if cached.settings == settings && cached.stamp == stamp && fresh {
                return Ok(cached.trust.clone());
            }
        }
    }

    let trust = Arc::new(build_trust(&settings)?);
    *TRUST_CACHE.write().unwrap() = Some(CachedTrust {
        settings,
        stamp,
        built_at: Instant::now(),
        trust: trust.clone(),
    });
    Ok(trust)
}

fn cached_trust() -> BichonResult<Arc<BuiltTrust>> {
    cached_trust_for(current_settings()).map_err(|reason| {
        raise_error!(
            format!("IMAP TLS trust configuration: {reason}"),
            ErrorCode::NetworkError
        )
    })
}

/// Extra trust anchors loaded from an explicit trust configuration, together
/// with the certificate counts reported to the settings UI. Unlike the IMAP
/// client config, the bundled Mozilla roots are not included: callers layer
/// these anchors on top of their own baseline (reqwest already does).
#[derive(Debug, Clone)]
pub struct ExtraTrust {
    pub certificates: Vec<CertificateDer<'static>>,
    pub probe: TrustProbe,
}

/// Split parsed certificates into the ones rustls accepts as trust anchors and
/// the ones ignored, preserving the accepted DER bytes for other TLS clients.
fn filter_usable_certificates(
    certs: Vec<CertificateDer<'static>>,
) -> (Vec<CertificateDer<'static>>, usize) {
    let mut store = RootCertStore::empty();
    let mut usable = Vec::with_capacity(certs.len());
    let mut ignored = 0;
    for cert in certs {
        match store.add(cert.clone()) {
            Ok(()) => usable.push(cert),
            Err(_) => ignored += 1,
        }
    }
    (usable, ignored)
}

/// Parse and validate one trust configuration. Shared by outbound IMAP TLS and
/// the Pro SSO HTTP client so both accept the same paths and report the same
/// counts: an absolute PEM bundle or directory, at least one usable
/// certificate, and optionally the platform trust store.
pub fn load_extra_trust(
    ca_path: Option<&str>,
    use_system_ca: bool,
) -> Result<ExtraTrust, String> {
    let ca_path = ca_path
        .map(str::trim)
        .filter(|value| !value.is_empty());

    let system_ca_certificates = if use_system_ca {
        let result = rustls_native_certs::load_native_certs();
        for error in &result.errors {
            tracing::warn!("system CA store: {error}");
        }
        let (usable, ignored) = filter_usable_certificates(result.certs);
        if ignored > 0 {
            tracing::warn!("system CA store: {ignored} certificates ignored");
        }
        if usable.is_empty() {
            let detail = result
                .errors
                .first()
                .map(|e| format!(": {e}"))
                .unwrap_or_default();
            return Err(format!(
                "no usable certificates in the system trust store{detail}"
            ));
        }
        Some(usable)
    } else {
        None
    };

    let ca_path_certificates = if let Some(path) = ca_path {
        let certs = parse_ca_bundle(Path::new(path))?;
        let (usable, ignored) = filter_usable_certificates(certs);
        if ignored > 0 {
            tracing::warn!("custom CA path '{path}': {ignored} certificates ignored");
        }
        if usable.is_empty() {
            return Err(format!("no usable certificates in '{path}'"));
        }
        Some(usable)
    } else {
        None
    };

    let probe = TrustProbe {
        ca_path_certificates: ca_path_certificates
            .as_ref()
            .map(|certs| certs.len() as u32),
        system_ca_certificates: system_ca_certificates
            .as_ref()
            .map(|certs| certs.len() as u32),
    };

    let mut certificates = Vec::new();
    if let Some(certs) = system_ca_certificates {
        certificates.extend(certs);
    }
    if let Some(certs) = ca_path_certificates {
        certificates.extend(certs);
    }

    Ok(ExtraTrust {
        certificates,
        probe,
    })
}

/// Validate one candidate trust configuration without committing it. Used by
/// the settings API so a bad path is rejected at save time; the same checks
/// run again at connection time because the file can disappear later.
pub fn probe_imap_trust(
    ca_path: Option<&str>,
    use_system_ca: bool,
) -> Result<TrustProbe, String> {
    load_extra_trust(ca_path, use_system_ca).map(|trust| trust.probe)
}

/// Build the client configuration used for outbound IMAP TLS.
pub fn imap_client_config(dangerous: bool) -> BichonResult<ClientConfig> {
    let provider = rustls::crypto::CryptoProvider::get_default()
        .cloned()
        .unwrap_or_else(|| Arc::new(rustls::crypto::aws_lc_rs::default_provider()));
    let builder = rustls::ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .map_err(|e| {
            raise_error!(
                format!("failed to configure TLS protocol versions: {e}"),
                ErrorCode::InternalError
            )
        })?;
    if dangerous {
        return Ok(builder
            .dangerous()
            .with_custom_certificate_verifier(Arc::new(SkipCertVerification))
            .with_no_client_auth());
    }

    let trust = cached_trust()?;
    Ok(builder
        .with_root_certificates(trust.roots.clone())
        .with_no_client_auth())
}

#[cfg(test)]
fn clear_trust_cache() {
    *TRUST_CACHE.write().unwrap() = None;
}

pub async fn establish_tls_stream(
    server_hostname: &str,
    alpn_protocols: &[&str],
    stream: impl SessionStream + 'static,
    dangerous: bool,
) -> BichonResult<impl SessionStream> {
    let tls_stream =
        establish_rustls_stream(server_hostname, alpn_protocols, stream, dangerous).await?;
    let boxed_stream: Box<dyn SessionStream> = Box::new(tls_stream);
    Ok(boxed_stream)
}

async fn establish_rustls_stream(
    server_hostname: &str,
    alpn_protocols: &[&str],
    stream: impl SessionStream,
    dangerous: bool,
) -> BichonResult<impl SessionStream> {
    let mut config = imap_client_config(dangerous)?;

    // Set the ALPN protocols
    config.alpn_protocols = alpn_protocols
        .iter()
        .map(|s| s.as_bytes().to_vec())
        .collect();

    let tls_connector = tokio_rustls::TlsConnector::from(Arc::new(config));

    let server_name = rustls_pki_types::ServerName::try_from(server_hostname)
        .map_err(|_| raise_error!("Invalid DNS name".into(), ErrorCode::NetworkError))?
        .to_owned();

    let tls_stream = tls_connector
        .connect(server_name, stream)
        .await
        .map_err(|e| raise_error!(format!("{:#?}", e), ErrorCode::NetworkError))?;

    Ok(tls_stream)
}

#[derive(Debug)]
struct SkipCertVerification;

impl ServerCertVerifier for SkipCertVerification {
    fn verify_server_cert(
        &self,
        _end_entity: &rustls::pki_types::CertificateDer<'_>,
        _intermediates: &[rustls::pki_types::CertificateDer<'_>],
        _server_name: &rustls::pki_types::ServerName<'_>,
        _ocsp_response: &[u8],
        _now: rustls::pki_types::UnixTime,
    ) -> Result<ServerCertVerified, rustls::Error> {
        // Always return a valid certificate verification result
        Ok(ServerCertVerified::assertion())
    }

    fn verify_tls12_signature(
        &self,
        _message: &[u8],
        _cert: &rustls::pki_types::CertificateDer<'_>,
        _dss: &rustls::DigitallySignedStruct,
    ) -> Result<rustls::client::danger::HandshakeSignatureValid, rustls::Error> {
        Ok(rustls::client::danger::HandshakeSignatureValid::assertion())
    }

    fn verify_tls13_signature(
        &self,
        _message: &[u8],
        _cert: &rustls::pki_types::CertificateDer<'_>,
        _dss: &rustls::DigitallySignedStruct,
    ) -> Result<rustls::client::danger::HandshakeSignatureValid, rustls::Error> {
        Ok(rustls::client::danger::HandshakeSignatureValid::assertion())
    }

    fn supported_verify_schemes(&self) -> Vec<rustls::SignatureScheme> {
        vec![
            rustls::SignatureScheme::RSA_PKCS1_SHA1,
            rustls::SignatureScheme::ECDSA_SHA1_Legacy,
            rustls::SignatureScheme::RSA_PKCS1_SHA256,
            rustls::SignatureScheme::ECDSA_NISTP256_SHA256,
            rustls::SignatureScheme::RSA_PKCS1_SHA384,
            rustls::SignatureScheme::ECDSA_NISTP384_SHA384,
            rustls::SignatureScheme::RSA_PKCS1_SHA512,
            rustls::SignatureScheme::ECDSA_NISTP521_SHA512,
            rustls::SignatureScheme::RSA_PSS_SHA256,
            rustls::SignatureScheme::RSA_PSS_SHA384,
            rustls::SignatureScheme::RSA_PSS_SHA512,
            rustls::SignatureScheme::ED25519,
            rustls::SignatureScheme::ED448,
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rcgen::{
        BasicConstraints, Certificate, CertificateParams, IsCa, Issuer, KeyPair,
        ExtendedKeyUsagePurpose, KeyUsagePurpose,
    };
    use rustls::pki_types::{PrivateKeyDer, PrivatePkcs8KeyDer, ServerName};
    use rustls::{ClientConnection, ServerConfig, ServerConnection};
    use std::sync::Once;

    static INSTALL: Once = Once::new();

    fn install_provider() {
        INSTALL.call_once(|| {
            rustls::crypto::CryptoProvider::install_default(
                rustls::crypto::aws_lc_rs::default_provider(),
            )
            .ok();
        });
    }

    struct TestCa {
        ca_pem: String,
        ca_der: Vec<u8>,
        server_cert: Certificate,
        server_key: KeyPair,
    }

    fn generate_ca() -> TestCa {
        let mut ca_params = CertificateParams::new(Vec::new()).unwrap();
        ca_params.is_ca = IsCa::Ca(BasicConstraints::Unconstrained);
        ca_params.key_usages.push(KeyUsagePurpose::KeyCertSign);
        let ca_key = KeyPair::generate().unwrap();
        let ca_cert = ca_params.self_signed(&ca_key).unwrap();
        let issuer = Issuer::new(ca_params, ca_key);

        let mut server_params = CertificateParams::new(vec!["localhost".to_string()]).unwrap();
        server_params
            .extended_key_usages
            .push(ExtendedKeyUsagePurpose::ServerAuth);
        let server_key = KeyPair::generate().unwrap();
        let server_cert = server_params.signed_by(&server_key, &issuer).unwrap();

        TestCa {
            ca_pem: ca_cert.pem(),
            ca_der: ca_cert.der().as_ref().to_vec(),
            server_cert,
            server_key,
        }
    }

    fn temp_dir(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "bichon-tls-{}-{}",
            std::process::id(),
            name
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn temp_file(name: &str, contents: &str) -> std::path::PathBuf {
        let dir = temp_dir(name);
        let path = dir.join("bundle.pem");
        std::fs::write(&path, contents).unwrap();
        path
    }

    fn server_config(ca: &TestCa) -> Arc<ServerConfig> {
        Arc::new(
            ServerConfig::builder()
                .with_no_client_auth()
                .with_single_cert(
                    vec![ca.server_cert.der().clone()],
                    PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(
                        ca.server_key.serialize_der(),
                    )),
                )
                .unwrap(),
        )
    }

    fn client_config(roots: RootCertStore) -> Arc<ClientConfig> {
        Arc::new(
            ClientConfig::builder()
                .with_root_certificates(roots)
                .with_no_client_auth(),
        )
    }

    fn pump(
        from: &mut rustls::Connection,
        to: &mut rustls::Connection,
    ) -> Result<(), rustls::Error> {
        loop {
            let mut out = Vec::new();
            while from.wants_write() {
                let before = out.len();
                from.write_tls(&mut out).unwrap();
                if out.len() == before {
                    break;
                }
            }
            if out.is_empty() {
                return Ok(());
            }
            let mut slice = out.as_slice();
            to.read_tls(&mut slice)
                .map_err(|e| rustls::Error::General(e.to_string()))?;
            to.process_new_packets()?;
        }
    }

    fn handshake(
        client_config: Arc<ClientConfig>,
        server_config: Arc<ServerConfig>,
        hostname: &str,
    ) -> Result<(), rustls::Error> {
        let mut client = rustls::Connection::Client(
            ClientConnection::new(
                client_config,
                ServerName::try_from(hostname.to_string()).unwrap(),
            )
            .unwrap(),
        );
        let mut server =
            rustls::Connection::Server(ServerConnection::new(server_config).unwrap());

        for _ in 0..16 {
            pump(&mut client, &mut server)?;
            pump(&mut server, &mut client)?;
            if !client.is_handshaking() && !server.is_handshaking() {
                return Ok(());
            }
        }
        Err(rustls::Error::General("handshake did not complete".into()))
    }

    fn trust_from(ca_path: Option<&str>) -> RootCertStore {
        build_trust(&TrustSettings {
            ca_path: ca_path.map(str::to_string),
            use_system_ca: false,
        })
        .unwrap()
        .roots
    }

    #[test]
    fn custom_ca_bundle_is_trusted() {
        install_provider();
        let ca = generate_ca();
        let path = temp_file("trusted", &ca.ca_pem);

        let built = build_trust(&TrustSettings {
            ca_path: Some(path.display().to_string()),
            use_system_ca: false,
        })
        .unwrap();
        assert_eq!(built.probe.ca_path_certificates, Some(1));

        handshake(
            client_config(built.roots),
            server_config(&ca),
            "localhost",
        )
        .expect("a CA from the custom bundle must be trusted");
    }

    #[test]
    fn custom_ca_directory_loads_every_certificate_file() {
        install_provider();
        let first = generate_ca();
        let second = generate_ca();
        let dir = temp_dir("directory");
        std::fs::write(dir.join("first.pem"), &first.ca_pem).unwrap();
        std::fs::write(dir.join("second.crt"), &second.ca_pem).unwrap();
        std::fs::write(dir.join("README.txt"), "not a certificate\n").unwrap();

        let built = build_trust(&TrustSettings {
            ca_path: Some(dir.display().to_string()),
            use_system_ca: false,
        })
        .unwrap();
        assert_eq!(built.probe.ca_path_certificates, Some(2));

        // A server certificate signed by the second CA must now be trusted.
        handshake(
            client_config(built.roots),
            server_config(&second),
            "localhost",
        )
        .expect("every certificate file in the directory must be trusted");
    }

    #[test]
    fn empty_ca_directory_is_rejected() {
        install_provider();
        let dir = temp_dir("empty-directory");
        std::fs::write(dir.join("README.txt"), "nothing here\n").unwrap();

        let err = build_trust(&TrustSettings {
            ca_path: Some(dir.display().to_string()),
            use_system_ca: false,
        })
        .unwrap_err();
        assert!(err.contains("no certificates found in directory"), "{err}");
    }

    #[test]
    fn malformed_certificate_in_ca_directory_names_the_file() {
        install_provider();
        let ca = generate_ca();
        let dir = temp_dir("malformed-directory");
        std::fs::write(dir.join("good.pem"), &ca.ca_pem).unwrap();
        std::fs::write(
            dir.join("broken.pem"),
            "-----BEGIN CERTIFICATE-----\nnot-base64!!\n-----END CERTIFICATE-----\n",
        )
        .unwrap();

        let err = build_trust(&TrustSettings {
            ca_path: Some(dir.display().to_string()),
            use_system_ca: false,
        })
        .unwrap_err();
        assert!(err.contains("invalid PEM"), "{err}");
        assert!(err.contains("broken.pem"), "{err}");
    }

    #[test]
    fn ca_directory_cache_reloads_when_a_file_is_added() {
        install_provider();
        clear_trust_cache();
        let first = generate_ca();
        let second = generate_ca();
        let dir = temp_dir("cache-directory");
        std::fs::write(dir.join("first.pem"), &first.ca_pem).unwrap();
        let settings = TrustSettings {
            ca_path: Some(dir.display().to_string()),
            use_system_ca: false,
        };

        let before = cached_trust_for(settings.clone()).unwrap();
        assert_eq!(before.probe.ca_path_certificates, Some(1));

        std::fs::write(dir.join("second.pem"), &second.ca_pem).unwrap();
        let after = cached_trust_for(settings).unwrap();
        assert_eq!(after.probe.ca_path_certificates, Some(2));
        assert!(!Arc::ptr_eq(&before, &after));

        clear_trust_cache();
    }

    #[test]
    fn private_ca_is_rejected_without_bundle() {
        install_provider();
        let ca = generate_ca();

        let err = handshake(
            client_config(trust_from(None)),
            server_config(&ca),
            "localhost",
        )
        .expect_err("the private CA must not be trusted by the bundled roots");
        assert!(matches!(err, rustls::Error::InvalidCertificate(_)), "{err:?}");
    }

    #[test]
    fn hostname_mismatch_still_fails_with_custom_bundle() {
        install_provider();
        let ca = generate_ca();
        let path = temp_file("mismatch", &ca.ca_pem);

        let err = handshake(
            client_config(trust_from(Some(&path.display().to_string()))),
            server_config(&ca),
            "wrong.example",
        )
        .expect_err("hostname verification must stay enabled");
        assert!(matches!(err, rustls::Error::InvalidCertificate(_)), "{err:?}");
    }

    #[test]
    fn missing_ca_path_is_an_error_that_names_the_path() {
        install_provider();
        let missing = std::env::temp_dir().join("bichon-tls-does-not-exist.pem");
        let err = build_trust(&TrustSettings {
            ca_path: Some(missing.display().to_string()),
            use_system_ca: false,
        })
        .unwrap_err();
        assert!(err.contains(&missing.display().to_string()), "{err}");
    }

    #[test]
    fn relative_ca_path_is_rejected() {
        install_provider();
        let err = build_trust(&TrustSettings {
            ca_path: Some("certs/ca.pem".into()),
            use_system_ca: false,
        })
        .unwrap_err();
        assert!(err.contains("absolute"), "{err}");
    }

    #[test]
    fn empty_bundle_is_rejected() {
        install_provider();
        let path = temp_file("empty", "not a certificate\n");
        let err = build_trust(&TrustSettings {
            ca_path: Some(path.display().to_string()),
            use_system_ca: false,
        })
        .unwrap_err();
        assert!(err.contains("no certificates found"), "{err}");
    }

    #[test]
    fn oversized_bundle_is_rejected() {
        install_provider();
        let dir = std::env::temp_dir().join(format!("bichon-tls-large-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("bundle.pem");
        std::fs::write(&path, vec![b'0'; CA_BUNDLE_MAX_BYTES as usize + 1]).unwrap();

        let err = build_trust(&TrustSettings {
            ca_path: Some(path.display().to_string()),
            use_system_ca: false,
        })
        .unwrap_err();
        assert!(err.contains("larger than"), "{err}");
    }

    #[test]
    fn probe_reports_configured_sources_only() {
        install_provider();
        let ca = generate_ca();
        let path = temp_file("probe", &ca.ca_pem);
        let probe = probe_imap_trust(Some(&path.display().to_string()), false).unwrap();
        assert_eq!(probe.ca_path_certificates, Some(1));
        assert_eq!(probe.system_ca_certificates, None);

        let probe = probe_imap_trust(Some("   "), false).unwrap();
        assert_eq!(probe, TrustProbe::default());
    }

    #[test]
    fn load_extra_trust_returns_usable_certificates_for_other_tls_clients() {
        install_provider();
        let ca = generate_ca();
        let path = temp_file("extra-trust", &ca.ca_pem);
        let trust = load_extra_trust(Some(&path.display().to_string()), false).unwrap();
        assert_eq!(trust.probe.ca_path_certificates, Some(1));
        assert_eq!(trust.probe.system_ca_certificates, None);
        assert_eq!(trust.certificates.len(), 1);
        assert_eq!(trust.certificates[0].as_ref(), ca.ca_der.as_slice());
    }

    #[test]
    fn cache_reloads_after_the_bundle_changes() {
        install_provider();
        clear_trust_cache();
        let first_ca = generate_ca();
        let second_ca = generate_ca();
        let path = temp_file("cache", &first_ca.ca_pem);
        let settings = TrustSettings {
            ca_path: Some(path.display().to_string()),
            use_system_ca: false,
        };

        let first = cached_trust_for(settings.clone()).unwrap();
        assert_eq!(first.probe.ca_path_certificates, Some(1));

        // Rewrite with both CAs; the length changes, so the stamp must too.
        std::fs::write(&path, format!("{}{}", first_ca.ca_pem, second_ca.ca_pem)).unwrap();
        let second = cached_trust_for(settings).unwrap();
        assert_eq!(second.probe.ca_path_certificates, Some(2));
        assert!(!Arc::ptr_eq(&first, &second));

        clear_trust_cache();
    }
}
