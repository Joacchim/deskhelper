use base64::Engine;
use dh_ports::{Cert, PortError, PortResult, RootCert, Thumbprint, TrustStore};
use windows::core::w;
use windows::Win32::Security::Cryptography::{
    CertAddEncodedCertificateToStore, CertCloseStore, CertDeleteCertificateFromStore, CertEnumCertificatesInStore,
    CertFindCertificateInStore, CertGetCertificateContextProperty, CertNameToStrW, CertOpenStore, CERT_CONTEXT,
    CERT_FIND_SHA1_HASH, CERT_OPEN_STORE_FLAGS, CERT_QUERY_ENCODING_TYPE, CERT_SHA1_HASH_PROP_ID,
    CERT_STORE_ADD_REPLACE_EXISTING, CERT_STORE_PROV_SYSTEM_W, CERT_SYSTEM_STORE_LOCAL_MACHINE_ID,
    CERT_SYSTEM_STORE_LOCATION_SHIFT, CERT_X500_NAME_STR, CRYPT_INTEGER_BLOB, HCERTSTORE, PKCS_7_ASN_ENCODING,
    X509_ASN_ENCODING,
};

use crate::error::port;

const PORT: &str = "TrustStore";

fn encoding() -> CERT_QUERY_ENCODING_TYPE {
    CERT_QUERY_ENCODING_TYPE(X509_ASN_ENCODING.0 | PKCS_7_ASN_ENCODING.0)
}

/// The machine's Trusted Root store, which `uiAccess` and our signatures chain to (D11).
#[derive(Debug, Default)]
pub struct WinRoots;

/// The open machine Root store, closed on drop.
struct Store(HCERTSTORE);

impl Store {
    #[allow(unsafe_code)]
    fn open() -> PortResult<Self> {
        let flags = CERT_OPEN_STORE_FLAGS(CERT_SYSTEM_STORE_LOCAL_MACHINE_ID << CERT_SYSTEM_STORE_LOCATION_SHIFT);
        // SAFETY: the provider takes a NUL-terminated store name, which `w!` makes static.
        let store = unsafe {
            CertOpenStore(
                CERT_STORE_PROV_SYSTEM_W,
                CERT_QUERY_ENCODING_TYPE(0),
                None,
                flags,
                Some(w!("Root").as_ptr().cast()),
            )
        }
        .map_err(|e| port(PORT, "CertOpenStore(Root)", e))?;
        Ok(Self(store))
    }

    /// The certificate with this SHA-1 thumbprint, owned by the caller.
    #[allow(unsafe_code)]
    fn find(&self, thumbprint: &Thumbprint) -> Option<*const CERT_CONTEXT> {
        let mut hash = hex_bytes(thumbprint.as_str())?;
        let blob = CRYPT_INTEGER_BLOB { cbData: hash.len() as u32, pbData: hash.as_mut_ptr() };
        // SAFETY: `blob` points into `hash`, alive for the call.
        let found = unsafe {
            CertFindCertificateInStore(self.0, encoding(), 0, CERT_FIND_SHA1_HASH, Some((&raw const blob).cast()), None)
        };
        (!found.is_null()).then_some(found)
    }
}

impl Drop for Store {
    #[allow(unsafe_code)]
    fn drop(&mut self) {
        // SAFETY: the store was opened by `open` and is closed once.
        let _ = unsafe { CertCloseStore(Some(self.0), 0) };
    }
}

fn hex_bytes(text: &str) -> Option<Vec<u8>> {
    (0..text.len()).step_by(2).map(|i| u8::from_str_radix(text.get(i..i + 2)?, 16).ok()).collect()
}

impl TrustStore for WinRoots {
    #[allow(unsafe_code)]
    fn add_root(&mut self, cert: &Cert) -> PortResult<()> {
        let der = base64::engine::general_purpose::STANDARD
            .decode(&cert.der_base64)
            .map_err(|e| PortError::new(PORT, false, format!("{}: not base64: {e}", cert.subject)))?;
        let store = Store::open()?;
        // SAFETY: `der` is alive for the call; no context is asked back.
        unsafe {
            CertAddEncodedCertificateToStore(
                Some(store.0),
                X509_ASN_ENCODING,
                &der,
                CERT_STORE_ADD_REPLACE_EXISTING,
                None,
            )
        }
        .map_err(|e| port(PORT, "CertAddEncodedCertificateToStore", e))
    }

    #[allow(unsafe_code)]
    fn remove_root(&mut self, thumbprint: &Thumbprint) -> PortResult<()> {
        let store = Store::open()?;
        let Some(cert) = store.find(thumbprint) else { return Ok(()) };
        // SAFETY: `cert` was found in the open store; deleting it also frees the context.
        unsafe { CertDeleteCertificateFromStore(cert) }.map_err(|e| port(PORT, "CertDeleteCertificateFromStore", e))
    }

    #[allow(unsafe_code)]
    fn roots(&self) -> PortResult<Vec<RootCert>> {
        let store = Store::open()?;
        let mut out = Vec::new();
        let mut previous: Option<*const CERT_CONTEXT> = None;
        loop {
            // SAFETY: each call frees the previous context and returns the next, or null at the end.
            let cert = unsafe { CertEnumCertificatesInStore(store.0, previous) };
            if cert.is_null() {
                break;
            }
            // SAFETY: `cert` is a live context of the open store.
            if let Some((thumbprint, subject)) = unsafe { identity(cert) } {
                out.push(RootCert { thumbprint, subject });
            }
            previous = Some(cert);
        }
        Ok(out)
    }
}

/// A certificate's SHA-1 thumbprint and its subject as an X.500 string, e.g.
/// `CN=deskhelper release 2026-12`.
///
/// # Safety
/// `cert` must be null or a live certificate context.
#[allow(unsafe_code)]
pub(crate) unsafe fn identity(cert: *const CERT_CONTEXT) -> Option<(Thumbprint, String)> {
    if cert.is_null() {
        return None;
    }
    let mut hash = [0u8; 20];
    let mut len = hash.len() as u32;
    // SAFETY: `hash` holds `len` bytes; the caller passes a live context.
    unsafe {
        CertGetCertificateContextProperty(cert, CERT_SHA1_HASH_PROP_ID, Some(hash.as_mut_ptr().cast()), &mut len)
    }
    .ok()?;
    let thumbprint = Thumbprint::parse(&hex::encode(&hash[..len as usize]))?;
    // SAFETY: a live context always has its certificate info.
    let name = unsafe { &(*(*cert).pCertInfo).Subject };
    // SAFETY: the first call sizes the buffer, the second fills it.
    let size = unsafe { CertNameToStrW(X509_ASN_ENCODING, name, CERT_X500_NAME_STR, None) };
    let mut buf = vec![0u16; size as usize];
    // SAFETY: as above.
    unsafe { CertNameToStrW(X509_ASN_ENCODING, name, CERT_X500_NAME_STR, Some(&mut buf)) };
    Some((thumbprint, crate::wide::from_wide(&buf)))
}
