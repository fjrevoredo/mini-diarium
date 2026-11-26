use argon2::{
    password_hash::{rand_core::OsRng, PasswordHash, PasswordHasher, PasswordVerifier, SaltString},
    Algorithm, Argon2, Params, Version,
};
use zeroize::Zeroizing;

/// Argon2id parameters: m=64MB (65536 KiB), t=3, p=4
const MEMORY_SIZE_KIB: u32 = 65536; // 64 MB
const ITERATIONS: u32 = 3;
const PARALLELISM: u32 = 4;

/// Error type for password operations
#[derive(Debug)]
pub enum PasswordError {
    HashingFailed(String),
    VerificationFailed(String),
    InvalidHash(String),
}

impl std::fmt::Display for PasswordError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            PasswordError::HashingFailed(msg) => write!(f, "Password hashing failed: {}", msg),
            PasswordError::VerificationFailed(msg) => {
                write!(f, "Password verification failed: {}", msg)
            }
            PasswordError::InvalidHash(msg) => write!(f, "Invalid password hash: {}", msg),
        }
    }
}

impl std::error::Error for PasswordError {}

/// Generates a cryptographically secure random salt
pub fn generate_salt() -> SaltString {
    SaltString::generate(&mut OsRng)
}

/// Hashes a password using Argon2id with specified parameters
///
/// # Arguments
/// * `password` - The password to hash (zeroized on every return path)
/// * `salt` - The salt to use for hashing
///
/// # Returns
/// The password hash in PHC string format
pub fn hash_password(password: String, salt: &SaltString) -> Result<String, PasswordError> {
    // Owned before the first fallible step, so every return path wipes it.
    let password = Zeroizing::new(password);

    // Create Argon2id instance with our parameters
    let params = Params::new(MEMORY_SIZE_KIB, ITERATIONS, PARALLELISM, None)
        .map_err(|e| PasswordError::HashingFailed(format!("Invalid parameters: {}", e)))?;

    let argon2 = Argon2::new(Algorithm::Argon2id, Version::V0x13, params);

    // Hash the password
    let password_hash = argon2
        .hash_password(password.as_bytes(), salt)
        .map_err(|e| PasswordError::HashingFailed(e.to_string()))?;

    Ok(password_hash.to_string())
}

/// Argon2id parameters stored in a password slot (format v2).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KdfParams {
    pub m_kib: u32,
    pub t: u32,
    pub p: u32,
}

impl KdfParams {
    /// The parameters every new password slot uses.
    pub const CURRENT: KdfParams = KdfParams {
        m_kib: MEMORY_SIZE_KIB,
        t: ITERATIONS,
        p: PARALLELISM,
    };

    /// Lowest and highest accepted values. A stored slot outside these bounds is refused
    /// before Argon2 runs, so a crafted slot cannot make an unlock allocate or iterate
    /// without limit.
    pub const MIN_M_KIB: u32 = 19_456;
    pub const MAX_M_KIB: u32 = 262_144;
    pub const MAX_T: u32 = 10;
    pub const MAX_P: u32 = 8;

    /// Whether the parameters are inside the accepted bounds.
    pub fn within_bounds(&self) -> bool {
        (Self::MIN_M_KIB..=Self::MAX_M_KIB).contains(&self.m_kib)
            && (1..=Self::MAX_T).contains(&self.t)
            && (1..=Self::MAX_P).contains(&self.p)
    }
}

/// HKDF `info` for the password-slot wrapping key (format v2). Domain-separates the
/// wrapping key from the raw Argon2id output.
const PASSWORD_SLOT_V2_INFO: &[u8] = b"mini-diarium:password-slot:v2";

/// Derives the 32-byte wrapping key of a format-v2 password slot.
///
/// `raw = Argon2id(v0x13, params)(password, salt)` (32 bytes), then
/// `HKDF-SHA256(ikm = raw, salt = none, info = PASSWORD_SLOT_V2_INFO)`. Neither value is ever
/// stored. Both live in zeroizing buffers. Refuses out-of-bounds parameters before Argon2
/// runs.
pub fn derive_password_slot_key_v2(
    password: &[u8],
    salt: &[u8],
    params: KdfParams,
) -> Result<Zeroizing<[u8; 32]>, PasswordError> {
    use hkdf::Hkdf;
    use sha2::Sha256;

    if !params.within_bounds() {
        return Err(PasswordError::HashingFailed(
            "Key derivation parameters out of bounds".to_string(),
        ));
    }
    let argon_params = Params::new(params.m_kib, params.t, params.p, Some(32))
        .map_err(|e| PasswordError::HashingFailed(format!("Invalid parameters: {}", e)))?;
    let argon2 = Argon2::new(Algorithm::Argon2id, Version::V0x13, argon_params);

    let mut raw = Zeroizing::new([0u8; 32]);
    argon2
        .hash_password_into(password, salt, raw.as_mut())
        .map_err(|e| PasswordError::HashingFailed(e.to_string()))?;

    let hk = Hkdf::<Sha256>::new(None, raw.as_ref());
    let mut wrapping_key = Zeroizing::new([0u8; 32]);
    hk.expand(PASSWORD_SLOT_V2_INFO, wrapping_key.as_mut())
        .map_err(|_| PasswordError::HashingFailed("HKDF expand failed".to_string()))?;
    Ok(wrapping_key)
}

/// Whether a stored PHC string names Argon2id v0x13 with parameters inside
/// [`KdfParams`] bounds. Cheap: parses the string, runs no KDF. Used to bound the legacy
/// slot reader before it runs Argon2.
pub fn phc_within_bounds(phc_hash: &str) -> bool {
    let Ok(parsed) = PasswordHash::new(phc_hash) else {
        return false;
    };
    if parsed.algorithm != argon2::ARGON2ID_IDENT {
        return false;
    }
    if parsed.version.is_some_and(|v| v != 0x13) {
        return false;
    }
    let Ok(params) = Params::try_from(&parsed) else {
        return false;
    };
    KdfParams {
        m_kib: params.m_cost(),
        t: params.t_cost(),
        p: params.p_cost(),
    }
    .within_bounds()
}

/// Derives a 32-byte key from a PHC hash string.
///
/// **Legacy read path only.** It reads journals and slots written before password-slot
/// format v2 (the v1/v2 journal layout and the original password-slot layout). New code must
/// not wrap anything with it: use [`derive_password_slot_key_v2`].
pub fn derive_key_from_phc_hash(phc_hash: &str) -> Result<Vec<u8>, String> {
    let parsed =
        PasswordHash::new(phc_hash).map_err(|e| format!("Failed to parse password hash: {}", e))?;
    let hash_value = parsed
        .hash
        .ok_or_else(|| "No hash in password hash string".to_string())?;
    let hash_bytes = Zeroizing::new(hash_value.as_bytes().to_vec());
    if hash_bytes.len() < 32 {
        return Err("Hash too short for key derivation".to_string());
    }
    Ok(hash_bytes[..32].to_vec())
}

/// Verifies a password against a stored hash
///
/// # Arguments
/// * `password` - The password to verify (zeroized on every return path)
/// * `hash_string` - The stored password hash in PHC string format
///
/// # Returns
/// `Ok(())` if the password matches, `Err` otherwise
pub fn verify_password(password: String, hash_string: &str) -> Result<(), PasswordError> {
    // Owned before the first fallible step, so the parse-error return also wipes it.
    let password = Zeroizing::new(password);

    // Parse the stored hash
    let parsed_hash =
        PasswordHash::new(hash_string).map_err(|e| PasswordError::InvalidHash(e.to_string()))?;

    // Create Argon2 instance
    let argon2 = Argon2::default();

    // Verify the password
    argon2
        .verify_password(password.as_bytes(), &parsed_hash)
        .map_err(|e| PasswordError::VerificationFailed(e.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_generate_salt() {
        let salt1 = generate_salt();
        let salt2 = generate_salt();

        // Salts should be different
        assert_ne!(salt1.as_str(), salt2.as_str());

        // Salts should be the expected length (22 characters in base64)
        assert_eq!(salt1.as_str().len(), 22);
        assert_eq!(salt2.as_str().len(), 22);
    }

    #[test]
    fn test_hash_password_success() {
        let password = "my_secure_password_123".to_string();
        let salt = generate_salt();

        let result = hash_password(password, &salt);
        assert!(result.is_ok());

        let hash = result.unwrap();
        // Hash should start with $argon2id$ prefix
        assert!(hash.starts_with("$argon2id$"));
        // Hash should contain our parameters
        assert!(hash.contains("m=65536"));
        assert!(hash.contains("t=3"));
        assert!(hash.contains("p=4"));
    }

    #[test]
    fn test_hash_password_deterministic() {
        let password1 = "same_password".to_string();
        let password2 = "same_password".to_string();
        let salt = generate_salt();

        let hash1 = hash_password(password1, &salt).unwrap();
        let hash2 = hash_password(password2, &salt).unwrap();

        // Same password and salt should produce the same hash
        assert_eq!(hash1, hash2);
    }

    #[test]
    fn test_hash_password_different_salts() {
        let password1 = "same_password".to_string();
        let password2 = "same_password".to_string();
        let salt1 = generate_salt();
        let salt2 = generate_salt();

        let hash1 = hash_password(password1, &salt1).unwrap();
        let hash2 = hash_password(password2, &salt2).unwrap();

        // Same password with different salts should produce different hashes
        assert_ne!(hash1, hash2);
    }

    #[test]
    fn test_verify_password_correct() {
        let password = "correct_password".to_string();
        let salt = generate_salt();
        let hash = hash_password(password.clone(), &salt).unwrap();

        let result = verify_password(password, &hash);
        assert!(result.is_ok());
    }

    #[test]
    fn test_verify_password_incorrect() {
        let password = "correct_password".to_string();
        let wrong_password = "wrong_password".to_string();
        let salt = generate_salt();
        let hash = hash_password(password, &salt).unwrap();

        let result = verify_password(wrong_password, &hash);
        assert!(result.is_err());
        assert!(matches!(
            result.unwrap_err(),
            PasswordError::VerificationFailed(_)
        ));
    }

    #[test]
    fn test_verify_password_invalid_hash() {
        let password = "some_password".to_string();
        let invalid_hash = "not_a_valid_hash";

        let result = verify_password(password, invalid_hash);
        assert!(result.is_err());
        assert!(matches!(result.unwrap_err(), PasswordError::InvalidHash(_)));
    }

    #[test]
    fn test_verify_password_empty() {
        let password = "".to_string();
        let salt = generate_salt();
        let hash = hash_password(password.clone(), &salt).unwrap();

        let result = verify_password(password, &hash);
        assert!(result.is_ok());
    }

    #[test]
    fn test_verify_password_unicode() {
        let password = "пароль🔐密码".to_string();
        let salt = generate_salt();
        let hash = hash_password(password.clone(), &salt).unwrap();

        let result = verify_password(password, &hash);
        assert!(result.is_ok());
    }

    #[test]
    fn test_hash_long_password() {
        let password = "a".repeat(1000);
        let salt = generate_salt();

        let result = hash_password(password, &salt);
        assert!(result.is_ok());
    }
}
