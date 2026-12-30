use std::io::{Cursor, Write};

use aes::Aes256;
use base64::engine::general_purpose::STANDARD as B64;
use base64::Engine;
use cbc::cipher::{block_padding::NoPadding, BlockEncryptMut, KeyIvInit};
use sha2::{Digest, Sha512};
use xlsx_io::{decrypt_agile_xlsx, derive_agile_key, segment_iv};
use xlsx_io::agile_decrypt::hmac_sha512;

type Aes256CbcEnc = cbc::Encryptor<Aes256>;

fn aes256_cbc_encrypt(key: &[u8], iv: &[u8], plain: &[u8]) -> Vec<u8> {
    let padded_len = plain.len().div_ceil(16) * 16;
    let mut buf = vec![0u8; padded_len];
    buf[..plain.len()].copy_from_slice(plain);
    let enc = Aes256CbcEnc::new_from_slices(key, iv).unwrap();
    enc.encrypt_padded_mut::<NoPadding>(&mut buf, padded_len).unwrap();
    buf
}

fn build_synthetic_agile_cfb(payload: &[u8], password: &str) -> Vec<u8> {
    let key_data_salt: [u8; 16] = [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16];
    let pw_salt: [u8; 16] = [16, 15, 14, 13, 12, 11, 10, 9, 8, 7, 6, 5, 4, 3, 2, 1];
    let spin_count = 100u32;
    let pkg_key: [u8; 32] = [0x42; 32];
    let vhi: [u8; 16] = [0xAB; 16];
    let vhv = Sha512::digest(vhi);

    let k_vhi = derive_agile_key(
        password,
        &pw_salt,
        spin_count,
        &[0xFE, 0xA7, 0xD2, 0x76, 0x3B, 0x4B, 0x9E, 0x79],
        32,
    );
    let k_vhv = derive_agile_key(
        password,
        &pw_salt,
        spin_count,
        &[0xD7, 0xAA, 0x0F, 0x6D, 0x30, 0x61, 0x34, 0x4E],
        32,
    );
    let k_kv = derive_agile_key(
        password,
        &pw_salt,
        spin_count,
        &[0x14, 0x6E, 0x0B, 0xE7, 0xAB, 0xAC, 0xD0, 0xD6],
        32,
    );

    let enc_vhi = aes256_cbc_encrypt(&k_vhi, &pw_salt, &vhi);
    let enc_vhv = aes256_cbc_encrypt(&k_vhv, &pw_salt, &vhv);
    let enc_kv = aes256_cbc_encrypt(&k_kv, &pw_salt, &pkg_key);

    let xml = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<encryption xmlns="http://schemas.microsoft.com/office/2006/encryption" xmlns:p="http://schemas.microsoft.com/office/2006/keyEncryptor/password">
  <keyData saltSize="16" blockSize="16" keyBits="256" hashSize="64" cipherAlgorithm="AES" cipherChaining="ChainingModeCBC" hashAlgorithm="SHA512" saltValue="{kd_salt}"/>
  <keyEncryptors>
    <keyEncryptor uri="http://schemas.microsoft.com/office/2006/keyEncryptor/password">
      <p:encryptedKey spinCount="{spin}" saltSize="16" blockSize="16" keyBits="256" hashSize="64" cipherAlgorithm="AES" cipherChaining="ChainingModeCBC" hashAlgorithm="SHA512" saltValue="{pw_s}" encryptedVerifierHashInput="{vhi}" encryptedVerifierHashValue="{vhv}" encryptedKeyValue="{kv}"/>
    </keyEncryptor>
  </keyEncryptors>
</encryption>"#,
        kd_salt = B64.encode(key_data_salt),
        spin = spin_count,
        pw_s = B64.encode(pw_salt),
        vhi = B64.encode(enc_vhi),
        vhv = B64.encode(enc_vhv),
        kv = B64.encode(enc_kv),
    );

    let mut enc_info = Vec::new();
    enc_info.extend_from_slice(&4u16.to_le_bytes()); // major = 4 (Agile)
    enc_info.extend_from_slice(&4u16.to_le_bytes()); // minor = 4 (Agile)
    enc_info.extend_from_slice(&0x40u32.to_le_bytes()); // flags = fAgile
    enc_info.extend_from_slice(xml.as_bytes());

    let mut enc_pkg = Vec::new();
    enc_pkg.extend_from_slice(&(payload.len() as u64).to_le_bytes());
    for (seg_idx, chunk) in payload.chunks(4096).enumerate() {
        let iv = segment_iv(&key_data_salt, seg_idx as u32, 16);
        let c = aes256_cbc_encrypt(&pkg_key, &iv, chunk);
        enc_pkg.extend_from_slice(&c);
    }

    let mut cursor = Cursor::new(Vec::new());
    {
        let mut comp = cfb::CompoundFile::create(&mut cursor).unwrap();
        let mut s1 = comp.create_stream("/EncryptionInfo").unwrap();
        s1.write_all(&enc_info).unwrap();
        drop(s1);
        let mut s2 = comp.create_stream("/EncryptedPackage").unwrap();
        s2.write_all(&enc_pkg).unwrap();
        drop(s2);
        comp.flush().unwrap();
    }
    cursor.into_inner()
}

#[test]
fn agile_aes256_decrypt_round_trip_and_multi_segment() {
    // Multi-segment payload (> 4096 bytes) to exercise per-segment IV derivation.
    let mut payload = Vec::with_capacity(5000);
    payload.extend_from_slice(b"PK\x03\x04");
    for i in 0..4996u32 {
        payload.push((i % 251) as u8);
    }

    let cfb_bytes = build_synthetic_agile_cfb(&payload, "ClearGrid!2026");

    let decrypted = decrypt_agile_xlsx(&cfb_bytes, "ClearGrid!2026").unwrap();
    assert_eq!(decrypted, payload);

    // Wrong password must fail cleanly.
    let err = decrypt_agile_xlsx(&cfb_bytes, "WrongPassword").unwrap_err();
    assert!(format!("{err:?}").contains("invalid password"));

    // Invalid CFB container must fail cleanly.
    assert!(decrypt_agile_xlsx(b"not a cfb", "pw").is_err());
}

fn build_crafted_agile_cfb(key_data_salt: &[u8], pw_salt: &[u8], spin_count: u32, enc_kv: &[u8]) -> Vec<u8> {
    let enc_vhi = vec![0u8; 16];
    let enc_vhv = vec![0u8; 64];
    let xml = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<encryption xmlns="http://schemas.microsoft.com/office/2006/encryption" xmlns:p="http://schemas.microsoft.com/office/2006/keyEncryptor/password">
  <keyData saltSize="{kd_len}" blockSize="16" keyBits="256" hashSize="64" cipherAlgorithm="AES" cipherChaining="ChainingModeCBC" hashAlgorithm="SHA512" saltValue="{kd_salt}"/>
  <keyEncryptors>
    <keyEncryptor uri="http://schemas.microsoft.com/office/2006/keyEncryptor/password">
      <p:encryptedKey spinCount="{spin}" saltSize="{pw_len}" blockSize="16" keyBits="256" hashSize="64" cipherAlgorithm="AES" cipherChaining="ChainingModeCBC" hashAlgorithm="SHA512" saltValue="{pw_s}" encryptedVerifierHashInput="{vhi}" encryptedVerifierHashValue="{vhv}" encryptedKeyValue="{kv}"/>
    </keyEncryptor>
  </keyEncryptors>
</encryption>"#,
        kd_len = key_data_salt.len(),
        kd_salt = B64.encode(key_data_salt),
        spin = spin_count,
        pw_len = pw_salt.len(),
        pw_s = B64.encode(pw_salt),
        vhi = B64.encode(&enc_vhi),
        vhv = B64.encode(&enc_vhv),
        kv = B64.encode(enc_kv),
    );
    let mut enc_info = Vec::new();
    enc_info.extend_from_slice(&4u16.to_le_bytes());
    enc_info.extend_from_slice(&4u16.to_le_bytes());
    enc_info.extend_from_slice(&0x40u32.to_le_bytes());
    enc_info.extend_from_slice(xml.as_bytes());

    let mut enc_pkg = Vec::new();
    enc_pkg.extend_from_slice(&16u64.to_le_bytes());
    enc_pkg.extend_from_slice(&[0u8; 16]);

    let mut cursor = Cursor::new(Vec::new());
    {
        let mut comp = cfb::CompoundFile::create(&mut cursor).unwrap();
        comp.create_stream("/EncryptionInfo").unwrap().write_all(&enc_info).unwrap();
        comp.create_stream("/EncryptedPackage").unwrap().write_all(&enc_pkg).unwrap();
        comp.flush().unwrap();
    }
    cursor.into_inner()
}

#[test]
fn agile_decrypt_rejects_short_salts_short_key_and_excessive_spin_count() {
    let valid_salt = [1u8; 16];
    let valid_kv = [2u8; 32];

    // Short pw_salt must return Err without panicking.
    let short_pw = build_crafted_agile_cfb(&valid_salt, &[1u8; 4], 10, &valid_kv);
    assert!(decrypt_agile_xlsx(&short_pw, "pw").is_err());

    // Short key_data_salt must return Err without panicking.
    let short_kd = build_crafted_agile_cfb(&[1u8; 8], &valid_salt, 10, &valid_kv);
    assert!(decrypt_agile_xlsx(&short_kd, "pw").is_err());

    // Short encryptedKeyValue must return Err without panicking.
    let short_kv = build_crafted_agile_cfb(&valid_salt, &valid_salt, 10, &[2u8; 16]);
    assert!(decrypt_agile_xlsx(&short_kv, "pw").is_err());

    // Excessive spin_count must fail immediately with Err.
    let huge_spin = build_crafted_agile_cfb(&valid_salt, &valid_salt, u32::MAX, &valid_kv);
    let err = decrypt_agile_xlsx(&huge_spin, "pw").unwrap_err();
    assert!(format!("{err:?}").contains("spinCount"));
}

#[test]
fn write_file_atomic_creates_overwrites_and_cleans_temp() {
    let dir = std::env::temp_dir().join(format!("cleargrid_atomic_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let target = dir.join("book.xlsx");

    xlsx_io::write_file_atomic(&target, b"first").unwrap();
    assert_eq!(std::fs::read(&target).unwrap(), b"first");

    xlsx_io::write_file_atomic(&target, b"second-payload").unwrap();
    assert_eq!(std::fs::read(&target).unwrap(), b"second-payload");

    let entries: Vec<_> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(entries, vec!["book.xlsx"]);

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn write_file_atomic_preserves_symlink_and_updates_target() {
    let dir = std::env::temp_dir().join(format!("cleargrid_atomic_sym_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let real_target = dir.join("real.xlsx");
    let link_path = dir.join("link.xlsx");
    std::fs::write(&real_target, b"initial").unwrap();

    #[cfg(unix)]
    let created = std::os::unix::fs::symlink(&real_target, &link_path).is_ok();
    #[cfg(windows)]
    let created = std::os::windows::fs::symlink_file(&real_target, &link_path).is_ok();

    if created {
        xlsx_io::write_file_atomic(&link_path, b"updated").unwrap();
        assert!(
            std::fs::symlink_metadata(&link_path)
                .unwrap()
                .file_type()
                .is_symlink(),
            "symlink must remain a symlink"
        );
        assert_eq!(std::fs::read(&real_target).unwrap(), b"updated");
        assert_eq!(std::fs::read(&link_path).unwrap(), b"updated");
    }

    let _ = std::fs::remove_dir_all(&dir);
}

fn build_synthetic_agile_cfb_with_integrity(
    payload: &[u8],
    password: &str,
    tamper_pkg: bool,
    tamper_hmac: bool,
) -> Vec<u8> {
    let key_data_salt: [u8; 16] = [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16];
    let pw_salt: [u8; 16] = [16, 15, 14, 13, 12, 11, 10, 9, 8, 7, 6, 5, 4, 3, 2, 1];
    let spin_count = 100u32;
    let pkg_key: [u8; 32] = [0x42; 32];
    let vhi: [u8; 16] = [0xAB; 16];
    let vhv = Sha512::digest(vhi);
    let hmac_key: [u8; 64] = [0x77; 64];

    let k_vhi = derive_agile_key(
        password,
        &pw_salt,
        spin_count,
        &[0xFE, 0xA7, 0xD2, 0x76, 0x3B, 0x4B, 0x9E, 0x79],
        32,
    );
    let k_vhv = derive_agile_key(
        password,
        &pw_salt,
        spin_count,
        &[0xD7, 0xAA, 0x0F, 0x6D, 0x30, 0x61, 0x34, 0x4E],
        32,
    );
    let k_kv = derive_agile_key(
        password,
        &pw_salt,
        spin_count,
        &[0x14, 0x6E, 0x0B, 0xE7, 0xAB, 0xAC, 0xD0, 0xD6],
        32,
    );

    let enc_vhi = aes256_cbc_encrypt(&k_vhi, &pw_salt, &vhi);
    let enc_vhv = aes256_cbc_encrypt(&k_vhv, &pw_salt, &vhv);
    let enc_kv = aes256_cbc_encrypt(&k_kv, &pw_salt, &pkg_key);

    let mut enc_pkg = Vec::new();
    enc_pkg.extend_from_slice(&(payload.len() as u64).to_le_bytes());
    for (seg_idx, chunk) in payload.chunks(4096).enumerate() {
        let iv = segment_iv(&key_data_salt, seg_idx as u32, 16);
        let c = aes256_cbc_encrypt(&pkg_key, &iv, chunk);
        enc_pkg.extend_from_slice(&c);
    }

    let mut hmac_val = hmac_sha512(&hmac_key, &enc_pkg);
    if tamper_hmac {
        hmac_val[0] ^= 0xFF;
    }

    let mut iv_hk_hash = Sha512::new();
    iv_hk_hash.update(key_data_salt);
    iv_hk_hash.update([0x5F, 0xB2, 0xAD, 0x01, 0x0C, 0xB9, 0xE1, 0xF6]);
    let iv_hk = &iv_hk_hash.finalize()[..16];

    let mut iv_hv_hash = Sha512::new();
    iv_hv_hash.update(key_data_salt);
    iv_hv_hash.update([0xA0, 0x67, 0x7F, 0x02, 0xB2, 0x2C, 0x84, 0x33]);
    let iv_hv = &iv_hv_hash.finalize()[..16];

    let enc_hk = aes256_cbc_encrypt(&pkg_key, iv_hk, &hmac_key);
    let enc_hv = aes256_cbc_encrypt(&pkg_key, iv_hv, &hmac_val);

    if tamper_pkg {
        let last = enc_pkg.len() - 1;
        enc_pkg[last] ^= 0x01;
    }

    let xml = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<encryption xmlns="http://schemas.microsoft.com/office/2006/encryption" xmlns:p="http://schemas.microsoft.com/office/2006/keyEncryptor/password">
  <keyData saltSize="16" blockSize="16" keyBits="256" hashSize="64" cipherAlgorithm="AES" cipherChaining="ChainingModeCBC" hashAlgorithm="SHA512" saltValue="{kd_salt}"/>
  <dataIntegrity encryptedHmacKey="{ehk}" encryptedHmacValue="{ehv}"/>
  <keyEncryptors>
    <keyEncryptor uri="http://schemas.microsoft.com/office/2006/keyEncryptor/password">
      <p:encryptedKey spinCount="{spin}" saltSize="16" blockSize="16" keyBits="256" hashSize="64" cipherAlgorithm="AES" cipherChaining="ChainingModeCBC" hashAlgorithm="SHA512" saltValue="{pw_s}" encryptedVerifierHashInput="{vhi}" encryptedVerifierHashValue="{vhv}" encryptedKeyValue="{kv}"/>
    </keyEncryptor>
  </keyEncryptors>
</encryption>"#,
        kd_salt = B64.encode(key_data_salt),
        ehk = B64.encode(enc_hk),
        ehv = B64.encode(enc_hv),
        spin = spin_count,
        pw_s = B64.encode(pw_salt),
        vhi = B64.encode(enc_vhi),
        vhv = B64.encode(enc_vhv),
        kv = B64.encode(enc_kv),
    );

    let mut enc_info = Vec::new();
    enc_info.extend_from_slice(&4u16.to_le_bytes());
    enc_info.extend_from_slice(&4u16.to_le_bytes());
    enc_info.extend_from_slice(&0x40u32.to_le_bytes());
    enc_info.extend_from_slice(xml.as_bytes());

    let mut cursor = Cursor::new(Vec::new());
    {
        let mut comp = cfb::CompoundFile::create(&mut cursor).unwrap();
        comp.create_stream("/EncryptionInfo").unwrap().write_all(&enc_info).unwrap();
        comp.create_stream("/EncryptedPackage").unwrap().write_all(&enc_pkg).unwrap();
        comp.flush().unwrap();
    }
    cursor.into_inner()
}

#[test]
fn agile_decrypt_verifies_data_integrity_hmac() {
    let payload = b"PK\x03\x04hello-agile-hmac-verified-payload!";

    let valid_cfb = build_synthetic_agile_cfb_with_integrity(payload, "Secret!42", false, false);
    assert_eq!(decrypt_agile_xlsx(&valid_cfb, "Secret!42").unwrap(), payload);

    // Flipping a byte in EncryptedPackage must fail HMAC verification.
    let tampered_pkg = build_synthetic_agile_cfb_with_integrity(payload, "Secret!42", true, false);
    let err = decrypt_agile_xlsx(&tampered_pkg, "Secret!42").unwrap_err();
    assert!(format!("{err:?}").contains("HMAC"), "unexpected error: {err:?}");

    // Flipping a byte in the stored HMAC value must fail HMAC verification.
    let tampered_hmac = build_synthetic_agile_cfb_with_integrity(payload, "Secret!42", false, true);
    let err = decrypt_agile_xlsx(&tampered_hmac, "Secret!42").unwrap_err();
    assert!(format!("{err:?}").contains("HMAC"), "unexpected error: {err:?}");
}

#[test]
fn agile_spin_count_total_cap_zip_duplicates_col_limit_and_atomic_root() {
    // M-8: spin_count = 400_000 -> 3 * 400_000 = 1_200_000 > MAX_AGILE_TOTAL_SPIN_COUNT (1_000_000).
    let valid_salt = [0x11u8; 16];
    let valid_kv = [0x22u8; 32];
    let high_total_spin = build_crafted_agile_cfb(&valid_salt, &valid_salt, 400_000, &valid_kv);
    let err = decrypt_agile_xlsx(&high_total_spin, "pw").unwrap_err();
    assert!(format!("{err:?}").contains("spinCount"), "got: {err:?}");

    // M-8: duplicate normalized ZIP entries (`xl\workbook.xml` and `xl/workbook.xml`) must fail.
    let dup_zip = {
        let mut entries = Vec::new();
        let make_entry = |name: &str, data: &[u8]| -> (Vec<u8>, u32, u32) {
            let crc = xlsx_io::crc32(data);
            (name.as_bytes().to_vec(), crc, data.len() as u32)
        };
        let mut buf = Vec::new();
        let mut cd = Vec::new();
        for (name, data) in [("xl\\workbook.xml", b"<a/>".as_slice()), ("xl/workbook.xml", b"<b/>".as_slice())] {
            let offset = buf.len() as u32;
            let (nb, crc, len) = make_entry(name, data);
            buf.extend_from_slice(b"PK\x03\x04");
            buf.extend_from_slice(&20u16.to_le_bytes());
            buf.extend_from_slice(&0u16.to_le_bytes());
            buf.extend_from_slice(&0u16.to_le_bytes());
            buf.extend_from_slice(&0u16.to_le_bytes());
            buf.extend_from_slice(&0u16.to_le_bytes());
            buf.extend_from_slice(&crc.to_le_bytes());
            buf.extend_from_slice(&len.to_le_bytes());
            buf.extend_from_slice(&len.to_le_bytes());
            buf.extend_from_slice(&(nb.len() as u16).to_le_bytes());
            buf.extend_from_slice(&0u16.to_le_bytes());
            buf.extend_from_slice(&nb);
            buf.extend_from_slice(data);

            cd.extend_from_slice(b"PK\x01\x02");
            cd.extend_from_slice(&20u16.to_le_bytes());
            cd.extend_from_slice(&20u16.to_le_bytes());
            cd.extend_from_slice(&0u16.to_le_bytes());
            cd.extend_from_slice(&0u16.to_le_bytes());
            cd.extend_from_slice(&0u16.to_le_bytes());
            cd.extend_from_slice(&0u16.to_le_bytes());
            cd.extend_from_slice(&crc.to_le_bytes());
            cd.extend_from_slice(&len.to_le_bytes());
            cd.extend_from_slice(&len.to_le_bytes());
            cd.extend_from_slice(&(nb.len() as u16).to_le_bytes());
            cd.extend_from_slice(&0u16.to_le_bytes());
            cd.extend_from_slice(&0u16.to_le_bytes());
            cd.extend_from_slice(&0u16.to_le_bytes());
            cd.extend_from_slice(&0u16.to_le_bytes());
            cd.extend_from_slice(&0u32.to_le_bytes());
            cd.extend_from_slice(&offset.to_le_bytes());
            cd.extend_from_slice(&nb);
            entries.push(name);
        }
        let cd_offset = buf.len() as u32;
        let cd_size = cd.len() as u32;
        buf.extend_from_slice(&cd);
        buf.extend_from_slice(b"PK\x05\x06");
        buf.extend_from_slice(&0u16.to_le_bytes());
        buf.extend_from_slice(&0u16.to_le_bytes());
        buf.extend_from_slice(&(entries.len() as u16).to_le_bytes());
        buf.extend_from_slice(&(entries.len() as u16).to_le_bytes());
        buf.extend_from_slice(&cd_size.to_le_bytes());
        buf.extend_from_slice(&cd_offset.to_le_bytes());
        buf.extend_from_slice(&0u16.to_le_bytes());
        buf
    };
    let dup_err = xlsx_io::read_zip_store(&dup_zip, &xlsx_io::ZipLimits::default()).unwrap_err();
    assert!(format!("{dup_err:?}").contains("duplicate"), "got: {dup_err:?}");

    // M-8: repeated <col min="1" max="16384" width="12"/> exceeds expansion budget.
    let mut pkg = xlsx_io::WorkbookPackage::new(xlsx_io::PackageKind::Xlsx, engine_core::DateSystem::Date1900);
    pkg.sheets.push(xlsx_io::SheetModel::new("S"));
    let base_bytes = xlsx_io::write_package(&pkg).unwrap();
    let mut parts = xlsx_io::read_zip_store(&base_bytes, &xlsx_io::ZipLimits::default()).unwrap();
    let sh_xml = String::from_utf8(parts.get("xl/worksheets/sheet1.xml").unwrap().clone()).unwrap();
    let cols_spam = "<col min=\"1\" max=\"16384\" width=\"12\"/>".repeat(6);
    let patched = sh_xml.replace(
        "<sheetData",
        &format!("<cols>{cols_spam}</cols><sheetData"),
    );
    parts.insert("xl/worksheets/sheet1.xml".to_owned(), patched.into_bytes());
    let spam_bytes = xlsx_io::write_zip_deflate(&parts).unwrap();
    let col_err = xlsx_io::read_package(&spam_bytes, &xlsx_io::ZipLimits::default()).unwrap_err();
    assert!(format!("{col_err:?}").contains("<col>"), "got: {col_err:?}");

    // H-4: write_file_atomic_in_root rejects targets outside allowed root.
    let base = std::env::temp_dir().join(format!("cleargrid_atomic_root_{}", std::process::id()));
    let allowed = base.join("allowed");
    let outside = base.join("outside");
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&allowed).unwrap();
    std::fs::create_dir_all(&outside).unwrap();
    assert!(xlsx_io::write_file_atomic_in_root(&allowed.join("ok.xlsx"), b"ok", &allowed).is_ok());
    assert!(xlsx_io::write_file_atomic_in_root(&outside.join("bad.xlsx"), b"no", &allowed).is_err());
    let _ = std::fs::remove_dir_all(&base);
}
