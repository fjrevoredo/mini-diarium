//! Creation of the master `Key` from raw bytes.
//!
//! Both functions wipe the raw bytes before they return, on success and on error. The `Key`
//! is then the only named copy, and it wipes itself on drop, so a caller that returns early
//! with `?` leaves no raw key buffer behind.

use crate::auth::SecretBytes;
use crate::crypto::cipher;
use rand_core::{OsRng, RngCore};
use zeroize::Zeroizing;

/// Generates a fresh random master key.
pub(crate) fn generate_master_key() -> Result<cipher::Key, String> {
    let mut bytes = Zeroizing::new([0u8; 32]);
    OsRng.fill_bytes(bytes.as_mut());
    cipher::Key::from_slice(bytes.as_ref()).ok_or_else(|| "Invalid master key size".to_string())
}

/// Turns the bytes of an unwrapped key into a `Key`. Takes the bytes by value, so the source
/// copy cannot outlive this call.
pub(crate) fn key_from_secret(bytes: SecretBytes) -> Result<cipher::Key, String> {
    cipher::Key::from_slice(&bytes).ok_or_else(|| "Invalid master key size".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_generated_keys_are_random() {
        let first = generate_master_key().unwrap();
        let second = generate_master_key().unwrap();
        assert_ne!(first.as_bytes(), &[0u8; 32]);
        assert_ne!(first.as_bytes(), second.as_bytes());
    }

    #[test]
    fn test_key_from_secret_keeps_the_bytes_and_refuses_a_wrong_size() {
        let key = key_from_secret(SecretBytes(vec![7u8; 32])).unwrap();
        assert_eq!(key.as_bytes(), &[7u8; 32]);

        for size in [0, 31, 33] {
            let err = key_from_secret(SecretBytes(vec![7u8; size])).unwrap_err();
            assert_eq!(err, "Invalid master key size");
        }
    }

    /// The error paths rely on this: an early return drops these values, and the drop wipes
    /// them. The test does not compile if one of them loses the property.
    #[test]
    fn test_key_buffers_wipe_themselves_on_drop() {
        fn assert_wiped_on_drop<T: zeroize::ZeroizeOnDrop>() {}
        assert_wiped_on_drop::<Zeroizing<[u8; 32]>>();
        assert_wiped_on_drop::<SecretBytes>();
        assert_wiped_on_drop::<cipher::Key>();
    }
}
