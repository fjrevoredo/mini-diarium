//! Image validation and row-level CRUD against the `images` / `entry_images` tables.

use super::thumbnail::{persist_image_storage_metadata, prepare_image_storage_metadata};
use super::{ImageData, PictureError};
use crate::crypto::cipher;
use crate::db::queries::with_write_transaction;
use crate::db::schema::DatabaseConnection;
use base64::{engine::general_purpose, Engine as _};
use rusqlite::params;
use std::collections::BTreeSet;

use crate::db::queries::MAX_STORED_BLOB_BYTES;

/// Limits of a new picture. Phone panoramas are about 16,000 pixels wide, and the largest camera
/// pictures have 108 million pixels.
const MAX_IMAGE_SIDE: u32 = 32_768;
const MAX_IMAGE_PIXELS: u64 = 120_000_000;

/// Refuses a picture whose header declares too many pixels, before a decode reserves memory for
/// them. A file of a few hundred bytes can declare gigabytes.
fn check_image_dimensions(plaintext_bytes: &[u8]) -> Result<(), String> {
    let (width, height) = image::ImageReader::new(std::io::Cursor::new(plaintext_bytes))
        .with_guessed_format()
        .map_err(|e| format!("Failed to read image header: {e}"))?
        .into_dimensions()
        .map_err(|e| format!("Failed to read image header: {e}"))?;
    if width > MAX_IMAGE_SIDE
        || height > MAX_IMAGE_SIDE
        || u64::from(width) * u64::from(height) > MAX_IMAGE_PIXELS
    {
        return Err(format!(
            "Image has too many pixels. The maximum is {MAX_IMAGE_SIDE} pixels for each side \
             and {} million pixels in total.",
            MAX_IMAGE_PIXELS / 1_000_000
        ));
    }
    Ok(())
}

fn validate_image_for_storage(mime_type: &str, plaintext_bytes: &[u8]) -> Result<(), String> {
    if plaintext_bytes.is_empty() {
        return Err("Image data is empty".to_string());
    }

    if plaintext_bytes.len() > MAX_STORED_BLOB_BYTES {
        return Err(format!(
            "Image is too large. Maximum supported size is {} MB.",
            MAX_STORED_BLOB_BYTES / 1_048_576
        ));
    }

    let detected_mime = detect_image_mime_type(plaintext_bytes).ok_or_else(|| {
        "Image data is not a valid supported PNG, JPEG, GIF, WebP, or BMP file".to_string()
    })?;

    if !matches!(
        mime_type,
        "image/png" | "image/jpeg" | "image/gif" | "image/webp" | "image/bmp"
    ) {
        return Err(
            "Unsupported image MIME type. Supported formats are PNG, JPEG, GIF, WebP, and BMP."
                .to_string(),
        );
    }

    if mime_type != detected_mime {
        return Err("Image data does not match its declared MIME type".to_string());
    }

    Ok(())
}

fn detect_image_mime_type(plaintext_bytes: &[u8]) -> Option<&'static str> {
    if plaintext_bytes.starts_with(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]) {
        return Some("image/png");
    }

    if plaintext_bytes.len() >= 3
        && plaintext_bytes[0] == 0xFF
        && plaintext_bytes[1] == 0xD8
        && plaintext_bytes[2] == 0xFF
    {
        return Some("image/jpeg");
    }

    if plaintext_bytes.starts_with(b"GIF87a") || plaintext_bytes.starts_with(b"GIF89a") {
        return Some("image/gif");
    }

    if plaintext_bytes.len() >= 12
        && &plaintext_bytes[0..4] == b"RIFF"
        && &plaintext_bytes[8..12] == b"WEBP"
    {
        return Some("image/webp");
    }

    if plaintext_bytes.starts_with(b"BM") {
        return Some("image/bmp");
    }

    None
}

/// Stores a new image (or returns the existing one if an identical image is already stored).
#[cfg(test)]
pub fn upsert_image(
    db: &DatabaseConnection,
    mime_type: &str,
    plaintext_bytes: &[u8],
) -> Result<i64, String> {
    Ok(store_picture(db, mime_type, plaintext_bytes)?)
}

/// Stores a new image (or returns the existing one if an identical image is already stored).
///
/// Computes an HKDF-SHA256 fingerprint of the plaintext bytes, encrypts the bytes,
/// and `INSERT OR IGNORE`s into `images`. Returns the id of the existing or newly inserted row.
/// The error tells whether the picture itself is the reason.
pub(super) fn store_picture(
    db: &DatabaseConnection,
    mime_type: &str,
    plaintext_bytes: &[u8],
) -> Result<i64, PictureError> {
    validate_image_for_storage(mime_type, plaintext_bytes).map_err(PictureError::Unreadable)?;
    let fingerprint = cipher::image_fingerprint(db.key(), plaintext_bytes);
    // An entry whose picture is already stored must stay editable, also if the picture is from
    // a version without these limits.
    if !is_stored(db, &fingerprint)? {
        check_image_dimensions(plaintext_bytes).map_err(PictureError::Unreadable)?;
    }
    let metadata = prepare_image_storage_metadata(db, plaintext_bytes)?;

    let encrypted = super::super::encrypt_for_storage(db.key(), plaintext_bytes, "image")?;
    let now = chrono::Utc::now().to_rfc3339();

    with_write_transaction(db, || {
        db.conn()
            .execute(
                "INSERT OR IGNORE INTO images (
                 fingerprint,
                 mime_type,
                 data,
                 created_at,
                 thumbnail_data,
                 thumbnail_mime_type,
                 width,
                 height,
                 byte_size,
                 thumbnail_version
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
                params![
                    &fingerprint,
                    mime_type,
                    &encrypted,
                    &now,
                    &metadata.thumbnail_encrypted,
                    &metadata.thumbnail_mime_type,
                    metadata.width,
                    metadata.height,
                    metadata.byte_size,
                    metadata.thumbnail_version,
                ],
            )
            .map_err(|e| format!("Failed to upsert image: {}", e))?;

        let id: i64 = db
            .conn()
            .query_row(
                "SELECT id FROM images WHERE fingerprint = ?1",
                params![&fingerprint],
                |row| row.get(0),
            )
            .map_err(|e| format!("Failed to fetch image id: {}", e))?;

        persist_image_storage_metadata(db, id, &metadata)?;

        Ok(id)
    })
    .map_err(PictureError::Failed)
}

fn is_stored(db: &DatabaseConnection, fingerprint: &str) -> Result<bool, String> {
    db.conn()
        .query_row(
            "SELECT EXISTS (SELECT 1 FROM images WHERE fingerprint = ?1)",
            [fingerprint],
            |row| row.get(0),
        )
        .map_err(|e| format!("Failed to look up image: {e}"))
}

/// Capture references before changing links or cascading an entry deletion.
pub(crate) fn entry_image_ids(
    db: &DatabaseConnection,
    entry_id: i64,
) -> Result<BTreeSet<i64>, String> {
    let mut stmt = db
        .conn()
        .prepare("SELECT image_id FROM entry_images WHERE entry_id = ?1")
        .map_err(|e| format!("Failed to prepare image links: {e}"))?;
    let ids = stmt
        .query_map([entry_id], |row| row.get(0))
        .map_err(|e| format!("Failed to query image links: {e}"))?;
    ids.collect::<Result<_, _>>()
        .map_err(|e| format!("Failed to read image links: {e}"))
}

/// Within the caller's write transaction, link new images first and leave
/// unchanged links alone. Only removed references can make a blob unused.
pub(crate) fn replace_entry_image_links(
    db: &DatabaseConnection,
    entry_id: i64,
    image_ids: &[i64],
) -> Result<(), String> {
    let previous = entry_image_ids(db, entry_id)?;
    let next: BTreeSet<_> = image_ids.iter().copied().collect();
    add_entry_image_links(db, entry_id, next.difference(&previous).copied())?;
    remove_entry_image_links(db, entry_id, previous.difference(&next).copied())
}

/// Newly inserted entries have no prior links, so they can skip the lookup.
pub(crate) fn add_entry_image_links(
    db: &DatabaseConnection,
    entry_id: i64,
    image_ids: impl IntoIterator<Item = i64>,
) -> Result<(), String> {
    for image_id in image_ids {
        db.conn()
            .execute(
                "INSERT INTO entry_images (entry_id, image_id) VALUES (?1, ?2)",
                params![entry_id, image_id],
            )
            .map_err(|e| format!("Failed to insert entry_images row: {e}"))?;
    }
    Ok(())
}

fn remove_entry_image_links(
    db: &DatabaseConnection,
    entry_id: i64,
    image_ids: impl IntoIterator<Item = i64>,
) -> Result<(), String> {
    for image_id in image_ids {
        db.conn()
            .execute(
                "DELETE FROM entry_images WHERE entry_id = ?1 AND image_id = ?2",
                params![entry_id, image_id],
            )
            .map_err(|e| format!("Failed to remove image link: {e}"))?;
        delete_image_if_unused(db, image_id)?;
    }
    Ok(())
}

pub(crate) fn delete_image_if_unused(db: &DatabaseConnection, image_id: i64) -> Result<(), String> {
    db.conn()
        .execute(
            "DELETE FROM images WHERE id = ?1 AND NOT EXISTS (
            SELECT 1 FROM entry_images WHERE image_id = ?1
        )",
            [image_id],
        )
        .map_err(|e| format!("Failed to remove unused image: {e}"))?;
    Ok(())
}

/// Returns all decrypted images associated with an entry, in insertion order.
pub fn get_images_for_entry(
    db: &DatabaseConnection,
    entry_id: i64,
) -> Result<Vec<ImageData>, String> {
    let mut stmt = db
        .conn()
        .prepare(
            "SELECT i.id, i.mime_type, i.data \
             FROM images i \
             JOIN entry_images ei ON i.id = ei.image_id \
             WHERE ei.entry_id = ?1",
        )
        .map_err(|e| format!("Failed to prepare get_images_for_entry: {}", e))?;

    let rows: Vec<(i64, String, Vec<u8>)> = stmt
        .query_map(params![entry_id], |row| {
            Ok((
                row.get::<_, i64>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, Vec<u8>>(2)?,
            ))
        })
        .map_err(|e| format!("Failed to query images for entry: {}", e))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| format!("Failed to read image row: {}", e))?;

    rows.into_iter()
        .map(|(id, mime_type, encrypted)| {
            let plaintext = super::super::decrypt_bytes(db.key(), &encrypted, "image")?;
            let data_base64 = general_purpose::STANDARD.encode(&plaintext);
            Ok(ImageData {
                id,
                mime_type,
                data_base64,
            })
        })
        .collect()
}

/// Returns one decrypted image by id.
pub fn get_image_by_id(
    db: &DatabaseConnection,
    image_id: i64,
) -> Result<Option<ImageData>, String> {
    let result = db.conn().query_row(
        "SELECT id, mime_type, data FROM images WHERE id = ?1",
        params![image_id],
        |row| {
            Ok((
                row.get::<_, i64>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, Vec<u8>>(2)?,
            ))
        },
    );

    match result {
        Ok((id, mime_type, encrypted)) => {
            let plaintext = super::super::decrypt_bytes(db.key(), &encrypted, "image")?;
            let data_base64 = general_purpose::STANDARD.encode(&plaintext);
            Ok(Some(ImageData {
                id,
                mime_type,
                data_base64,
            }))
        }
        Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
        Err(e) => Err(format!("Failed to fetch image by id: {}", e)),
    }
}

/// Checks whether a row with the given `id` exists in the `images` table.
pub(super) fn image_exists(db: &DatabaseConnection, id: i64) -> Result<bool, String> {
    let count: i64 = db
        .conn()
        .query_row(
            "SELECT COUNT(*) FROM images WHERE id = ?1",
            params![id],
            |row| row.get(0),
        )
        .map_err(|e| format!("Failed to check image existence: {}", e))?;
    Ok(count > 0)
}

/// Removes images that are not referenced by any entry_images row.
///
/// Reserved for explicit integrity maintenance in fixtures.
/// Journal-wide: never call it between storing a blob and linking it in the same write unit
/// (see `with_write_transaction`).
#[cfg(test)]
pub fn cleanup_orphaned_images(db: &DatabaseConnection) -> Result<(), String> {
    db.conn()
        .execute(
            "DELETE FROM images WHERE id NOT IN \
             (SELECT DISTINCT image_id FROM entry_images)",
            [],
        )
        .map_err(|e| format!("Failed to cleanup orphaned images: {}", e))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::super::test_support::{
        insert_blank_entry, make_db, valid_bmp_bytes, valid_gif_bytes, valid_jpeg_bytes,
        valid_png_bytes, valid_webp_bytes,
    };
    use super::super::thumbnail::{THUMBNAIL_GENERATION_VERSION, THUMBNAIL_MIME_TYPE};
    use super::*;
    use image::GenericImageView;

    /// Files with a valid header and almost no pixel data.
    fn declared(width: u32, height: u32) -> Vec<(&'static str, Vec<u8>)> {
        let mut png = valid_png_bytes();
        png[16..20].copy_from_slice(&width.to_be_bytes());
        png[20..24].copy_from_slice(&height.to_be_bytes());
        let crc = png[12..29].iter().fold(!0u32, |crc, byte| {
            (0..8).fold(crc ^ u32::from(*byte), |c, _| {
                (c >> 1) ^ (0xEDB8_8320 * (c & 1))
            })
        });
        png[29..33].copy_from_slice(&(!crc).to_be_bytes());

        let mut bmp = valid_bmp_bytes();
        bmp[18..22].copy_from_slice(&width.to_le_bytes());
        bmp[22..26].copy_from_slice(&height.to_le_bytes());

        // These two headers hold only 16 bits for each side.
        let (w, h) = (width as u16, height as u16);
        let mut gif = valid_gif_bytes();
        gif[6..8].copy_from_slice(&w.to_le_bytes());
        gif[8..10].copy_from_slice(&h.to_le_bytes());

        let mut jpeg = valid_jpeg_bytes();
        let frame = jpeg.windows(2).position(|m| m == [0xFF, 0xC0]).unwrap();
        jpeg[frame + 5..frame + 7].copy_from_slice(&h.to_be_bytes());
        jpeg[frame + 7..frame + 9].copy_from_slice(&w.to_be_bytes());

        vec![
            ("image/png", png),
            ("image/bmp", bmp),
            ("image/gif", gif),
            ("image/jpeg", jpeg),
        ]
    }

    #[test]
    fn test_dimension_limits_are_exact_for_each_format() {
        // Both have exactly the limit: one for the side, the other for the area.
        for (width, height) in [(MAX_IMAGE_SIDE, 1), (12_000, 10_000)] {
            for (mime, bytes) in declared(width, height) {
                assert_eq!(check_image_dimensions(&bytes), Ok(()), "{mime}");
            }
        }
        for (width, height) in [
            (MAX_IMAGE_SIDE + 1, 1),
            (1, MAX_IMAGE_SIDE + 1),
            (12_001, 10_000),
        ] {
            for (mime, bytes) in declared(width, height) {
                let error = check_image_dimensions(&bytes).unwrap_err();
                assert!(error.contains("too many pixels"), "{mime}: {error}");
            }
        }
    }

    #[test]
    fn test_webp_over_the_area_limit_is_refused() {
        let mut bytes = valid_webp_bytes();
        // VP8L: 14 bits for the width and 14 bits for the height, each minus one.
        // image-webp 0.2.4 reads the largest value as zero, so this uses one less.
        assert_eq!(&bytes[12..16], b"VP8L");
        let bits = u32::from_le_bytes(bytes[21..25].try_into().unwrap()) & 0xF000_0000;
        bytes[21..25].copy_from_slice(&(bits | 16_382 | (16_382 << 14)).to_le_bytes());
        let error = check_image_dimensions(&bytes).unwrap_err();
        assert!(error.contains("too many pixels"), "{error}");
    }

    #[test]
    fn test_upsert_refuses_a_small_file_that_declares_a_huge_picture() {
        let (_tmp, db) = make_db();
        for (mime, bytes) in declared(60_000, 60_000) {
            assert!(bytes.len() < 2_000);
            let error = upsert_image(&db, mime, &bytes).unwrap_err();
            assert!(error.contains("too many pixels"), "{mime}: {error}");
        }
        let stored: i64 = db
            .conn()
            .query_row("SELECT COUNT(*) FROM images", [], |row| row.get(0))
            .unwrap();
        assert_eq!(stored, 0);
    }

    #[test]
    fn test_a_stored_picture_above_the_limits_stays_usable() {
        let (_tmp, db) = make_db();
        let mut wide = std::io::Cursor::new(Vec::new());
        image::DynamicImage::new_luma8(MAX_IMAGE_SIDE + 1, 1)
            .write_to(&mut wide, image::ImageFormat::Png)
            .unwrap();
        let bytes = wide.into_inner();
        assert!(upsert_image(&db, "image/png", &bytes).is_err());

        // As an older version stored it.
        let id = upsert_image(&db, "image/png", &valid_png_bytes()).unwrap();
        db.conn()
            .execute(
                "UPDATE images SET fingerprint = ?1, data = ?2 WHERE id = ?3",
                params![
                    cipher::image_fingerprint(db.key(), &bytes),
                    crate::db::queries::encrypt_for_storage(db.key(), &bytes, "image").unwrap(),
                    id
                ],
            )
            .unwrap();
        assert!(get_image_by_id(&db, id).unwrap().is_some());
        assert_eq!(upsert_image(&db, "image/png", &bytes).unwrap(), id);
    }

    #[test]
    fn test_upsert_image_returns_same_id_for_same_bytes() {
        let (_tmp, db) = make_db();
        let bytes = valid_png_bytes();
        let id1 = upsert_image(&db, "image/png", &bytes).unwrap();
        let id2 = upsert_image(&db, "image/png", &bytes).unwrap();
        assert_eq!(id1, id2, "identical bytes must return the same image id");

        let count: i64 = db
            .conn()
            .query_row("SELECT COUNT(*) FROM images", [], |r| r.get(0))
            .unwrap();
        assert_eq!(count, 1, "only one physical row for identical bytes");
    }

    #[test]
    fn test_upsert_image_different_bytes_different_ids() {
        let (_tmp, db) = make_db();
        let bytes_a = valid_png_bytes();
        let mut bytes_b = valid_png_bytes();
        bytes_b.push(0x01);
        let id1 = upsert_image(&db, "image/png", &bytes_a).unwrap();
        let id2 = upsert_image(&db, "image/png", &bytes_b).unwrap();
        assert_ne!(id1, id2, "different bytes must produce different ids");
    }

    #[test]
    fn test_upsert_image_accepts_supported_formats() {
        let (_tmp, db) = make_db();

        let cases = [
            ("image/png", valid_png_bytes()),
            ("image/jpeg", valid_jpeg_bytes()),
            ("image/gif", valid_gif_bytes()),
            ("image/webp", valid_webp_bytes()),
            ("image/bmp", valid_bmp_bytes()),
        ];

        for (mime, bytes) in cases {
            let id = upsert_image(&db, mime, &bytes).unwrap();
            assert!(id > 0, "expected a stored image id for {}", mime);
        }
    }

    #[test]
    fn test_upsert_image_stores_dimensions_and_encrypted_thumbnail() {
        let (_tmp, db) = make_db();
        let bytes = valid_png_bytes();
        let image_id = upsert_image(&db, "image/png", &bytes).unwrap();

        let (
            thumbnail_encrypted,
            thumbnail_mime_type,
            width,
            height,
            byte_size,
            thumbnail_version,
        ): (Vec<u8>, String, i64, i64, i64, i32) = db
            .conn()
            .query_row(
                "SELECT thumbnail_data, thumbnail_mime_type, width, height, byte_size, thumbnail_version
                 FROM images WHERE id = ?1",
                params![image_id],
                |row| {
                    Ok((
                        row.get(0)?,
                        row.get(1)?,
                        row.get(2)?,
                        row.get(3)?,
                        row.get(4)?,
                        row.get(5)?,
                    ))
                },
            )
            .unwrap();

        assert_eq!(thumbnail_mime_type, THUMBNAIL_MIME_TYPE);
        assert_eq!(width, 1);
        assert_eq!(height, 1);
        assert_eq!(byte_size, bytes.len() as i64);
        assert_eq!(thumbnail_version, THUMBNAIL_GENERATION_VERSION);

        let thumbnail_plaintext =
            crate::db::queries::decrypt_bytes(db.key(), &thumbnail_encrypted, "image thumbnail")
                .unwrap();
        assert_ne!(thumbnail_plaintext, thumbnail_encrypted);
        let thumbnail = image::load_from_memory(&thumbnail_plaintext).unwrap();
        assert_eq!(thumbnail.dimensions(), (1, 1));
    }

    #[test]
    fn test_upsert_image_rejects_svg_mime() {
        let (_tmp, db) = make_db();
        let err = upsert_image(&db, "image/svg+xml", &valid_png_bytes()).unwrap_err();
        assert!(err.contains("Unsupported image MIME type"), "got: {}", err);
    }

    #[test]
    fn test_upsert_image_rejects_mime_mismatch() {
        let (_tmp, db) = make_db();
        let err = upsert_image(&db, "image/png", &valid_jpeg_bytes()).unwrap_err();
        assert!(err.contains("does not match"), "got: {}", err);
    }

    #[test]
    fn test_upsert_image_rejects_oversized_bytes() {
        let (_tmp, db) = make_db();
        let mut bytes = valid_png_bytes();
        bytes.resize(MAX_STORED_BLOB_BYTES + 1, 0);
        let err = upsert_image(&db, "image/png", &bytes).unwrap_err();
        assert!(err.contains("too large"), "got: {}", err);
    }

    #[test]
    fn test_replace_entry_image_links_replaces_set() {
        let (_tmp, db) = make_db();
        let entry_id = insert_blank_entry(&db);
        let id_a = upsert_image(&db, "image/png", &valid_png_bytes()).unwrap();
        let id_b = upsert_image(&db, "image/jpeg", &valid_jpeg_bytes()).unwrap();
        let id_c = upsert_image(&db, "image/gif", &valid_gif_bytes()).unwrap();

        replace_entry_image_links(&db, entry_id, &[id_a, id_b]).unwrap();
        replace_entry_image_links(&db, entry_id, &[id_b, id_c]).unwrap();

        let linked: Vec<i64> = {
            let mut stmt = db
                .conn()
                .prepare("SELECT image_id FROM entry_images WHERE entry_id = ?1 ORDER BY image_id")
                .unwrap();
            stmt.query_map(params![entry_id], |r| r.get(0))
                .unwrap()
                .map(|r| r.unwrap())
                .collect()
        };
        assert_eq!(linked, vec![id_b, id_c], "final set must be {{B, C}}");
    }

    #[test]
    fn test_get_images_for_entry_returns_decrypted_data() {
        let (_tmp, db) = make_db();
        let entry_id = insert_blank_entry(&db);
        let plaintext = valid_jpeg_bytes();
        let img_id = upsert_image(&db, "image/jpeg", &plaintext).unwrap();
        replace_entry_image_links(&db, entry_id, &[img_id]).unwrap();

        let images = get_images_for_entry(&db, entry_id).unwrap();
        assert_eq!(images.len(), 1);
        assert_eq!(images[0].mime_type, "image/jpeg");
        let decoded = general_purpose::STANDARD
            .decode(&images[0].data_base64)
            .unwrap();
        assert_eq!(decoded, plaintext);
    }

    #[test]
    fn test_get_image_by_id_returns_decrypted_image() {
        let (_tmp, db) = make_db();
        let bytes = valid_png_bytes();
        let image_id = upsert_image(&db, "image/png", &bytes).unwrap();

        let image = get_image_by_id(&db, image_id).unwrap().unwrap();
        assert_eq!(image.id, image_id);
        assert_eq!(image.mime_type, "image/png");
    }

    #[test]
    fn test_cleanup_orphaned_images_removes_unreferenced() {
        let (_tmp, db) = make_db();
        upsert_image(&db, "image/png", &valid_png_bytes()).unwrap();

        let count_before: i64 = db
            .conn()
            .query_row("SELECT COUNT(*) FROM images", [], |r| r.get(0))
            .unwrap();
        assert_eq!(count_before, 1);

        cleanup_orphaned_images(&db).unwrap();

        let count_after: i64 = db
            .conn()
            .query_row("SELECT COUNT(*) FROM images", [], |r| r.get(0))
            .unwrap();
        assert_eq!(count_after, 0, "unreferenced image must be removed");
    }

    #[test]
    fn test_cleanup_orphaned_images_keeps_referenced() {
        let (_tmp, db) = make_db();
        let entry_id = insert_blank_entry(&db);
        let img_id = upsert_image(&db, "image/png", &valid_png_bytes()).unwrap();
        replace_entry_image_links(&db, entry_id, &[img_id]).unwrap();

        cleanup_orphaned_images(&db).unwrap();

        let count: i64 = db
            .conn()
            .query_row("SELECT COUNT(*) FROM images", [], |r| r.get(0))
            .unwrap();
        assert_eq!(count, 1, "referenced image must be kept");
    }
}
