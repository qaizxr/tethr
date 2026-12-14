//! Each laptop proves possession of its certificate key on every connection.
//! Exchanging certificates establishes no trust. The pairing step binds trust
//! to the two authenticated endpoints and this particular TLS session.
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use std::{
    path::Path,
    ptr::{null, null_mut},
    sync::{Arc, OnceLock},
};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpStream,
};
use tokio_rustls::{
    TlsAcceptor, TlsConnector, TlsStream,
    rustls::{
        ClientConfig, RootCertStore, ServerConfig,
        crypto::CryptoProvider,
        pki_types::{CertificateDer, PrivatePkcs8KeyDer},
        server::WebPkiClientVerifier,
        version::TLS13,
    },
};
use windows_sys::Win32::{
    Foundation::{ERROR_FILE_NOT_FOUND, LocalFree},
    Security::Cryptography::*,
};

pub type Wire = TlsStream<TcpStream>;

#[derive(Serialize, Deserialize)]
pub struct Identity {
    cert: Vec<u8>,
    key: Vec<u8>,
    #[serde(skip)]
    session_only: bool,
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
            input.as_ptr(),
            size,
            null(),
            null_mut(),
            &mut output,
            &mut len,
        );
        NCryptCloseProtectionDescriptor(descriptor);
        ensure!(
            status == 0 && !output.is_null(),
            "Windows logon key unavailable ({status:#x})"
        );
        let bytes = std::slice::from_raw_parts(output, len as usize).to_vec();
        LocalFree(output.cast());
        Ok(bytes)
    }
}

fn logon_unseal(input: &[u8]) -> Result<Vec<u8>> {
    let size = input.len().try_into()?;
    let mut output = null_mut();
    let mut len = 0;
    unsafe {
        let status = NCryptUnprotectSecret(
            null_mut(),
            NCRYPT_SILENT_FLAG,
            input.as_ptr(),
            size,
            null(),
            null_mut(),
            &mut output,
            &mut len,
        );
        ensure!(
            status == 0 && !output.is_null(),
            "Windows logon key unavailable ({status:#x})"
        );
        let bytes = std::slice::from_raw_parts(output, len as usize).to_vec();
        LocalFree(output.cast());
        Ok(bytes)
    }
}

fn dpapi_seal(bytes: &[u8]) -> Result<Vec<u8>> {
    let input = CRYPT_INTEGER_BLOB {
        cbData: bytes.len().try_into()?,
        pbData: bytes.as_ptr().cast_mut(),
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
        let data = std::slice::from_raw_parts(out.pbData, out.cbData as usize).to_vec();
        LocalFree(out.pbData.cast());
        Ok(data)
    }
}

fn dpapi_unseal(bytes: &[u8]) -> Result<Vec<u8>> {
    let input = CRYPT_INTEGER_BLOB {
        cbData: bytes.len().try_into()?,
        pbData: bytes.as_ptr().cast_mut(),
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
        let data = std::slice::from_raw_parts(out.pbData, out.cbData as usize).to_vec();
        LocalFree(out.pbData.cast());
        Ok(data)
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
        let plain = serde_json::to_vec(&id)?;
        match dpapi_seal(&plain) {
            Ok(sealed) => {
                let mut out = tempfile::NamedTempFile::new_in(dir)?;
                out.write_all(&sealed)?;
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

    pub async fn handshake(&self, mut tcp: TcpStream, outbound: bool) -> Result<(Wire, String)> {
        tcp.set_nodelay(true)?;
        tcp.write_all(b"KBL1").await?;
        tcp.write_u16(self.cert.len().try_into()?).await?;
        tcp.write_all(&self.cert).await?;
        let mut magic = [0; 4];
        tcp.read_exact(&mut magic).await?;
        ensure!(&magic == b"KBL1", "Incompatible Tethr version");
        let n = tcp.read_u16().await? as usize;
        ensure!((128..=4096).contains(&n), "Invalid certificate length");
        let mut remote = vec![0; n];
        tcp.read_exact(&mut remote).await?;
        ensure!(remote != self.cert, "This is your own laptop");
        let mut roots = RootCertStore::empty();
        roots.add(CertificateDer::from(remote.clone()))?;
        let chain = vec![CertificateDer::from(self.cert.clone())];
        let key = PrivatePkcs8KeyDer::from(self.key.clone()).into();
        let provider = crypto_provider();
        let tls: Wire = if outbound {
            let config = ClientConfig::builder_with_provider(provider)
                .with_protocol_versions(&[&TLS13])?
                .with_root_certificates(roots)
                .with_client_auth_cert(chain, key)?;
            TlsConnector::from(Arc::new(config))
                .connect("kable.local".try_into()?, tcp)
                .await?
                .into()
        } else {
            let verify =
                WebPkiClientVerifier::builder_with_provider(Arc::new(roots), provider.clone())
                    .build()?;
            let config = ServerConfig::builder_with_provider(provider)
                .with_protocol_versions(&[&TLS13])?
                .with_client_cert_verifier(verify)
                .with_single_cert(chain, key)?;
            TlsAcceptor::from(Arc::new(config))
                .accept(tcp)
                .await?
                .into()
        };
        let cert = tls
            .get_ref()
            .1
            .peer_certificates()
            .and_then(|v| v.first())
            .context("Missing device identity")?;
        ensure!(cert.as_ref() == remote, "Peer identity changed");
        Ok((tls, blake3::hash(&remote).to_hex().to_string()))
    }
}

// Commit before revealing either nonce to prevent choosing a nonce to match
// a code on a different connection. No user-entered secret travels on the wire.
pub async fn pairing_code(wire: &mut Wire, initiator: bool) -> Result<String> {
    let label = b"EXPORTER-Channel-Binding";
    let binding = match wire {
        TlsStream::Client(w) => w
            .get_ref()
            .1
            .export_keying_material([0; 32], label, Some(&[]))?,
        TlsStream::Server(w) => w
            .get_ref()
            .1
            .export_keying_material([0; 32], label, Some(&[]))?,
    };
    let nonce = rand::random::<[u8; 32]>();
    let commit = |bytes: &[u8; 32], role: bool| {
        blake3::keyed_hash(&binding, &[&[role as u8][..], bytes].concat())
    };
    wire.write_all(commit(&nonce, initiator).as_bytes()).await?;
    let mut proof = [0; 32];
    wire.read_exact(&mut proof).await?;
    wire.write_all(&nonce).await?;
    let mut other = [0; 32];
    wire.read_exact(&mut other).await?;
    ensure!(
        commit(&other, !initiator).as_bytes() == &proof,
        "Pairing verification failed"
    );
    let ordered = if initiator {
        [nonce, other]
    } else {
        [other, nonce]
    };
    let digest = blake3::keyed_hash(&binding, ordered.as_flattened());
    Ok(format!(
        "{:06}",
        u64::from_be_bytes(digest.as_bytes()[..8].try_into()?) % 1_000_000
    ))
}
