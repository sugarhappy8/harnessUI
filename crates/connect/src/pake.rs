//! Symmetric SPAKE2 key exchange, TLS-exporter confirmation MACs, and `pair_key` derivation (CN1.4).

use hkdf::Hkdf;
use hmac::{Hmac, KeyInit, Mac};
use sha2::Sha256;
use spake2::{Ed25519Group, Identity, Password, Spake2};
use thiserror::Error;
use zeroize::Zeroizing;

use crate::code::PairCode;
use crate::identity::{DeviceId, PairKey};

/// SPAKE2 symmetric identity string (connect-p1.md 3.3).
pub const SPAKE2_IDENTITY: &[u8] = b"harnessui pair-code v1";
/// TLS exporter label for SPAKE2 confirmation salt (32 bytes).
pub const PAIR_CODE_EXPORTER_LABEL: &[u8] = b"harnessui pair code v1";
/// TLS exporter label for `pair_key` derivation (32 bytes).
pub const PAIR_KEY_EXPORTER_LABEL: &[u8] = b"harnessui pair key v1";
/// HKDF info string for SPAKE2 confirmation key.
pub const CONFIRM_HKDF_INFO: &[u8] = b"confirm";
/// HKDF info string for `pair_key`.
pub const PAIR_KEY_HKDF_INFO: &[u8] = b"harnessui pair v1";

#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum PakeError {
    #[error("SPAKE2 exchange failed")]
    SpakeFailed,
}

/// Which side is proving knowledge of the SPAKE2 key.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConfirmRole {
    Guest,
    Host,
}

impl ConfirmRole {
    const fn label(self) -> &'static [u8] {
        match self {
            Self::Guest => b"guest",
            Self::Host => b"host",
        }
    }
}

/// Single-use symmetric SPAKE2 session over `Ed25519Group`.
pub struct PakeSession {
    state: Spake2<Ed25519Group>,
}

impl PakeSession {
    /// Starts symmetric SPAKE2 using the 6-digit pairing code as password.
    #[must_use]
    pub fn start(code: &PairCode) -> (Self, Vec<u8>) {
        let (state, outbound) = Spake2::<Ed25519Group>::start_symmetric(
            &Password::new(code.as_digits().as_bytes()),
            &Identity::new(SPAKE2_IDENTITY),
        );
        (Self { state }, outbound)
    }

    /// Completes SPAKE2 with the peer's message, returning the shared key `K` in zeroised memory.
    pub fn finish(self, peer_message: &[u8]) -> Result<Zeroizing<Vec<u8>>, PakeError> {
        let key = self
            .state
            .finish(peer_message)
            .map_err(|_| PakeError::SpakeFailed)?;
        Ok(Zeroizing::new(key))
    }
}

/// Constant-time byte-slice comparison.
#[must_use]
pub fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (x, y) in a.iter().zip(b) {
        diff |= x ^ y;
    }
    std::hint::black_box(diff) == 0
}

/// Builds the 64-byte exporter context `host_id || guest_id`.
#[must_use]
pub fn id_context(host_id: &DeviceId, guest_id: &DeviceId) -> [u8; 64] {
    let mut ctx = [0u8; 64];
    ctx[..32].copy_from_slice(host_id.as_bytes());
    ctx[32..].copy_from_slice(guest_id.as_bytes());
    ctx
}

/// Derives `k_conf = HKDF-SHA256(salt = exporter(32, "harnessui pair code v1", host_id || guest_id), ikm = K, info = "confirm")`.
#[must_use]
pub fn derive_confirm_key(exporter_32: &[u8; 32], shared_k: &[u8]) -> Zeroizing<[u8; 32]> {
    let hk = Hkdf::<Sha256>::new(Some(exporter_32), shared_k);
    let mut out = Zeroizing::new([0u8; 32]);
    hk.expand(CONFIRM_HKDF_INFO, &mut *out)
        .expect("32-byte HKDF-SHA256 output is always valid");
    out
}

/// Computes `HMAC-SHA256(k_conf, role || host_id || guest_id || m_host || m_guest)`.
#[must_use]
pub fn compute_confirm_mac(
    k_conf: &[u8; 32],
    role: ConfirmRole,
    host_id: &DeviceId,
    guest_id: &DeviceId,
    m_host: &[u8],
    m_guest: &[u8],
) -> [u8; 32] {
    let mut mac =
        <Hmac<Sha256> as KeyInit>::new_from_slice(k_conf).expect("HMAC takes any key size");
    mac.update(role.label());
    mac.update(host_id.as_bytes());
    mac.update(guest_id.as_bytes());
    mac.update(m_host);
    mac.update(m_guest);
    let out: [u8; 32] = mac.finalize().into_bytes().into();
    out
}

/// Verifies a confirmation MAC in constant time.
#[must_use]
pub fn verify_confirm_mac(
    k_conf: &[u8; 32],
    role: ConfirmRole,
    host_id: &DeviceId,
    guest_id: &DeviceId,
    m_host: &[u8],
    m_guest: &[u8],
    provided: &[u8],
) -> bool {
    let expected = compute_confirm_mac(k_conf, role, host_id, guest_id, m_host, m_guest);
    constant_time_eq(&expected, provided)
}

/// Derives `pair_key = HKDF-SHA256(salt, ikm = exporter(32, "harnessui pair key v1", host_id || guest_id), info = "harnessui pair v1")`.
#[must_use]
pub fn derive_pair_key(salt: &[u8], exporter_32: &[u8; 32]) -> PairKey {
    let hk = Hkdf::<Sha256>::new(Some(salt), exporter_32);
    let mut out = [0u8; 32];
    hk.expand(PAIR_KEY_HKDF_INFO, &mut out)
        .expect("32-byte HKDF-SHA256 output is always valid");
    PairKey::from_bytes(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::identity::DeviceKey;

    #[test]
    fn spake2_with_a_different_code_fails_confirmation() {
        let host_id = DeviceKey::generate().device_id();
        let guest_id = DeviceKey::generate().device_id();
        let exporter = [0x42u8; 32];

        let host_code = PairCode::parse("123456").unwrap();
        let wrong_code = PairCode::parse("654321").unwrap();

        let (host_pake, m_host) = PakeSession::start(&host_code);
        let (guest_pake, m_guest) = PakeSession::start(&wrong_code);

        let k_host = host_pake.finish(&m_guest).unwrap();
        let k_guest = guest_pake.finish(&m_host).unwrap();

        let k_conf_host = derive_confirm_key(&exporter, &k_host);
        let k_conf_guest = derive_confirm_key(&exporter, &k_guest);

        let guest_mac = compute_confirm_mac(
            &k_conf_guest,
            ConfirmRole::Guest,
            &host_id,
            &guest_id,
            &m_host,
            &m_guest,
        );
        assert!(!verify_confirm_mac(
            &k_conf_host,
            ConfirmRole::Guest,
            &host_id,
            &guest_id,
            &m_host,
            &m_guest,
            &guest_mac,
        ));
    }

    #[test]
    fn confirmation_binds_both_endpoint_ids() {
        let host_id = DeviceKey::generate().device_id();
        let guest_id = DeviceKey::generate().device_id();
        let attacker_id = DeviceKey::generate().device_id();
        let exporter = [0x77u8; 32];
        let code = PairCode::parse("482910").unwrap();

        let (host_pake, m_host) = PakeSession::start(&code);
        let (guest_pake, m_guest) = PakeSession::start(&code);
        let k_host = host_pake.finish(&m_guest).unwrap();
        let k_guest = guest_pake.finish(&m_host).unwrap();
        assert_eq!(&*k_host, &*k_guest);

        let k_conf = derive_confirm_key(&exporter, &k_host);
        let guest_mac = compute_confirm_mac(
            &k_conf,
            ConfirmRole::Guest,
            &host_id,
            &guest_id,
            &m_host,
            &m_guest,
        );
        // Valid with matching IDs.
        assert!(verify_confirm_mac(
            &k_conf,
            ConfirmRole::Guest,
            &host_id,
            &guest_id,
            &m_host,
            &m_guest,
            &guest_mac,
        ));
        // Fails if host ID is substituted.
        assert!(!verify_confirm_mac(
            &k_conf,
            ConfirmRole::Guest,
            &attacker_id,
            &guest_id,
            &m_host,
            &m_guest,
            &guest_mac,
        ));
        // Fails if guest ID is substituted.
        assert!(!verify_confirm_mac(
            &k_conf,
            ConfirmRole::Guest,
            &host_id,
            &attacker_id,
            &m_host,
            &m_guest,
            &guest_mac,
        ));
        // Fails if roles are swapped (guest MAC replayed as host MAC).
        assert!(!verify_confirm_mac(
            &k_conf,
            ConfirmRole::Host,
            &host_id,
            &guest_id,
            &m_host,
            &m_guest,
            &guest_mac,
        ));
    }
}
