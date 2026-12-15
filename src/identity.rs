//! Each laptop proves possession of its certificate key on every connection.
//! Exchanging certificates establishes no trust. The pairing step binds trust
//! to the two authenticated endpoints and this particular TLS session.
use anyhow::{Context, Result, anyhow, ensure};
use serde::{Deserialize, Serialize};
use std::{
    ops::Deref,
    os::windows::io::AsRawSocket,
    path::Path,
    ptr::{null, null_mut},
    sync::{
        Arc, OnceLock,
        atomic::{Ordering, compiler_fence},
    },
};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpStream,
};
use tokio_rustls::{
    TlsAcceptor, TlsConnector, TlsStream,
    rustls::{
        CertificateError, ClientConfig, DigitallySignedStruct, DistinguishedName,
        Error as TlsError, RootCertStore, ServerConfig, SignatureScheme,
        client::{
            WebPkiServerVerifier,
            danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier},
        },
        crypto::{CryptoProvider, verify_tls12_signature, verify_tls13_signature},
        pki_types::{CertificateDer, PrivatePkcs8KeyDer, ServerName, UnixTime},
        server::{
            WebPkiClientVerifier,
            danger::{ClientCertVerified, ClientCertVerifier},
        },
        version::TLS13,
    },
};
use windows_sys::Win32::{
    Foundation::{ERROR_FILE_NOT_FOUND, LocalFree},
    Networking::WinSock::{
        SIO_KEEPALIVE_VALS, SO_RCVBUF, SO_SNDBUF, SOCKET, SOL_SOCKET, WSAIoctl, setsockopt,
        tcp_keepalive,
    },
    Security::Cryptography::*,
};

pub type Wire = TlsStream<TcpStream>;

const ALPN_PROTOCOL: &[u8] = b"KBL1";

#[derive(Serialize, Deserialize)]
pub struct Identity {
    cert: Vec<u8>,
    key: Vec<u8>,
    #[serde(skip)]
    session_only: bool,
}

impl Drop for Identity {
    fn drop(&mut self) {
        zeroize_bytes(&mut self.key);
    }
}

fn zeroize_bytes(buf: &mut [u8]) {
    for b in buf.iter_mut() {
        // SAFETY: `b` is a valid, aligned mutable reference to a `u8` in `buf`.
        unsafe { std::ptr::write_volatile(b, 0) };
    }
    compiler_fence(Ordering::SeqCst);
}

struct ZeroizingVec(Vec<u8>);

impl Deref for ZeroizingVec {
    type Target = [u8];

    fn deref(&self) -> &[u8] {
        &self.0
    }
}

impl Drop for ZeroizingVec {
    fn drop(&mut self) {
        zeroize_bytes(&mut self.0);
    }
}

struct LocalBuf {
    ptr: *mut u8,
    len: usize,
    zeroize: bool,
}

impl LocalBuf {
    fn as_slice(&self) -> &[u8] {
        if self.len == 0 || self.ptr.is_null() {
            &[]
        } else {
            // SAFETY: `ptr` is non-null and Windows allocated `len` bytes for it.
            unsafe { std::slice::from_raw_parts(self.ptr, self.len) }
        }
    }
}

impl Drop for LocalBuf {
    fn drop(&mut self) {
        if !self.ptr.is_null() {
            if self.zeroize && self.len > 0 {
                // SAFETY: `ptr` is non-null and valid for `len` writable bytes until `LocalFree`.
                let slice = unsafe { std::slice::from_raw_parts_mut(self.ptr, self.len) };
                zeroize_bytes(slice);
            }
            // SAFETY: `ptr` was allocated by Windows DPAPI / NCrypt and is freed once here.
            unsafe { LocalFree(self.ptr.cast()) };
        }
    }
}

pub(crate) fn configure_tcp(tcp: &TcpStream) -> std::io::Result<()> {
    tcp.set_nodelay(true)?;
    // Generous socket buffers absorb Wi-Fi jitter, brief AP scheduling
    // stalls and retransmission bursts without starving the sender or
    // closing the receiver's window mid-burst. LAN bandwidth-delay
    // products are far below this; failures are non-fatal (autotuning
    // defaults remain).
    for opt in [SO_SNDBUF, SO_RCVBUF] {
        let size: i32 = 4 << 20;
        // SAFETY: `tcp` is a live WinSock socket; `size` outlives the call.
        let _ = unsafe {
            setsockopt(
                tcp.as_raw_socket() as SOCKET,
                SOL_SOCKET,
                opt,
                (&size as *const i32).cast(),
                size_of::<i32>() as i32,
            )
        };
    }
    let ka = tcp_keepalive {
        onoff: 1,
        keepalivetime: 15_000,
        keepaliveinterval: 3_000,
    };
    let mut returned = 0u32;
    // SAFETY: `tcp.as_raw_socket()` is a live WinSock socket, `ka` is a valid
    // `tcp_keepalive` struct for `SIO_KEEPALIVE_VALS`, and `returned` is valid.
    let _ = unsafe {
        WSAIoctl(
            tcp.as_raw_socket() as SOCKET,
            SIO_KEEPALIVE_VALS,
            (&ka as *const tcp_keepalive).cast(),
            size_of::<tcp_keepalive>() as u32,
            null_mut(),
            0,
            &mut returned,
            null_mut(),
            None,
        )
    };
    Ok(())
}

fn crypto_provider() -> Arc<CryptoProvider> {
    static PROVIDER: OnceLock<Arc<CryptoProvider>> = OnceLock::new();
    // Use ring explicitly for the Windows portable build, which does not
    // require the AWS-LC native toolchain or offer post-quantum groups.
    PROVIDER
        .get_or_init(|| {
            #[allow(deprecated)]
            Arc::new(tokio_rustls::rustls::crypto::ring::default_provider())
        })
        .clone()
}

/// Validates a peer's self-signed X.509 certificate inside the encrypted TLS 1.3
/// handshake so device certificates never travel in plaintext on the LAN.
#[derive(Debug)]
struct PeerCertVerifier {
    provider: Arc<CryptoProvider>,
}

impl PeerCertVerifier {
    fn self_signed_roots(
        end_entity: &CertificateDer<'_>,
    ) -> std::result::Result<Arc<RootCertStore>, TlsError> {
        if !(128..=4096).contains(&end_entity.len()) {
            return Err(TlsError::InvalidCertificate(CertificateError::BadEncoding));
        }
        let mut roots = RootCertStore::empty();
        roots
            .add(end_entity.clone().into_owned())
            .map_err(|_| TlsError::InvalidCertificate(CertificateError::BadEncoding))?;
        Ok(Arc::new(roots))
    }
}

impl ServerCertVerifier for PeerCertVerifier {
    fn verify_server_cert(
        &self,
        end_entity: &CertificateDer<'_>,
        intermediates: &[CertificateDer<'_>],
        server_name: &ServerName<'_>,
        ocsp_response: &[u8],
        now: UnixTime,
    ) -> std::result::Result<ServerCertVerified, TlsError> {
        let roots = Self::self_signed_roots(end_entity)?;
        let verifier = WebPkiServerVerifier::builder_with_provider(roots, self.provider.clone())
            .build()
            .map_err(|_| TlsError::InvalidCertificate(CertificateError::BadEncoding))?;
        verifier.verify_server_cert(end_entity, intermediates, server_name, ocsp_response, now)
    }

    fn verify_tls12_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> std::result::Result<HandshakeSignatureValid, TlsError> {
        verify_tls12_signature(
            message,
            cert,
            dss,
            &self.provider.signature_verification_algorithms,
        )
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> std::result::Result<HandshakeSignatureValid, TlsError> {
        verify_tls13_signature(
            message,
            cert,
            dss,
            &self.provider.signature_verification_algorithms,
        )
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.provider
            .signature_verification_algorithms
            .supported_schemes()
    }
}

impl ClientCertVerifier for PeerCertVerifier {
    fn root_hint_subjects(&self) -> &[DistinguishedName] {
        &[]
    }

    fn verify_client_cert(
        &self,
        end_entity: &CertificateDer<'_>,
        intermediates: &[CertificateDer<'_>],
        now: UnixTime,
    ) -> std::result::Result<ClientCertVerified, TlsError> {
        let roots = Self::self_signed_roots(end_entity)?;
        let verifier = WebPkiClientVerifier::builder_with_provider(roots, self.provider.clone())
            .build()
            .map_err(|_| TlsError::InvalidCertificate(CertificateError::BadEncoding))?;
        verifier.verify_client_cert(end_entity, intermediates, now)
    }

    fn verify_tls12_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> std::result::Result<HandshakeSignatureValid, TlsError> {
        verify_tls12_signature(
            message,
            cert,
            dss,
            &self.provider.signature_verification_algorithms,
        )
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> std::result::Result<HandshakeSignatureValid, TlsError> {
        verify_tls13_signature(
            message,
            cert,
            dss,
            &self.provider.signature_verification_algorithms,
        )
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.provider
            .signature_verification_algorithms
            .supported_schemes()
    }
}

// A missing profile can prevent classic DPAPI from creating a master key.
// Bind the fallback to this Windows logon, never to the whole machine.
fn logon_seal(input: &[u8]) -> Result<Vec<u8>> {
    let size = input.len().try_into()?;
    let mut output = null_mut();
    let mut len = 0;
    unsafe {
        let mut descriptor = std::mem::zeroed();
        let result = NCryptCreateProtectionDescriptor(
            windows_sys::core::w!("LOCAL=logon"),
            0,
            &mut descriptor,
        );
        ensure!(
            result == 0,
            "Windows logon protection unavailable ({result:#x})"
        );
        let status = NCryptProtectSecret(
            descriptor,
            NCRYPT_SILENT_FLAG,
            if input.is_empty() {
                null()
            } else {
                input.as_ptr()
            },
            size,
            null(),
            null_mut(),
            &mut output,
            &mut len,
        );
        NCryptCloseProtectionDescriptor(descriptor);
        let guard = LocalBuf {
            ptr: output,
            len: len as usize,
            zeroize: false,
        };
        ensure!(
            status == 0 && (len == 0 || !guard.ptr.is_null()),
            "Windows logon key unavailable ({status:#x})"
        );
        Ok(guard.as_slice().to_vec())
    }
}

fn logon_unseal(input: &[u8]) -> Result<ZeroizingVec> {
    let size = input.len().try_into()?;
    let mut output = null_mut();
    let mut len = 0;
    unsafe {
        let status = NCryptUnprotectSecret(
            null_mut(),
            NCRYPT_SILENT_FLAG,
            if input.is_empty() {
                null()
            } else {
                input.as_ptr()
            },
            size,
            null(),
            null_mut(),
            &mut output,
            &mut len,
        );
        let guard = LocalBuf {
            ptr: output,
            len: len as usize,
            zeroize: true,
        };
        ensure!(
            status == 0 && (len == 0 || !guard.ptr.is_null()),
            "Windows logon key unavailable ({status:#x})"
        );
        Ok(ZeroizingVec(guard.as_slice().to_vec()))
    }
}

fn dpapi_seal(bytes: &[u8]) -> Result<Vec<u8>> {
    let input = CRYPT_INTEGER_BLOB {
        cbData: bytes.len().try_into()?,
        pbData: if bytes.is_empty() {
            null_mut()
        } else {
            bytes.as_ptr().cast_mut()
        },
    };
    let mut out = CRYPT_INTEGER_BLOB::default();
    unsafe {
        let ok = CryptProtectData(
            &input,
            null(),
            null(),
            null(),
            null(),
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut out,
        );
        if ok == 0 {
            return Err(std::io::Error::last_os_error().into());
        }
        let guard = LocalBuf {
            ptr: out.pbData,
            len: out.cbData as usize,
            zeroize: false,
        };
        ensure!(
            out.cbData == 0 || !guard.ptr.is_null(),
            "Windows DPAPI returned an invalid buffer"
        );
        Ok(guard.as_slice().to_vec())
    }
}

fn dpapi_unseal(bytes: &[u8]) -> Result<ZeroizingVec> {
    let input = CRYPT_INTEGER_BLOB {
        cbData: bytes.len().try_into()?,
        pbData: if bytes.is_empty() {
            null_mut()
        } else {
            bytes.as_ptr().cast_mut()
        },
    };
    let mut out = CRYPT_INTEGER_BLOB::default();
    unsafe {
        let ok = CryptUnprotectData(
            &input,
            null_mut(),
            null(),
            null(),
            null(),
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut out,
        );
        if ok == 0 {
            return Err(std::io::Error::last_os_error().into());
        }
        let guard = LocalBuf {
            ptr: out.pbData,
            len: out.cbData as usize,
            zeroize: true,
        };
        ensure!(
            out.cbData == 0 || !guard.ptr.is_null(),
            "Windows DPAPI returned an invalid buffer"
        );
        Ok(ZeroizingVec(guard.as_slice().to_vec()))
    }
}

/// Older builds opened with a plaintext `KBL1` certificate exchange before
/// TLS; a current build reading those bytes as a TLS record fails with
/// rustls' raw "corrupt message of type InvalidContentType". Surface that
/// (and only that) as a plain version-mismatch instruction, not TLS jargon.
fn tls_handshake_error(e: std::io::Error) -> anyhow::Error {
    let mut text = e.to_string();
    let mut source = std::error::Error::source(&e);
    while let Some(err) = source {
        text.push_str(&err.to_string());
        source = err.source();
    }
    if text.contains("InvalidContentType") || text.contains("corrupt message") {
        anyhow!("Incompatible Tethr version. Update Tethr on both laptops to connect.")
    } else {
        e.into()
    }
}

impl Identity {
    pub fn generate() -> Result<Self> {
        // "kable.local" is a legacy wire identifier (pre-Tethr name). It is
        // invisible to users and must stay: persisted device certificates
        // carry it as their SAN, and upgraded installs verify against it.
        let pair = rcgen::generate_simple_self_signed(vec!["kable.local".to_string()])?;
        Ok(Self {
            cert: pair.cert.der().to_vec(),
            key: pair.key_pair.serialize_der(),
            session_only: false,
        })
    }

    pub fn session_only(&self) -> bool {
        self.session_only
    }

    pub fn load(dir: &Path) -> Result<Self> {
        use std::io::Write;
        std::fs::create_dir_all(dir)?;
        let file = dir.join("device.bin");
        if file.try_exists()? {
            let plain = dpapi_unseal(&std::fs::read(file)?)
                .context("Could not unlock the device identity")?;
            return Ok(serde_json::from_slice(&plain)?);
        }
        let session = dir.join("device-session.bin");
        let mut id = Self::generate()?;
        let plain = ZeroizingVec(serde_json::to_vec(&id)?);
        match dpapi_seal(&plain) {
            Ok(sealed) => {
                let mut out = tempfile::NamedTempFile::new_in(dir)?;
                out.write_all(&sealed)?;
                out.as_file().sync_data()?;
                out.persist_noclobber(file)?;
            }
            Err(err)
                if err
                    .downcast_ref::<std::io::Error>()
                    .is_some_and(|e| e.raw_os_error() == Some(ERROR_FILE_NOT_FOUND as i32)) =>
            {
                // Only this disposable key can expire. A failure to unlock
                // device.bin above always fails closed.
                if session.try_exists()? {
                    let sealed = std::fs::read(&session)?;
                    if let Ok(bytes) = logon_unseal(&sealed) {
                        let mut existing: Self = serde_json::from_slice(&bytes)?;
                        existing.session_only = true;
                        return Ok(existing);
                    }
                }
                let sealed = logon_seal(&plain)?;
                let mut out = tempfile::NamedTempFile::new_in(dir)?;
                out.write_all(&sealed)?;
                out.as_file().sync_data()?;
                out.persist(session)?;
                id.session_only = true;
            }
            Err(err) => return Err(err.context("Windows could not protect the device key")),
        }
        Ok(id)
    }

    pub fn id(&self) -> String {
        blake3::hash(&self.cert).to_hex().to_string()
    }

    pub async fn handshake(&self, tcp: TcpStream, outbound: bool) -> Result<(Wire, String)> {
        configure_tcp(&tcp)?;
        let chain = vec![CertificateDer::from(self.cert.clone())];
        let key = PrivatePkcs8KeyDer::from(self.key.clone()).into();
        let provider = crypto_provider();
        let verifier = Arc::new(PeerCertVerifier {
            provider: provider.clone(),
        });
        let tls: Wire = if outbound {
            let mut config = ClientConfig::builder_with_provider(provider)
                .with_protocol_versions(&[&TLS13])?
                .dangerous()
                .with_custom_certificate_verifier(verifier)
                .with_client_auth_cert(chain, key)?;
            config.alpn_protocols = vec![ALPN_PROTOCOL.to_vec()];
            TlsConnector::from(Arc::new(config))
                .connect("kable.local".try_into()?, tcp)
                .await
                .map_err(tls_handshake_error)?
                .into()
        } else {
            let mut config = ServerConfig::builder_with_provider(provider)
                .with_protocol_versions(&[&TLS13])?
                .with_client_cert_verifier(verifier)
                .with_single_cert(chain, key)?;
            config.alpn_protocols = vec![ALPN_PROTOCOL.to_vec()];
            TlsAcceptor::from(Arc::new(config))
                .accept(tcp)
                .await
                .map_err(tls_handshake_error)?
                .into()
        };
        ensure!(
            tls.get_ref().1.alpn_protocol() == Some(ALPN_PROTOCOL),
            "Incompatible Tethr version. Update Tethr on both laptops to connect."
        );
        let cert = tls
            .get_ref()
            .1
            .peer_certificates()
            .and_then(|v| v.first())
            .context("Missing device identity")?;
        ensure!(
            cert.as_ref() != self.cert.as_slice(),
            "This is your own laptop"
        );
        let id = blake3::hash(cert.as_ref()).to_hex().to_string();
        Ok((tls, id))
    }
}

// Commit before revealing either nonce to prevent choosing a nonce to match
// a code on a different connection. No user-entered secret travels on the wire.
pub async fn pairing_code(wire: &mut Wire, initiator: bool) -> Result<String> {
    let label = b"EXPORTER-Channel-Binding";
    let mut binding = match wire {
        TlsStream::Client(w) => w
            .get_ref()
            .1
            .export_keying_material([0; 32], label, Some(&[]))?,
        TlsStream::Server(w) => w
            .get_ref()
            .1
            .export_keying_material([0; 32], label, Some(&[]))?,
    };
    let mut nonce = rand::random::<[u8; 32]>();
    let commit = |binding: &[u8; 32], bytes: &[u8; 32], role: bool| {
        let mut msg = [0u8; 33];
        msg[0] = role as u8;
        msg[1..].copy_from_slice(bytes);
        let h = blake3::keyed_hash(binding, &msg);
        zeroize_bytes(&mut msg);
        h
    };
    wire.write_all(commit(&binding, &nonce, initiator).as_bytes())
        .await?;
    wire.flush().await?;
    let mut proof = [0; 32];
    wire.read_exact(&mut proof).await?;
    wire.write_all(&nonce).await?;
    wire.flush().await?;
    let mut other = [0; 32];
    wire.read_exact(&mut other).await?;
    let expected = commit(&binding, &other, !initiator);
    let verified = expected == blake3::Hash::from_bytes(proof);
    let mut ordered = if initiator {
        [nonce, other]
    } else {
        [other, nonce]
    };
    let digest = blake3::keyed_hash(&binding, ordered.as_flattened());
    zeroize_bytes(&mut binding);
    zeroize_bytes(&mut nonce);
    zeroize_bytes(&mut other);
    zeroize_bytes(ordered.as_flattened_mut());
    ensure!(verified, "Pairing verification failed");
    Ok(format!(
        "{:06}",
        u64::from_be_bytes(digest.as_bytes()[..8].try_into()?) % 1_000_000
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dpapi_round_trip_handles_empty_input() {
        if let Ok(sealed) = dpapi_seal(&[]) {
            let unsealed = dpapi_unseal(&sealed).unwrap();
            assert!(unsealed.is_empty());
        }
    }

    #[test]
    fn corrupt_tls_record_maps_to_version_message() {
        // What a pre-TLS `KBL1` greeting from an older build looks like to
        // rustls, and what users should see instead of the raw TLS error.
        let legacy = std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            "received corrupt message of type InvalidContentType",
        );
        let mapped = tls_handshake_error(legacy).to_string();
        assert!(mapped.contains("Incompatible Tethr version"), "{mapped}");
        assert!(mapped.contains("Update Tethr on both laptops"), "{mapped}");
        assert!(!mapped.contains("InvalidContentType"), "{mapped}");

        let other = tls_handshake_error(std::io::Error::new(
            std::io::ErrorKind::ConnectionRefused,
            "connection refused",
        ))
        .to_string();
        assert!(other.contains("connection refused"), "{other}");
    }

    #[tokio::test]
    async fn legacy_plaintext_peer_gets_version_message() {
        use std::time::Duration;
        use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};

        // Minimal pre-TLS legacy peer (HEAD-era handshake): greet with a
        // plaintext `KBL1` + certificate exchange, then wait.
        let legacy_cert = Identity::generate().unwrap().cert.clone();
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let server = tokio::spawn(async move {
            let (mut tcp, _) = listener.accept().await.unwrap();
            tcp.write_all(b"KBL1").await.unwrap();
            tcp.write_u16(legacy_cert.len() as u16).await.unwrap();
            tcp.write_all(&legacy_cert).await.unwrap();
            tcp.flush().await.unwrap();
            let mut buf = [0u8; 1024];
            let _ = tokio::time::timeout(Duration::from_secs(5), tcp.read(&mut buf)).await;
        });

        let client = Identity::generate().unwrap();
        let tcp = tokio::net::TcpStream::connect(addr).await.unwrap();
        let err = client.handshake(tcp, true).await.unwrap_err();
        let text = format!("{err:#}");
        assert!(
            text.contains("Update Tethr on both laptops"),
            "expected version message, got: {text}"
        );
        assert!(!text.contains("InvalidContentType"), "{text}");
        server.abort();
    }

    #[test]
    fn zeroize_clears_buffer() {
        let mut buf = vec![0xA5u8; 64];
        zeroize_bytes(&mut buf);
        assert!(buf.iter().all(|&b| b == 0));
    }
}
