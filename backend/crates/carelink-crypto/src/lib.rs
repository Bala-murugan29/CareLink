//! Cryptographic primitives for CareLink Agents:
//! - Ed25519 signing and verification over canonical A2A envelopes
//! - AES-256-GCM field-level encryption for PII/PHI with key identifier and AAD binding
//! - Keyed HMAC-SHA256 blind indexing for exact lookup on encrypted columns
//! - SHA-256 hash chaining for tamper-evident append-only audit logs

use aes_gcm::{
    aead::{Aead, KeyInit, Payload},
    Aes256Gcm, Nonce,
};
use base64::{engine::general_purpose::STANDARD as BASE64, Engine as _};
use carelink_proto::Envelope;
use ed25519_dalek::{
    pkcs8::{DecodePrivateKey, DecodePublicKey, EncodePublicKey},
    Signature, Signer, SigningKey, Verifier, VerifyingKey,
};
use hmac::{Hmac, Mac};
use rand::{rngs::OsRng, RngCore};
use secrecy::{ExposeSecret, SecretString};
use sha2::{Digest, Sha256};
use thiserror::Error;

type HmacSha256 = Hmac<Sha256>;

const CIPHERTEXT_VERSION: u8 = 1;
const NONCE_LEN: usize = 12;
const KEY_LEN: usize = 32;

#[derive(Debug, Error)]
pub enum CryptoError {
    #[error("invalid key material: {0}")]
    InvalidKey(&'static str),
    #[error("encryption failed")]
    EncryptFailed,
    #[error("decryption failed")]
    DecryptFailed,
    #[error("invalid ciphertext format")]
    InvalidCiphertext,
    #[error("invalid utf-8 in decrypted plaintext")]
    InvalidUtf8,
    #[error("invalid signature")]
    InvalidSignature,
}

/// Holds service-level symmetric keys (AES-256-GCM + HMAC-SHA256) in memory.
/// Intentionally omits `Debug` printing of key bytes.
pub struct FieldCipher {
    key_id: String,
    cipher: Aes256Gcm,
    blind_index_key: [u8; KEY_LEN],
}

impl std::fmt::Debug for FieldCipher {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("FieldCipher")
            .field("key_id", &self.key_id)
            .finish_non_exhaustive()
    }
}

impl FieldCipher {
    pub fn from_base64(
        key_id: impl Into<String>,
        enc_key_b64: &SecretString,
        blind_key_b64: &SecretString,
    ) -> Result<Self, CryptoError> {
        let enc_bytes = decode_32_bytes(enc_key_b64.expose_secret())?;
        let blind_bytes = decode_32_bytes(blind_key_b64.expose_secret())?;
        Self::from_raw(key_id, enc_bytes, blind_bytes)
    }

    pub fn from_raw(
        key_id: impl Into<String>,
        enc_key: [u8; KEY_LEN],
        blind_index_key: [u8; KEY_LEN],
    ) -> Result<Self, CryptoError> {
        let key_id = key_id.into();
        if key_id.is_empty() || key_id.len() > 250 {
            return Err(CryptoError::InvalidKey("key_id must be 1..=250 bytes"));
        }
        let cipher =
            Aes256Gcm::new_from_slice(&enc_key).map_err(|_| CryptoError::InvalidKey("aes key"))?;
        Ok(Self {
            key_id,
            cipher,
            blind_index_key,
        })
    }

    pub fn key_id(&self) -> &str {
        &self.key_id
    }

    /// Encrypts bytes as: `[version: 1][key_id_len: 1][key_id][nonce: 12][ciphertext+tag]`.
    pub fn encrypt_bytes(&self, plaintext: &[u8], aad: &str) -> Result<Vec<u8>, CryptoError> {
        let mut nonce_bytes = [0u8; NONCE_LEN];
        OsRng.fill_bytes(&mut nonce_bytes);
        let nonce = Nonce::from_slice(&nonce_bytes);
        let ciphertext = self
            .cipher
            .encrypt(
                nonce,
                Payload {
                    msg: plaintext,
                    aad: aad.as_bytes(),
                },
            )
            .map_err(|_| CryptoError::EncryptFailed)?;

        let kid = self.key_id.as_bytes();
        let mut out = Vec::with_capacity(2 + kid.len() + NONCE_LEN + ciphertext.len());
        out.push(CIPHERTEXT_VERSION);
        out.push(kid.len() as u8);
        out.extend_from_slice(kid);
        out.extend_from_slice(&nonce_bytes);
        out.extend_from_slice(&ciphertext);
        Ok(out)
    }

    pub fn encrypt_str(&self, plaintext: &str, aad: &str) -> Result<Vec<u8>, CryptoError> {
        self.encrypt_bytes(plaintext.as_bytes(), aad)
    }

    pub fn decrypt_bytes(&self, blob: &[u8], aad: &str) -> Result<Vec<u8>, CryptoError> {
        if blob.len() < 2 + NONCE_LEN + 16 {
            return Err(CryptoError::InvalidCiphertext);
        }
        if blob[0] != CIPHERTEXT_VERSION {
            return Err(CryptoError::InvalidCiphertext);
        }
        let kid_len = blob[1] as usize;
        let header_len = 2 + kid_len;
        if blob.len() < header_len + NONCE_LEN + 16 {
            return Err(CryptoError::InvalidCiphertext);
        }
        let nonce = Nonce::from_slice(&blob[header_len..header_len + NONCE_LEN]);
        let ciphertext = &blob[header_len + NONCE_LEN..];
        self.cipher
            .decrypt(
                nonce,
                Payload {
                    msg: ciphertext,
                    aad: aad.as_bytes(),
                },
            )
            .map_err(|_| CryptoError::DecryptFailed)
    }

    pub fn decrypt_str(&self, blob: &[u8], aad: &str) -> Result<String, CryptoError> {
        let bytes = self.decrypt_bytes(blob, aad)?;
        String::from_utf8(bytes).map_err(|_| CryptoError::InvalidUtf8)
    }

    /// Computes a deterministic HMAC-SHA256 blind index for exact-match queries.
    pub fn blind_index(&self, domain: &str, value: &str) -> Vec<u8> {
        let mut mac = <HmacSha256 as hmac::Mac>::new_from_slice(&self.blind_index_key)
            .expect("HMAC accepts any key size");
        let normalized = value.trim().to_ascii_uppercase();
        mac.update(domain.as_bytes());
        mac.update(&[0u8]);
        mac.update(normalized.as_bytes());
        mac.finalize().into_bytes().to_vec()
    }
}

/// Ed25519 agent identity used to sign outbound A2A envelopes.
pub struct AgentSigner {
    key_id: String,
    signing_key: SigningKey,
}

impl std::fmt::Debug for AgentSigner {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AgentSigner")
            .field("key_id", &self.key_id)
            .finish_non_exhaustive()
    }
}

impl AgentSigner {
    /// Loads an Ed25519 private key from base64 (32-byte raw seed) or PKCS#8 PEM.
    pub fn from_secret(key_id: impl Into<String>, secret: &SecretString) -> Result<Self, CryptoError> {
        let raw_owned = secret.expose_secret().trim().replace("\\n", "\n");
        let raw = raw_owned.as_str();
        let signing_key = if raw.starts_with("-----BEGIN") {
            SigningKey::from_pkcs8_pem(raw)
                .map_err(|_| CryptoError::InvalidKey("ed25519 pkcs8 pem"))?
        } else {
            let seed = decode_32_bytes(raw)?;
            SigningKey::from_bytes(&seed)
        };
        Ok(Self {
            key_id: key_id.into(),
            signing_key,
        })
    }

    pub fn generate(key_id: impl Into<String>) -> Self {
        let signing_key = SigningKey::generate(&mut OsRng);
        Self {
            key_id: key_id.into(),
            signing_key,
        }
    }

    pub fn key_id(&self) -> &str {
        &self.key_id
    }

    pub fn verifying_key(&self) -> VerifyingKey {
        self.signing_key.verifying_key()
    }

    pub fn public_key_bytes(&self) -> [u8; 32] {
        self.signing_key.verifying_key().to_bytes()
    }

    pub fn public_key_pem(&self) -> Result<String, CryptoError> {
        self.signing_key
            .verifying_key()
            .to_public_key_pem(Default::default())
            .map_err(|_| CryptoError::InvalidKey("encode public key pem"))
    }

    /// Signs a canonical digest of `envelope` (excluding `signature`) and writes `key_id` + `signature`.
    pub fn sign_envelope(&self, envelope: &mut Envelope) {
        envelope.key_id = self.key_id.clone();
        let canonical = canonical_envelope_bytes(envelope);
        let sig: Signature = self.signing_key.sign(&canonical);
        envelope.signature = sig.to_bytes().to_vec();
    }
}

/// Parses an Ed25519 public key from SPKI PEM, 32-byte raw base64, or 64-char hex.
pub fn parse_verifying_key(input: &str) -> Result<VerifyingKey, CryptoError> {
    let trimmed = input.trim();
    if trimmed.starts_with("-----BEGIN") {
        VerifyingKey::from_public_key_pem(trimmed)
            .map_err(|_| CryptoError::InvalidKey("ed25519 public key pem"))
    } else if trimmed.len() == 64 && trimmed.chars().all(|c| c.is_ascii_hexdigit()) {
        let bytes = hex::decode(trimmed).map_err(|_| CryptoError::InvalidKey("hex"))?;
        verifying_key_from_slice(&bytes)
    } else {
        let bytes = BASE64
            .decode(trimmed)
            .map_err(|_| CryptoError::InvalidKey("base64 public key"))?;
        verifying_key_from_slice(&bytes)
    }
}

pub fn verifying_key_from_slice(bytes: &[u8]) -> Result<VerifyingKey, CryptoError> {
    let arr: [u8; 32] = bytes
        .try_into()
        .map_err(|_| CryptoError::InvalidKey("ed25519 public key must be 32 bytes"))?;
    VerifyingKey::from_bytes(&arr).map_err(|_| CryptoError::InvalidKey("invalid ed25519 point"))
}

/// Verifies an Ed25519 signature over the canonical envelope bytes.
pub fn verify_envelope(envelope: &Envelope, key: &VerifyingKey) -> Result<(), CryptoError> {
    let sig =
        Signature::from_slice(&envelope.signature).map_err(|_| CryptoError::InvalidSignature)?;
    let canonical = canonical_envelope_bytes(envelope);
    key.verify(&canonical, &sig)
        .map_err(|_| CryptoError::InvalidSignature)
}

/// Length-prefixed canonical byte encoding of `Envelope` (excluding `signature`).
/// Both gRPC and JSON HTTP fallback envelopes produce identical bytes for the same message.
pub fn canonical_envelope_bytes(env: &Envelope) -> Vec<u8> {
    let mut buf = Vec::with_capacity(256 + env.payload.len());
    buf.extend_from_slice(b"CARELINK_A2A_V1\0");
    push_str(&mut buf, &env.message_id);
    push_str(&mut buf, &env.correlation_id);
    push_str(&mut buf, &env.idempotency_key);
    push_str(&mut buf, &env.sender_id);
    push_str(&mut buf, &env.receiver_id);
    buf.extend_from_slice(&env.r#type.to_be_bytes());
    push_str(&mut buf, &env.schema_version);
    buf.extend_from_slice(&env.created_at_ms.to_be_bytes());
    buf.extend_from_slice(&env.expires_at_ms.to_be_bytes());
    push_str(&mut buf, &env.consent_ref);
    push_str(&mut buf, &env.trace_id);
    push_str(&mut buf, &env.key_id);
    push_bytes(&mut buf, &env.payload);
    buf
}

pub fn envelope_sha256(env: &Envelope) -> Vec<u8> {
    sha256_bytes(&canonical_envelope_bytes(env))
}

pub fn sha256_bytes(data: &[u8]) -> Vec<u8> {
    let mut hasher = Sha256::new();
    hasher.update(data);
    hasher.finalize().to_vec()
}

pub fn sha256_hex(data: &[u8]) -> String {
    hex::encode(sha256_bytes(data))
}

/// Genesis hash used when `audit_log` has no prior entry.
pub fn genesis_audit_hash() -> Vec<u8> {
    vec![0u8; 32]
}

/// Computes `SHA-256(prev_hash || canonical_fields)` for tamper-evident audit chaining.
#[allow(clippy::too_many_arguments)]
pub fn compute_audit_entry_hash(
    prev_hash: &[u8],
    id: &str,
    occurred_at_rfc3339: &str,
    actor_type: &str,
    actor_id: &str,
    action: &str,
    entity_type: Option<&str>,
    entity_id: Option<&str>,
    purpose: Option<&str>,
    consent_id: Option<&str>,
    detail_json: &str,
) -> Vec<u8> {
    let mut buf = Vec::with_capacity(256 + detail_json.len());
    push_bytes(&mut buf, prev_hash);
    push_str(&mut buf, id);
    push_str(&mut buf, occurred_at_rfc3339);
    push_str(&mut buf, actor_type);
    push_str(&mut buf, actor_id);
    push_str(&mut buf, action);
    push_str(&mut buf, entity_type.unwrap_or(""));
    push_str(&mut buf, entity_id.unwrap_or(""));
    push_str(&mut buf, purpose.unwrap_or(""));
    push_str(&mut buf, consent_id.unwrap_or(""));
    push_str(&mut buf, detail_json);
    sha256_bytes(&buf)
}

fn push_str(buf: &mut Vec<u8>, s: &str) {
    push_bytes(buf, s.as_bytes());
}

fn push_bytes(buf: &mut Vec<u8>, b: &[u8]) {
    buf.extend_from_slice(&(b.len() as u64).to_be_bytes());
    buf.extend_from_slice(b);
}

fn decode_32_bytes(b64: &str) -> Result<[u8; KEY_LEN], CryptoError> {
    let trimmed = b64.trim();
    if trimmed.is_empty() {
        return Err(CryptoError::InvalidKey("key cannot be empty"));
    }
    let decoded = BASE64
        .decode(trimmed)
        .map_err(|_| CryptoError::InvalidKey("expected base64-encoded 32-byte key"))?;
    decoded
        .try_into()
        .map_err(|_| CryptoError::InvalidKey("key must decode to exactly 32 bytes"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn field_cipher_roundtrip_and_aad_binding() {
        let cipher = FieldCipher::from_raw("k1", [7u8; 32], [9u8; 32]).unwrap();
        let ct1 = cipher.encrypt_str("POL123456789", "case:policy").unwrap();
        let ct2 = cipher.encrypt_str("POL123456789", "case:policy").unwrap();
        assert_ne!(ct1, ct2, "fresh nonces must yield distinct ciphertexts");
        assert_eq!(
            cipher.decrypt_str(&ct1, "case:policy").unwrap(),
            "POL123456789"
        );
        assert!(cipher.decrypt_str(&ct1, "wrong:aad").is_err());
    }

    #[test]
    fn blind_index_is_deterministic_and_domain_separated() {
        let cipher = FieldCipher::from_raw("k1", [7u8; 32], [9u8; 32]).unwrap();
        assert_eq!(
            cipher.blind_index("policy", " pol123 "),
            cipher.blind_index("policy", "POL123")
        );
        assert_ne!(
            cipher.blind_index("policy", "POL123"),
            cipher.blind_index("phone", "POL123")
        );
    }

    #[test]
    fn ed25519_envelope_sign_and_tamper_detection() {
        let signer = AgentSigner::generate("hosp-k1");
        let mut env = Envelope {
            message_id: "0193f2a4-7b1e-7c2a-9d11-5e0a8b1c2d33".into(),
            correlation_id: "corr-1".into(),
            idempotency_key: "idem-1".into(),
            sender_id: "hosp_001".into(),
            receiver_id: "ins_001".into(),
            r#type: 1,
            schema_version: "1.0".into(),
            created_at_ms: 1_700_000_000_000,
            expires_at_ms: 1_700_000_060_000,
            consent_ref: "consent-1".into(),
            trace_id: "trace-1".into(),
            payload: br#"{"case_id":"c1"}"#.to_vec(),
            signature: vec![],
            key_id: String::new(),
        };
        signer.sign_envelope(&mut env);
        let pem = signer.public_key_pem().unwrap();
        let vk = parse_verifying_key(&pem).unwrap();
        verify_envelope(&env, &vk).unwrap();

        env.payload.push(b' ');
        assert!(verify_envelope(&env, &vk).is_err());
    }

    #[test]
    fn audit_hash_chain_changes_on_mutation() {
        let h1 = compute_audit_entry_hash(
            &genesis_audit_hash(),
            "id-1",
            "2026-12-17T00:00:00Z",
            "USER",
            "u-1",
            "CASE_CREATED",
            Some("case"),
            Some("c-1"),
            Some("ADMISSION"),
            None,
            "{}",
        );
        let h2 = compute_audit_entry_hash(
            &h1,
            "id-2",
            "2026-12-17T00:01:00Z",
            "AGENT",
            "a-1",
            "ELIGIBILITY_RETURNED",
            Some("case"),
            Some("c-1"),
            None,
            None,
            "{}",
        );
        assert_ne!(h1, h2);
        let tampered = compute_audit_entry_hash(
            &genesis_audit_hash(),
            "id-2",
            "2026-12-17T00:01:00Z",
            "AGENT",
            "a-1",
            "ELIGIBILITY_RETURNED",
            Some("case"),
            Some("c-1"),
            None,
            None,
            "{}",
        );
        assert_ne!(h2, tampered);
    }
}
