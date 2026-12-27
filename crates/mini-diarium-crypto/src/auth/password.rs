use crate::auth::SecretBytes;
use crate::crypto::password::KdfParams;
use crate::crypto::{cipher, password as pwd};
use zeroize::{ZeroizeOnDrop, Zeroizing};

/// Auth method that wraps/unwraps the master key using a password (Argon2id + AES-256-GCM).
///
/// # Password-slot format v2 (written by [`PasswordMethod::wrap_master_key`])
///
/// ```text
/// header: "MDP2" | format u8 = 2 | kdf u8 = 2 (Argon2id) | argon2 version u8 = 0x13
///         | m_kib u32 LE | t u32 LE | p u32 LE | salt_len u8 | salt
/// sealed: nonce (12) | ciphertext (32) | tag (16)
/// ```
///
/// The wrapping key is `HKDF-SHA256(Argon2id(password, salt), info =
/// "mini-diarium:password-slot:v2")` and is never stored. The whole header is the AES-GCM
/// associated data, so a changed salt or parameter fails like a wrong password. The AES-GCM
/// tag is the password check; no password hash is stored. Every field is bounds-checked
/// before Argon2 runs.
///
/// # Original layout (read only)
///
/// `[phc_len u32 LE][phc string][nonce ‖ ciphertext ‖ tag]`. Still unwrapped, so older
/// journals and snapshots open; [`is_current_password_slot_format`] tells callers to
/// re-wrap it. Its first four bytes are a small length and can never equal the v2 magic.
#[derive(ZeroizeOnDrop)]
pub struct PasswordMethod {
    pub password: String,
}

/// Magic prefix of a format-v2 password slot.
const V2_MAGIC: [u8; 4] = *b"MDP2";
const V2_FORMAT: u8 = 2;
const V2_KDF_ARGON2ID: u8 = 2;
const V2_ARGON2_VERSION: u8 = 0x13;
/// Magic, format, kdf, version, m, t, p, salt_len.
const V2_FIXED_HEADER_LEN: usize = 4 + 1 + 1 + 1 + 4 + 4 + 4 + 1;
const V2_SALT_LEN: usize = 16;
const MIN_SALT_LEN: usize = 16;
const MAX_SALT_LEN: usize = 64;
const MASTER_KEY_LEN: usize = 32;
/// Nonce + wrapped 32-byte master key + tag.
const SEALED_LEN: usize = 12 + MASTER_KEY_LEN + 16;
/// Upper bound for the PHC string of an original-layout slot (a real one is about 97 bytes).
const LEGACY_MAX_PHC_LEN: usize = 256;

/// Whether `wrapped` is a password slot in the current format (v2).
///
/// `false` means the slot uses the original layout (or is malformed) and should be re-wrapped
/// with [`PasswordMethod::wrap_master_key`] once the password is at hand. Reads only the
/// header; runs no KDF.
pub fn is_current_password_slot_format(wrapped: &[u8]) -> bool {
    parse_v2(wrapped).is_ok()
}

/// A parsed, bounds-checked format-v2 blob. Borrowed from the input.
struct V2Blob<'a> {
    params: KdfParams,
    salt: &'a [u8],
    header: &'a [u8],
    sealed: &'a [u8],
}

fn read_u32_le(bytes: &[u8], at: usize) -> u32 {
    let mut word = [0u8; 4];
    word.copy_from_slice(&bytes[at..at + 4]);
    u32::from_le_bytes(word)
}

fn parse_v2(wrapped: &[u8]) -> Result<V2Blob<'_>, String> {
    const ERR: &str = "Invalid wrapped key: malformed password slot";
    if wrapped.len() < V2_FIXED_HEADER_LEN || wrapped[..4] != V2_MAGIC {
        return Err(ERR.to_string());
    }
    if wrapped[4] != V2_FORMAT || wrapped[5] != V2_KDF_ARGON2ID || wrapped[6] != V2_ARGON2_VERSION {
        return Err(ERR.to_string());
    }
    let params = KdfParams {
        m_kib: read_u32_le(wrapped, 7),
        t: read_u32_le(wrapped, 11),
        p: read_u32_le(wrapped, 15),
    };
    if !params.within_bounds() {
        return Err(ERR.to_string());
    }
    let salt_len = wrapped[19] as usize;
    if !(MIN_SALT_LEN..=MAX_SALT_LEN).contains(&salt_len) {
        return Err(ERR.to_string());
    }
    let header_len = V2_FIXED_HEADER_LEN + salt_len;
    if wrapped.len() != header_len + SEALED_LEN {
        return Err(ERR.to_string());
    }
    Ok(V2Blob {
        params,
        salt: &wrapped[V2_FIXED_HEADER_LEN..header_len],
        header: &wrapped[..header_len],
        sealed: &wrapped[header_len..],
    })
}

/// Builds the v2 header for `params` and `salt`.
fn v2_header(params: KdfParams, salt: &[u8]) -> Vec<u8> {
    let mut header = Vec::with_capacity(V2_FIXED_HEADER_LEN + salt.len());
    header.extend_from_slice(&V2_MAGIC);
    header.push(V2_FORMAT);
    header.push(V2_KDF_ARGON2ID);
    header.push(V2_ARGON2_VERSION);
    header.extend_from_slice(&params.m_kib.to_le_bytes());
    header.extend_from_slice(&params.t.to_le_bytes());
    header.extend_from_slice(&params.p.to_le_bytes());
    header.push(salt.len() as u8);
    header.extend_from_slice(salt);
    header
}

impl PasswordMethod {
    pub fn new(password: String) -> Self {
        Self { password }
    }

    /// Wraps the master key for storage in password-slot format v2. Returns the blob.
    pub fn wrap_master_key(&self, master_key: &[u8]) -> Result<Vec<u8>, String> {
        self.wrap_master_key_with(master_key, KdfParams::CURRENT)
    }

    /// Produces a real v2 password slot at the lowest accepted cost for fixtures.
    #[cfg(any(test, feature = "test-support"))]
    pub fn wrap_master_key_for_tests(&self, master_key: &[u8]) -> Result<Vec<u8>, String> {
        self.wrap_master_key_with(master_key, FAST)
    }

    fn wrap_master_key_with(
        &self,
        master_key: &[u8],
        params: KdfParams,
    ) -> Result<Vec<u8>, String> {
        use rand_core::{OsRng, RngCore};
        if master_key.len() != MASTER_KEY_LEN {
            return Err("Invalid master key size".to_string());
        }
        let mut salt = [0u8; V2_SALT_LEN];
        OsRng.fill_bytes(&mut salt);

        let wrapping_key =
            pwd::derive_password_slot_key_v2(self.password.as_bytes(), &salt, params)
                .map_err(|e| e.to_string())?;
        let wrap_key =
            cipher::Key::from_slice(wrapping_key.as_ref()).ok_or("Invalid wrapping key size")?;
        drop(wrapping_key);

        let mut blob = v2_header(params, &salt);
        let sealed = cipher::encrypt_with_aad(&wrap_key, master_key, &blob)
            .map_err(|e| format!("Failed to encrypt master key: {}", e))?;
        blob.extend_from_slice(&sealed);
        Ok(blob)
    }

    /// Unwraps the master key from a `wrapped_key` blob using the password.
    ///
    /// Reads format v2 and the original layout. Returns `Err("Incorrect password")` if the
    /// password is wrong; a malformed or out-of-bounds blob fails before any KDF runs.
    pub fn unwrap_master_key(&self, wrapped: &[u8]) -> Result<SecretBytes, String> {
        if wrapped.len() >= 4 && wrapped[..4] == V2_MAGIC {
            self.unwrap_v2(wrapped)
        } else {
            self.unwrap_original_layout(wrapped)
        }
    }

    fn unwrap_v2(&self, wrapped: &[u8]) -> Result<SecretBytes, String> {
        let blob = parse_v2(wrapped)?;
        let wrapping_key =
            pwd::derive_password_slot_key_v2(self.password.as_bytes(), blob.salt, blob.params)
                .map_err(|e| e.to_string())?;
        let wrap_key =
            cipher::Key::from_slice(wrapping_key.as_ref()).ok_or("Invalid wrapping key size")?;
        drop(wrapping_key);
        let master_key = cipher::decrypt_with_aad(&wrap_key, blob.sealed, blob.header)
            .map_err(|_| "Incorrect password".to_string())?;
        Ok(SecretBytes(master_key))
    }

    fn unwrap_original_layout(&self, wrapped: &[u8]) -> Result<SecretBytes, String> {
        if wrapped.len() < 4 {
            return Err("Invalid wrapped key: too short".to_string());
        }
        let phc_len = read_u32_le(wrapped, 0) as usize;
        if phc_len == 0 || phc_len > LEGACY_MAX_PHC_LEN {
            return Err("Invalid wrapped key: malformed password slot".to_string());
        }
        if wrapped.len() != 4 + phc_len + SEALED_LEN {
            return Err("Invalid wrapped key: malformed password slot".to_string());
        }
        let phc_hash = std::str::from_utf8(&wrapped[4..4 + phc_len])
            .map_err(|_| "Invalid wrapped key: non-UTF8 phc hash".to_string())?;
        // Bound the stored parameters before Argon2 runs on them.
        if !pwd::phc_within_bounds(phc_hash) {
            return Err("Invalid wrapped key: malformed password slot".to_string());
        }
        let encrypted_master = &wrapped[4 + phc_len..];

        pwd::verify_password(self.password.clone(), phc_hash)
            .map_err(|_| "Incorrect password".to_string())?;

        let wrapping_key_bytes =
            Zeroizing::new(pwd::derive_key_from_phc_hash(phc_hash).map_err(|e| e.to_string())?);
        let wrap_key =
            cipher::Key::from_slice(&wrapping_key_bytes).ok_or("Invalid wrapping key size")?;

        let master_key = cipher::decrypt(&wrap_key, encrypted_master)
            .map_err(|_| "Incorrect password".to_string())?;
        Ok(SecretBytes(master_key))
    }

    /// Wraps in the original layout. Test fixtures only: lets dependent crates build a
    /// journal as an older release wrote it, to test reading and upgrading it.
    #[cfg(any(test, feature = "test-support"))]
    pub fn wrap_master_key_original_layout_for_tests(
        &self,
        master_key: &[u8],
    ) -> Result<Vec<u8>, String> {
        let salt = pwd::generate_salt();
        let phc_hash =
            pwd::hash_password(self.password.clone(), &salt).map_err(|e| e.to_string())?;
        let wrapping_key_bytes =
            Zeroizing::new(pwd::derive_key_from_phc_hash(&phc_hash).map_err(|e| e.to_string())?);
        let wrap_key =
            cipher::Key::from_slice(&wrapping_key_bytes).ok_or("Invalid wrapping key size")?;
        let encrypted = cipher::encrypt(&wrap_key, master_key)
            .map_err(|e| format!("Failed to encrypt master key: {}", e))?;
        let phc_bytes = phc_hash.as_bytes();
        let mut result = Vec::with_capacity(4 + phc_bytes.len() + encrypted.len());
        result.extend_from_slice(&(phc_bytes.len() as u32).to_le_bytes());
        result.extend_from_slice(phc_bytes);
        result.extend_from_slice(&encrypted);
        Ok(result)
    }
}

#[cfg(any(test, feature = "test-support"))]
/// The lowest accepted parameters, so tests that run many KDFs stay fast.
const FAST: KdfParams = KdfParams {
    m_kib: KdfParams::MIN_M_KIB,
    t: 1,
    p: 1,
};

#[cfg(test)]
mod tests {
    use super::*;

    fn random_master_key() -> Vec<u8> {
        use rand_core::OsRng;
        use rand_core::RngCore;
        let mut key = vec![0u8; 32];
        OsRng.fill_bytes(&mut key);
        key
    }

    fn fast_wrap(password: &str, master_key: &[u8]) -> Vec<u8> {
        PasswordMethod::new(password.to_string())
            .wrap_master_key_for_tests(master_key)
            .unwrap()
    }

    #[test]
    fn test_wrap_unwrap_roundtrip() {
        let master_key = random_master_key();
        let method = PasswordMethod::new("my_secure_password".to_string());

        let wrapped = method.wrap_master_key(&master_key).unwrap();
        let recovered = method.unwrap_master_key(&wrapped).unwrap();

        assert_eq!(master_key, recovered);
    }

    #[test]
    fn test_new_wrap_uses_format_v2_with_current_params() {
        let master_key = random_master_key();
        let wrapped = PasswordMethod::new("pw".to_string())
            .wrap_master_key(&master_key)
            .unwrap();
        assert!(is_current_password_slot_format(&wrapped));
        let blob = parse_v2(&wrapped).unwrap();
        assert_eq!(blob.params, KdfParams::CURRENT);
        assert_eq!(blob.salt.len(), V2_SALT_LEN);
        assert_eq!(
            wrapped.len(),
            V2_FIXED_HEADER_LEN + V2_SALT_LEN + SEALED_LEN
        );
    }

    #[test]
    fn test_wrong_password_fails() {
        let master_key = random_master_key();
        let wrapped = fast_wrap("correct_password", &master_key);
        let result = PasswordMethod::new("wrong_password".to_string()).unwrap_master_key(&wrapped);
        assert_eq!(result.unwrap_err(), "Incorrect password");
    }

    #[test]
    fn test_different_wraps_same_password() {
        let master_key = random_master_key();
        let method = PasswordMethod::new("password".to_string());
        let wrapped1 = fast_wrap("password", &master_key);
        let wrapped2 = fast_wrap("password", &master_key);
        assert_ne!(wrapped1, wrapped2, "fresh salt and nonce per wrap");
        assert_eq!(method.unwrap_master_key(&wrapped1).unwrap(), master_key);
        assert_eq!(method.unwrap_master_key(&wrapped2).unwrap(), master_key);
    }

    #[test]
    fn test_stored_params_are_used_for_unwrap() {
        let master_key = random_master_key();
        let wrapped = fast_wrap("pw", &master_key);
        assert_eq!(parse_v2(&wrapped).unwrap().params, FAST);
        let recovered = PasswordMethod::new("pw".to_string())
            .unwrap_master_key(&wrapped)
            .unwrap();
        assert_eq!(recovered, master_key);
    }

    #[test]
    fn test_every_tampered_byte_fails() {
        // Header (magic, ids, params, salt length, salt), nonce, ciphertext and tag are all
        // authenticated or checked: flipping any single byte must not unwrap.
        let master_key = random_master_key();
        let wrapped = fast_wrap("pw", &master_key);
        let method = PasswordMethod::new("pw".to_string());
        for i in 0..wrapped.len() {
            let mut tampered = wrapped.clone();
            tampered[i] ^= 0x01;
            assert!(
                method.unwrap_master_key(&tampered).is_err(),
                "byte {i} was not protected"
            );
        }
    }

    fn header_with(params: KdfParams, salt_len: usize) -> Vec<u8> {
        let mut blob = v2_header(params, &vec![7u8; salt_len]);
        blob.extend_from_slice(&[0u8; SEALED_LEN]);
        blob
    }

    #[test]
    fn test_out_of_bounds_header_is_rejected_before_the_kdf() {
        let method = PasswordMethod::new("pw".to_string());
        let huge_m = KdfParams {
            m_kib: u32::MAX,
            ..FAST
        };
        let cases = [
            header_with(huge_m, 16),
            header_with(
                KdfParams {
                    m_kib: KdfParams::MAX_M_KIB + 1,
                    ..FAST
                },
                16,
            ),
            header_with(
                KdfParams {
                    m_kib: KdfParams::MIN_M_KIB - 1,
                    ..FAST
                },
                16,
            ),
            header_with(KdfParams { t: 0, ..FAST }, 16),
            header_with(
                KdfParams {
                    t: KdfParams::MAX_T + 1,
                    ..FAST
                },
                16,
            ),
            header_with(KdfParams { p: 0, ..FAST }, 16),
            header_with(
                KdfParams {
                    p: KdfParams::MAX_P + 1,
                    ..FAST
                },
                16,
            ),
            header_with(FAST, MIN_SALT_LEN - 1),
            header_with(FAST, MAX_SALT_LEN + 1),
        ];
        let start = std::time::Instant::now();
        for blob in &cases {
            assert_eq!(
                method.unwrap_master_key(blob).unwrap_err(),
                "Invalid wrapped key: malformed password slot"
            );
        }
        // Nine refusals with no Argon2 run are near-instant; one bounded KDF alone is slower.
        assert!(start.elapsed() < std::time::Duration::from_millis(500));
    }

    #[test]
    fn test_wrong_ids_and_lengths_are_rejected() {
        let master_key = random_master_key();
        let good = fast_wrap("pw", &master_key);
        let method = PasswordMethod::new("pw".to_string());
        for (index, value) in [(4usize, 3u8), (5, 1), (6, 0x10)] {
            let mut blob = good.clone();
            blob[index] = value;
            assert!(!is_current_password_slot_format(&blob));
            assert_eq!(
                method.unwrap_master_key(&blob).unwrap_err(),
                "Invalid wrapped key: malformed password slot"
            );
        }
        let mut longer = good.clone();
        longer.push(0);
        assert!(method.unwrap_master_key(&longer).is_err());
        assert!(method.unwrap_master_key(&good[..good.len() - 1]).is_err());
        assert!(method.unwrap_master_key(&good[..10]).is_err());
    }

    #[test]
    fn test_short_blob_fails() {
        let method = PasswordMethod::new("password".to_string());
        assert!(method.unwrap_master_key(&[0u8; 3]).is_err());
        assert!(method.unwrap_master_key(&[]).is_err());
    }

    #[test]
    fn test_wrap_refuses_a_master_key_of_the_wrong_size() {
        let method = PasswordMethod::new("pw".to_string());
        assert!(method.wrap_master_key_with(&[1u8; 16], FAST).is_err());
    }

    #[test]
    fn test_original_layout_still_unwraps() {
        let master_key = random_master_key();
        let method = PasswordMethod::new("old_password".to_string());
        let wrapped = method
            .wrap_master_key_original_layout_for_tests(&master_key)
            .unwrap();
        assert!(!is_current_password_slot_format(&wrapped));
        assert_eq!(method.unwrap_master_key(&wrapped).unwrap(), master_key);
        assert_eq!(
            PasswordMethod::new("wrong".to_string())
                .unwrap_master_key(&wrapped)
                .unwrap_err(),
            "Incorrect password"
        );
    }

    #[test]
    fn test_original_layout_is_bounded_before_the_kdf() {
        let master_key = random_master_key();
        let method = PasswordMethod::new("pw".to_string());
        let good = method
            .wrap_master_key_original_layout_for_tests(&master_key)
            .unwrap();
        let phc_len = read_u32_le(&good, 0) as usize;
        let phc = std::str::from_utf8(&good[4..4 + phc_len])
            .unwrap()
            .to_string();

        // An oversized length prefix.
        let mut oversized = good.clone();
        oversized[..4].copy_from_slice(&(LEGACY_MAX_PHC_LEN as u32 + 1).to_le_bytes());
        assert!(method.unwrap_master_key(&oversized).is_err());

        // A PHC string with out-of-bounds parameters, same length so only the bound fails.
        let hostile = phc.replace("m=65536", "m=99999999");
        let mut rebuilt = Vec::new();
        rebuilt.extend_from_slice(&(hostile.len() as u32).to_le_bytes());
        rebuilt.extend_from_slice(hostile.as_bytes());
        rebuilt.extend_from_slice(&good[4 + phc_len..]);
        let start = std::time::Instant::now();
        assert_eq!(
            method.unwrap_master_key(&rebuilt).unwrap_err(),
            "Invalid wrapped key: malformed password slot"
        );
        assert!(start.elapsed() < std::time::Duration::from_millis(500));

        // A wrong sealed length.
        assert!(method.unwrap_master_key(&good[..good.len() - 1]).is_err());
    }

    #[test]
    fn test_the_two_layouts_cannot_be_confused() {
        // An original-layout length prefix is at most LEGACY_MAX_PHC_LEN, far below the
        // little-endian value of the v2 magic, so neither reader accepts the other's blob.
        assert!(u32::from_le_bytes(V2_MAGIC) as usize > LEGACY_MAX_PHC_LEN);
        let master_key = random_master_key();
        let method = PasswordMethod::new("pw".to_string());
        let original = method
            .wrap_master_key_original_layout_for_tests(&master_key)
            .unwrap();
        assert_ne!(original[..4], V2_MAGIC);
        assert!(parse_v2(&original).is_err());
        let v2 = fast_wrap("pw", &master_key);
        assert!(method.unwrap_original_layout(&v2).is_err());
    }

    #[test]
    fn test_no_stored_window_yields_a_wrapping_key() {
        // Without the password, no 32 bytes of a v2 slot — used directly or through the v2
        // HKDF step — decrypt its sealed master key.
        use hkdf::Hkdf;
        use sha2::Sha256;
        let master_key = random_master_key();
        let wrapped = fast_wrap("pw", &master_key);
        let blob = parse_v2(&wrapped).unwrap();
        for start in 0..=wrapped.len() - 32 {
            let window = &wrapped[start..start + 32];
            let mut expanded = [0u8; 32];
            Hkdf::<Sha256>::new(None, window)
                .expand(b"mini-diarium:password-slot:v2", &mut expanded)
                .unwrap();
            for candidate in [window, &expanded[..]] {
                let key = cipher::Key::from_slice(candidate).unwrap();
                assert!(cipher::decrypt_with_aad(&key, blob.sealed, blob.header).is_err());
                assert!(cipher::decrypt(&key, blob.sealed).is_err());
            }
        }
    }
}
