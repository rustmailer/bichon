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
    {
        context::Initialize,
        error::{code::ErrorCode, BichonResult},
    },
    raise_error,
};

pub struct BichonTls;

impl Initialize for BichonTls {
    async fn initialize() -> BichonResult<()> {
        rustls::crypto::CryptoProvider::install_default(
            rustls::crypto::aws_lc_rs::default_provider(),
        )
        .map_err(|_| {
            raise_error!(
                "failed to set crypto provider".into(),
                ErrorCode::InternalError
            )
        })
    }
}

#[cfg(test)]
mod tests {
    //! Coverage for the aws-lc-rs provider switch:
    //! - the process default prefers the hybrid X25519MLKEM768 group, and
    //! - peers that do not support it (older TLS 1.3 clients, IMAP servers
    //!   without ML-KEM, TLS 1.2-only servers) still complete the handshake.
    use rustls::pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer, ServerName};
    use rustls::{
        ClientConfig, ClientConnection, RootCertStore, ServerConfig, ServerConnection,
        SupportedProtocolVersion,
    };
    use std::sync::{Arc, Once};

    static INSTALL: Once = Once::new();

    fn provider() -> Arc<rustls::crypto::CryptoProvider> {
        INSTALL.call_once(|| {
            rustls::crypto::CryptoProvider::install_default(
                rustls::crypto::aws_lc_rs::default_provider(),
            )
            .expect("no other crypto provider may be installed by the test suite");
        });
        rustls::crypto::CryptoProvider::get_default()
            .expect("a crypto provider must be installed")
            .clone()
    }

    fn classical_only_provider() -> Arc<rustls::crypto::CryptoProvider> {
        let mut provider = (*provider()).clone();
        provider.kx_groups = vec![rustls::crypto::aws_lc_rs::kx_group::X25519];
        Arc::new(provider)
    }

    struct TestCert {
        cert: CertificateDer<'static>,
        key: PrivateKeyDer<'static>,
    }

    fn self_signed() -> TestCert {
        let rcgen::CertifiedKey { cert, signing_key } =
            rcgen::generate_simple_self_signed(vec!["localhost".to_string()]).unwrap();
        TestCert {
            cert: cert.der().clone(),
            key: PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(signing_key.serialize_der())),
        }
    }

    fn server_config(
        provider: Arc<rustls::crypto::CryptoProvider>,
        versions: &[&'static SupportedProtocolVersion],
        cert: &TestCert,
    ) -> Arc<ServerConfig> {
        Arc::new(
            ServerConfig::builder_with_provider(provider)
                .with_protocol_versions(versions)
                .unwrap()
                .with_no_client_auth()
                .with_single_cert(vec![cert.cert.clone()], cert.key.clone_key())
                .unwrap(),
        )
    }

    fn client_config(
        provider: Arc<rustls::crypto::CryptoProvider>,
        versions: &[&'static SupportedProtocolVersion],
        cert: &TestCert,
    ) -> Arc<ClientConfig> {
        let mut roots = RootCertStore::empty();
        roots.add(cert.cert.clone()).unwrap();
        Arc::new(
            ClientConfig::builder_with_provider(provider)
                .with_protocol_versions(versions)
                .unwrap()
                .with_root_certificates(roots)
                .with_no_client_auth(),
        )
    }

    fn pump(from: &mut rustls::Connection, to: &mut rustls::Connection) {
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
                return;
            }
            let mut slice = out.as_slice();
            to.read_tls(&mut slice).unwrap();
            to.process_new_packets().unwrap();
        }
    }

    fn complete_handshake(client: &mut rustls::Connection, server: &mut rustls::Connection) {
        for _ in 0..16 {
            pump(client, server);
            pump(server, client);
            if !client.is_handshaking() && !server.is_handshaking() {
                return;
            }
        }
        panic!("handshake did not complete");
    }

    fn connect(
        client_provider: Arc<rustls::crypto::CryptoProvider>,
        client_versions: &[&'static SupportedProtocolVersion],
        server_provider: Arc<rustls::crypto::CryptoProvider>,
        server_versions: &[&'static SupportedProtocolVersion],
    ) -> (rustls::Connection, rustls::Connection) {
        let cert = self_signed();
        let server_config = server_config(server_provider, server_versions, &cert);
        let client_config = client_config(client_provider, client_versions, &cert);

        let mut client = rustls::Connection::Client(
            ClientConnection::new(
                client_config,
                ServerName::try_from("localhost".to_string()).unwrap(),
            )
            .unwrap(),
        );
        let mut server = rustls::Connection::Server(ServerConnection::new(server_config).unwrap());

        complete_handshake(&mut client, &mut server);
        (client, server)
    }

    fn negotiated_group(conn: &rustls::Connection) -> rustls::NamedGroup {
        conn.negotiated_key_exchange_group()
            .expect("a key exchange group was negotiated")
            .name()
    }

    #[test]
    fn default_provider_prefers_hybrid_mlkem() {
        assert_eq!(
            provider().kx_groups[0].name(),
            rustls::NamedGroup::X25519MLKEM768
        );
    }

    #[test]
    fn pq_capable_peers_negotiate_hybrid_group() {
        let versions: &[&'static SupportedProtocolVersion] =
            &[&rustls::version::TLS13, &rustls::version::TLS12];
        let (client, server) = connect(provider(), versions, provider(), versions);

        assert_eq!(client.protocol_version(), Some(rustls::ProtocolVersion::TLSv1_3));
        assert_eq!(negotiated_group(&client), rustls::NamedGroup::X25519MLKEM768);
        assert_eq!(negotiated_group(&server), rustls::NamedGroup::X25519MLKEM768);
    }

    #[test]
    fn classical_only_client_still_connects() {
        // Simulates an older browser / mail client that only offers X25519
        // connecting to Bichon's web UI or SMTP ingest port.
        let versions: &[&'static SupportedProtocolVersion] = &[&rustls::version::TLS13];
        let (client, server) = connect(classical_only_provider(), versions, provider(), versions);

        assert_eq!(negotiated_group(&client), rustls::NamedGroup::X25519);
        assert_eq!(negotiated_group(&server), rustls::NamedGroup::X25519);
    }

    #[test]
    fn server_without_pq_falls_back_to_classical_group() {
        // Simulates Bichon connecting to an enterprise IMAP server whose TLS
        // stack has no ML-KEM support. The client offers the hybrid group
        // first, the server answers X25519 (via HelloRetryRequest under TLS 1.3).
        let versions: &[&'static SupportedProtocolVersion] = &[&rustls::version::TLS13];
        let (client, server) =
            connect(provider(), versions, classical_only_provider(), versions);

        assert_eq!(client.protocol_version(), Some(rustls::ProtocolVersion::TLSv1_3));
        assert_eq!(negotiated_group(&client), rustls::NamedGroup::X25519);
        assert_eq!(negotiated_group(&server), rustls::NamedGroup::X25519);
    }

    #[test]
    fn tls12_only_server_still_connects() {
        // Simulates a legacy IMAP server that cannot do TLS 1.3 at all.
        let client_versions: &[&'static SupportedProtocolVersion] = &[
            &rustls::version::TLS13,
            &rustls::version::TLS12,
        ];
        let server_versions: &[&'static SupportedProtocolVersion] = &[&rustls::version::TLS12];
        let (client, server) = connect(
            provider(),
            client_versions,
            provider(),
            server_versions,
        );

        assert_eq!(client.protocol_version(), Some(rustls::ProtocolVersion::TLSv1_2));
        assert_eq!(server.protocol_version(), Some(rustls::ProtocolVersion::TLSv1_2));
        assert_ne!(negotiated_group(&client), rustls::NamedGroup::X25519MLKEM768);
    }
}
