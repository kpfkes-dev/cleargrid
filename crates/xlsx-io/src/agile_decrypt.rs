#![forbid(unsafe_code)]

//! `[MS-OFFCRYPTO]` §2.3.4.10–§2.3.4.15 Agile Encryption (AES-256-CBC / SHA-512)
//! decryption backed by audited RustCrypto crates (`aes`, `cbc`, `sha2`) and `cfb`.

use std::io::{Cursor, Read};

use aes::Aes256;
use base64::engine::general_purpose::STANDARD as B64;
use base64::Engine;
use cbc::cipher::{block_padding::NoPadding, BlockDecryptMut, KeyIvInit};
use sha2::{Digest, Sha512};

use crate::security::PackageError;
use crate::xml_maps_and_agile::parse_agile_encryption_info;

type Aes256CbcDec = cbc::Decryptor<Aes256>;

const VERIFIER_HASH_INPUT_KEY: [u8; 8] = [0xFE, 0xA7, 0xD2, 0x76, 0x3B, 0x4B, 0x9E, 0x79];
const VERIFIER_HASH_VALUE_KEY: [u8; 8] = [0xD7, 0xAA, 0x0F, 0x6D, 0x30, 0x61, 0x34, 0x4E];
const KEY_VALUE_KEY: [u8; 8] = [0x14, 0x6E, 0x0B, 0xE7, 0xAB, 0xAC, 0xD0, 0xD6];
/// `[MS-OFFCRYPTO]` §2.3.4.14.1 block keys for `<dataIntegrity>` HMAC verification.
const HMAC_KEY_BLOCK_KEY: [u8; 8] = [0x5F, 0xB2, 0xAD, 0x01, 0x0C, 0xB9, 0xE1, 0xF6];
const HMAC_VALUE_BLOCK_KEY: [u8; 8] = [0xA0, 0x67, 0x7F, 0x02, 0xB2, 0x2C, 0x84, 0x33];
const SEGMENT_SIZE: usize = 4096;
const SHA512_BLOCK_SIZE: usize = 128;
const SHA512_DIGEST_SIZE: usize = 64;
/// Upper bound on Agile Encryption `spinCount` per key derivation (and total across 3 calls).
pub const MAX_AGILE_SPIN_COUNT: u32 = 1_000_000;
/// Upper bound on total SHA-512 iterations across all 3 `derive_agile_key` calls.
pub const MAX_AGILE_TOTAL_SPIN_COUNT: u64 = 1_000_000;
/// Upper bound on `/EncryptedPackage` stream bytes read into memory.
pub const MAX_ENCRYPTED_PACKAGE_BYTES: u64 = 128 * 1024 * 1024;
/// Upper bound on `/EncryptionInfo` stream bytes read into memory.
pub const MAX_ENCRYPTION_INFO_BYTES: u64 = 1024 * 1024;

/// Computes RFC 2104 HMAC-SHA512 using `sha2::Sha512`.
pub fn hmac_sha512(key: &[u8], data: &[u8]) -> [u8; SHA512_DIGEST_SIZE] {
    let mut key_block = [0u8; SHA512_BLOCK_SIZE];
    if key.len() > SHA512_BLOCK_SIZE {
        let hashed = Sha512::digest(key);
        key_block[..SHA512_DIGEST_SIZE].copy_from_slice(&hashed);
    } else {
        key_block[..key.len()].copy_from_slice(key);
    }
    let mut ipad = [0x36u8; SHA512_BLOCK_SIZE];
    let mut opad = [0x5Cu8; SHA512_BLOCK_SIZE];
    for i in 0..SHA512_BLOCK_SIZE {
        ipad[i] ^= key_block[i];
        opad[i] ^= key_block[i];
    }
    let mut inner = Sha512::new();
    inner.update(ipad);
    inner.update(data);
    let inner_hash = inner.finalize();

    let mut outer = Sha512::new();
    outer.update(opad);
    outer.update(inner_hash);
    let outer_hash = outer.finalize();
    let mut out = [0u8; SHA512_DIGEST_SIZE];
    out.copy_from_slice(&outer_hash);
    out
}

fn ct_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (x, y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

fn data_integrity_iv(key_data_salt: &[u8], block_key: &[u8]) -> [u8; 16] {
    let mut h = Sha512::new();
    h.update(key_data_salt);
    h.update(block_key);
    let digest = h.finalize();
    let mut iv = [0u8; 16];
    iv.copy_from_slice(&digest[..16]);
    iv
}

fn extract_xml_attr(attrs: &str, name: &str) -> Option<String> {
    let needle = format!("{name}=\"");
    let pos = attrs.find(&needle)?;
    let val_rest = &attrs[pos + needle.len()..];
    let val_end = val_rest.find('"')?;
    Some(val_rest[..val_end].to_owned())
}

type DataIntegrityHashes = (Vec<u8>, Vec<u8>);

fn extract_data_integrity(encryption_info_xml: &str) -> Result<Option<DataIntegrityHashes>, PackageError> {
    let Some(pos) = encryption_info_xml.find("<dataIntegrity") else {
        return Ok(None);
    };
    let rest = &encryption_info_xml[pos..];
    let after_name = rest.as_bytes().get(14).copied().unwrap_or(0);
    if after_name != b' ' && after_name != b'\t' && after_name != b'\r' && after_name != b'\n' && after_name != b'>' && after_name != b'/' {
        return Ok(None);
    }
    let end = rest
        .find('>')
        .ok_or_else(|| PackageError::CorruptZip("unterminated <dataIntegrity>".to_owned()))?;
    let attrs = &rest[..end];
    let enc_hk_b64 = extract_xml_attr(attrs, "encryptedHmacKey")
        .ok_or_else(|| PackageError::CorruptZip("missing dataIntegrity encryptedHmacKey".to_owned()))?;
    let enc_hv_b64 = extract_xml_attr(attrs, "encryptedHmacValue")
        .ok_or_else(|| PackageError::CorruptZip("missing dataIntegrity encryptedHmacValue".to_owned()))?;
    let enc_hk = B64
        .decode(&enc_hk_b64)
        .map_err(|_| PackageError::CorruptZip("invalid base64 encryptedHmacKey".to_owned()))?;
    let enc_hv = B64
        .decode(&enc_hv_b64)
        .map_err(|_| PackageError::CorruptZip("invalid base64 encryptedHmacValue".to_owned()))?;
    if enc_hk.len() < SHA512_DIGEST_SIZE || enc_hk.len() % 16 != 0 {
        return Err(PackageError::CorruptZip(
            "invalid dataIntegrity encryptedHmacKey length".to_owned(),
        ));
    }
    if enc_hv.len() < SHA512_DIGEST_SIZE || enc_hv.len() % 16 != 0 {
        return Err(PackageError::CorruptZip(
            "invalid dataIntegrity encryptedHmacValue length".to_owned(),
        ));
    }
    Ok(Some((enc_hk, enc_hv)))
}

/// Encodes a password as UTF-16LE bytes per `[MS-OFFCRYPTO]` §2.3.4.11.
pub fn encode_password_utf16le(password: &str) -> Vec<u8> {
    let mut out = Vec::with_capacity(password.len() * 2);
    for u in password.encode_utf16() {
        out.extend_from_slice(&u.to_le_bytes());
    }
    out
}

/// Computes the `[MS-OFFCRYPTO]` §2.3.4.11 iterated SHA-512 password key.
pub fn derive_agile_key(
    password: &str,
    salt: &[u8],
    spin_count: u32,
    block_key: &[u8],
    key_bytes: usize,
) -> Vec<u8> {
    let pw = encode_password_utf16le(password);
    let mut hasher = Sha512::new();
    hasher.update(salt);
    hasher.update(&pw);
    let mut h = hasher.finalize();

    for i in 0..spin_count {
        let mut iter = Sha512::new();
        iter.update(i.to_le_bytes());
        iter.update(h);
        h = iter.finalize();
    }

    let mut final_hash = Sha512::new();
    final_hash.update(h);
    final_hash.update(block_key);
    let digest = final_hash.finalize();
    digest[..key_bytes.min(digest.len())].to_vec()
}

/// Computes per-segment IV for `EncryptedPackage`: `SHA512(key_data_salt || LE32(seg_idx))[0..block_size]`.
pub fn segment_iv(key_data_salt: &[u8], seg_idx: u32, block_size: usize) -> Vec<u8> {
    let mut h = Sha512::new();
    h.update(key_data_salt);
    h.update(seg_idx.to_le_bytes());
    let digest = h.finalize();
    digest[..block_size.min(digest.len())].to_vec()
}

fn aes256_cbc_decrypt(key: &[u8], iv: &[u8], ciphertext: &[u8]) -> Result<Vec<u8>, PackageError> {
    if key.len() != 32 || iv.len() != 16 || !ciphertext.len().is_multiple_of(16) {
        return Err(PackageError::CorruptZip(
            "invalid AES-256-CBC key/iv/block alignment".to_owned(),
        ));
    }
    let mut buf = ciphertext.to_vec();
    let dec = Aes256CbcDec::new_from_slices(key, iv)
        .map_err(|_| PackageError::CorruptZip("invalid AES-256-CBC parameters".to_owned()))?;
    dec.decrypt_padded_mut::<NoPadding>(&mut buf)
        .map_err(|_| PackageError::CorruptZip("AES-256-CBC decryption failed".to_owned()))?;
    Ok(buf)
}

fn extract_key_data_salt(encryption_info_xml: &str) -> Result<Vec<u8>, PackageError> {
    let pos = encryption_info_xml
        .find("<keyData ")
        .ok_or_else(|| PackageError::CorruptZip("missing <keyData>".to_owned()))?;
    let rest = &encryption_info_xml[pos..];
    let end = rest
        .find('>')
        .ok_or_else(|| PackageError::CorruptZip("unterminated <keyData>".to_owned()))?;
    let attrs = &rest[..end];
    let salt_pos = attrs
        .find("saltValue=\"")
        .ok_or_else(|| PackageError::CorruptZip("missing keyData saltValue".to_owned()))?;
    let val_rest = &attrs[salt_pos + 11..];
    let val_end = val_rest
        .find('"')
        .ok_or_else(|| PackageError::CorruptZip("unterminated keyData saltValue".to_owned()))?;
    B64.decode(&val_rest[..val_end])
        .map_err(|_| PackageError::CorruptZip("invalid base64 keyData saltValue".to_owned()))
}

/// Decrypts an `[MS-OFFCRYPTO]` Agile-encrypted `.xlsx` CFB container using `password`.
/// Returns the raw decrypted `.xlsx` ZIP package bytes.
pub fn decrypt_agile_xlsx(cfb_bytes: &[u8], password: &str) -> Result<Vec<u8>, PackageError> {
    let mut comp = cfb::CompoundFile::open(Cursor::new(cfb_bytes))
        .map_err(|e| PackageError::CorruptZip(format!("invalid CFB container: {e}")))?;

    let enc_info_stream = comp
        .open_stream("/EncryptionInfo")
        .map_err(|_| PackageError::CorruptZip("missing /EncryptionInfo stream".to_owned()))?;
    let mut enc_info_raw = Vec::new();
    enc_info_stream
        .take(MAX_ENCRYPTION_INFO_BYTES + 1)
        .read_to_end(&mut enc_info_raw)
        .map_err(|e| PackageError::CorruptZip(format!("read EncryptionInfo failed: {e}")))?;
    if enc_info_raw.len() as u64 > MAX_ENCRYPTION_INFO_BYTES {
        return Err(PackageError::ZipBomb(format!(
            "EncryptionInfo exceeds limit {MAX_ENCRYPTION_INFO_BYTES} bytes"
        )));
    }

    if enc_info_raw.len() < 8 {
        return Err(PackageError::CorruptZip("EncryptionInfo too short".to_owned()));
    }
    let ver_major = u16::from_le_bytes([enc_info_raw[0], enc_info_raw[1]]);
    let ver_minor = u16::from_le_bytes([enc_info_raw[2], enc_info_raw[3]]);
    if ver_major != 4 || ver_minor != 4 {
        return Err(PackageError::CorruptZip(format!(
            "unsupported EncryptionInfo version {ver_major}.{ver_minor} (expected Agile 4.4)"
        )));
    }
    let xml = std::str::from_utf8(&enc_info_raw[8..])
        .map_err(|_| PackageError::CorruptZip("EncryptionInfo XML is not UTF-8".to_owned()))?;
    let info = parse_agile_encryption_info(xml)?;
    if info.cipher_algorithm != "AES" || info.hash_algorithm != "SHA512" || info.key_bits != 256 {
        return Err(PackageError::CorruptZip(format!(
            "unsupported Agile cipher/hash: {}/{} {}-bit",
            info.cipher_algorithm, info.hash_algorithm, info.key_bits
        )));
    }

    if info.spin_count > MAX_AGILE_SPIN_COUNT
        || u64::from(info.spin_count).saturating_mul(3) > MAX_AGILE_TOTAL_SPIN_COUNT
    {
        return Err(PackageError::CorruptZip(format!(
            "Agile spinCount {} exceeds limit (total max {})",
            info.spin_count, MAX_AGILE_TOTAL_SPIN_COUNT
        )));
    }

    let key_data_salt = extract_key_data_salt(xml)?;
    let pw_salt = B64
        .decode(&info.salt_value)
        .map_err(|_| PackageError::CorruptZip("invalid base64 saltValue".to_owned()))?;
    let enc_vhi = B64
        .decode(&info.encrypted_verifier_hash_input)
        .map_err(|_| PackageError::CorruptZip("invalid base64 encryptedVerifierHashInput".to_owned()))?;
    let enc_vhv = B64
        .decode(&info.encrypted_verifier_hash_value)
        .map_err(|_| PackageError::CorruptZip("invalid base64 encryptedVerifierHashValue".to_owned()))?;
    let enc_kv = B64
        .decode(&info.encrypted_key_value)
        .map_err(|_| PackageError::CorruptZip("invalid base64 encryptedKeyValue".to_owned()))?;

    if key_data_salt.len() < 16 {
        return Err(PackageError::CorruptZip(format!(
            "keyData saltValue too short: {} bytes (expected >= 16)",
            key_data_salt.len()
        )));
    }
    if pw_salt.len() < 16 {
        return Err(PackageError::CorruptZip(format!(
            "password saltValue too short: {} bytes (expected >= 16)",
            pw_salt.len()
        )));
    }
    if enc_vhi.is_empty() || enc_vhi.len() % 16 != 0 {
        return Err(PackageError::CorruptZip(
            "invalid encryptedVerifierHashInput length".to_owned(),
        ));
    }
    if enc_vhv.is_empty() || enc_vhv.len() % 16 != 0 {
        return Err(PackageError::CorruptZip(
            "invalid encryptedVerifierHashValue length".to_owned(),
        ));
    }
    if enc_kv.len() < 32 || enc_kv.len() % 16 != 0 {
        return Err(PackageError::CorruptZip(
            "invalid encryptedKeyValue length".to_owned(),
        ));
    }

    // Derive password keys and verify password
    let k_vhi = derive_agile_key(password, &pw_salt, info.spin_count, &VERIFIER_HASH_INPUT_KEY, 32);
    let k_vhv = derive_agile_key(password, &pw_salt, info.spin_count, &VERIFIER_HASH_VALUE_KEY, 32);
    let k_kv = derive_agile_key(password, &pw_salt, info.spin_count, &KEY_VALUE_KEY, 32);

    let vhi = aes256_cbc_decrypt(&k_vhi, &pw_salt[..16], &enc_vhi)?;
    let vhv = aes256_cbc_decrypt(&k_vhv, &pw_salt[..16], &enc_vhv)?;
    let computed_vh = Sha512::digest(&vhi);
    if vhv.len() < computed_vh.len() || vhv[..computed_vh.len()] != computed_vh[..] {
        return Err(PackageError::CorruptZip("invalid password".to_owned()));
    }

    let secret_key = aes256_cbc_decrypt(&k_kv, &pw_salt[..16], &enc_kv)?;
    if secret_key.len() < 32 {
        return Err(PackageError::CorruptZip(
            "decrypted key value too short (expected >= 32 bytes)".to_owned(),
        ));
    }
    let pkg_key = &secret_key[..32];

    // Read EncryptedPackage stream
    let pkg_stream = comp
        .open_stream("/EncryptedPackage")
        .map_err(|_| PackageError::CorruptZip("missing /EncryptedPackage stream".to_owned()))?;
    let mut pkg_raw = Vec::new();
    pkg_stream
        .take(MAX_ENCRYPTED_PACKAGE_BYTES + 1)
        .read_to_end(&mut pkg_raw)
        .map_err(|e| PackageError::CorruptZip(format!("read EncryptedPackage failed: {e}")))?;
    if pkg_raw.len() as u64 > MAX_ENCRYPTED_PACKAGE_BYTES {
        return Err(PackageError::ZipBomb(format!(
            "EncryptedPackage exceeds limit {MAX_ENCRYPTED_PACKAGE_BYTES} bytes"
        )));
    }

    if pkg_raw.len() < 8 {
        return Err(PackageError::CorruptZip("EncryptedPackage too short".to_owned()));
    }

    // Verify [MS-OFFCRYPTO] §2.3.4.14 dataIntegrity HMAC over EncryptedPackage when present.
    if let Some((enc_hmac_key, enc_hmac_val)) = extract_data_integrity(xml)? {
        let iv_hk = data_integrity_iv(&key_data_salt, &HMAC_KEY_BLOCK_KEY);
        let iv_hv = data_integrity_iv(&key_data_salt, &HMAC_VALUE_BLOCK_KEY);
        let hmac_key_buf = aes256_cbc_decrypt(pkg_key, &iv_hk, &enc_hmac_key)?;
        let expected_hmac_buf = aes256_cbc_decrypt(pkg_key, &iv_hv, &enc_hmac_val)?;
        let hmac_key = &hmac_key_buf[..SHA512_DIGEST_SIZE];
        let expected_hmac = &expected_hmac_buf[..SHA512_DIGEST_SIZE];
        let computed_hmac = hmac_sha512(hmac_key, &pkg_raw);
        if !ct_eq(&computed_hmac, expected_hmac) {
            return Err(PackageError::CorruptZip(
                "Agile dataIntegrity HMAC verification failed".to_owned(),
            ));
        }
    }

    let plain_len = u64::from_le_bytes(pkg_raw[0..8].try_into().unwrap()) as usize;
    let cipher = &pkg_raw[8..];
    let mut plain = Vec::with_capacity(cipher.len());

    for (seg_idx, chunk) in cipher.chunks(SEGMENT_SIZE).enumerate() {
        let iv = segment_iv(&key_data_salt, seg_idx as u32, 16);
        let dec = aes256_cbc_decrypt(pkg_key, &iv, chunk)?;
        plain.extend_from_slice(&dec);
    }

    if plain_len > plain.len() {
        return Err(PackageError::CorruptZip(
            "decrypted package shorter than declared length".to_owned(),
        ));
    }
    plain.truncate(plain_len);
    Ok(plain)
}
