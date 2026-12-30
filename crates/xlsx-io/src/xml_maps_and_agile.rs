#![forbid(unsafe_code)]

//! ECMA-376 `xl/xmlMaps.xml` metadata parser and `[MS-OFFCRYPTO]` Agile Encryption descriptor reader.
//!
//! NOTE: Full AES-256-CBC decryption is intentionally NOT hand-rolled here to avoid side-channel
//! and cryptographic bugs. This module detects OLE/CFB encrypted containers and parses the
//! standard `EncryptionInfo` XML descriptor safely (with XXE/DTD protection).

use crate::security::{validate_xml_safety, xml_unescape, PackageError};

/// OLE/CFB compound file magic header used by encrypted `.xlsx` packages (`[MS-CFB]`).
pub const CFB_MAGIC: [u8; 8] = [0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1];

pub fn is_cfb_encrypted_container(bytes: &[u8]) -> bool {
    bytes.len() >= CFB_MAGIC.len() && bytes[..8] == CFB_MAGIC
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct XmlMapEntry {
    pub id: String,
    pub name: String,
    pub root_element: String,
    pub schema_id: String,
}

/// Parses ECMA-376 `xl/xmlMaps.xml` `<Map .../>` declarations.
pub fn parse_xml_maps(xml: &str) -> Result<Vec<XmlMapEntry>, PackageError> {
    validate_xml_safety(xml)?;
    let mut maps = Vec::new();
    let mut cursor = xml;
    while let Some(pos) = cursor.find("<Map ") {
        let rest = &cursor[pos + 5..];
        let Some(end) = rest.find('>') else {
            break;
        };
        let attrs = &rest[..end];
        let id = extract_attr(attrs, "ID").unwrap_or_default();
        let name = extract_attr(attrs, "Name").unwrap_or_default();
        let root_element = extract_attr(attrs, "RootElement").unwrap_or_default();
        let schema_id = extract_attr(attrs, "SchemaID").unwrap_or_default();
        if !id.is_empty() || !name.is_empty() {
            maps.push(XmlMapEntry {
                id,
                name,
                root_element,
                schema_id,
            });
        }
        cursor = &rest[end + 1..];
    }
    Ok(maps)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgileEncryptionInfo {
    pub cipher_algorithm: String,
    pub cipher_chaining: String,
    pub hash_algorithm: String,
    pub key_bits: u32,
    pub block_size: u32,
    pub hash_size: u32,
    pub spin_count: u32,
    pub salt_size: u32,
    pub salt_value: String,
    pub encrypted_verifier_hash_input: String,
    pub encrypted_verifier_hash_value: String,
    pub encrypted_key_value: String,
}

/// Parses `[MS-OFFCRYPTO]` §2.3.4.10 Agile Encryption `EncryptionInfo` XML descriptor.
pub fn parse_agile_encryption_info(xml: &str) -> Result<AgileEncryptionInfo, PackageError> {
    validate_xml_safety(xml)?;
    let key_data_attrs = find_tag_attrs(xml, "keyData")
        .ok_or_else(|| PackageError::CorruptZip("missing keyData in EncryptionInfo".to_owned()))?;
    let enc_key_attrs = find_tag_attrs(xml, "p:encryptedKey")
        .or_else(|| find_tag_attrs(xml, "encryptedKey"))
        .ok_or_else(|| PackageError::CorruptZip("missing encryptedKey in EncryptionInfo".to_owned()))?;

    Ok(AgileEncryptionInfo {
        cipher_algorithm: extract_attr(enc_key_attrs, "cipherAlgorithm")
            .or_else(|| extract_attr(key_data_attrs, "cipherAlgorithm"))
            .unwrap_or_default(),
        cipher_chaining: extract_attr(enc_key_attrs, "cipherChaining")
            .or_else(|| extract_attr(key_data_attrs, "cipherChaining"))
            .unwrap_or_default(),
        hash_algorithm: extract_attr(enc_key_attrs, "hashAlgorithm")
            .or_else(|| extract_attr(key_data_attrs, "hashAlgorithm"))
            .unwrap_or_default(),
        key_bits: parse_u32_attr(enc_key_attrs, "keyBits")
            .or_else(|| parse_u32_attr(key_data_attrs, "keyBits"))
            .unwrap_or(0),
        block_size: parse_u32_attr(enc_key_attrs, "blockSize")
            .or_else(|| parse_u32_attr(key_data_attrs, "blockSize"))
            .unwrap_or(0),
        hash_size: parse_u32_attr(enc_key_attrs, "hashSize")
            .or_else(|| parse_u32_attr(key_data_attrs, "hashSize"))
            .unwrap_or(0),
        spin_count: parse_u32_attr_checked(enc_key_attrs, "spinCount")?.unwrap_or(0),
        salt_size: parse_u32_attr(enc_key_attrs, "saltSize")
            .or_else(|| parse_u32_attr(key_data_attrs, "saltSize"))
            .unwrap_or(0),
        salt_value: extract_attr(enc_key_attrs, "saltValue").unwrap_or_default(),
        encrypted_verifier_hash_input: extract_attr(enc_key_attrs, "encryptedVerifierHashInput")
            .unwrap_or_default(),
        encrypted_verifier_hash_value: extract_attr(enc_key_attrs, "encryptedVerifierHashValue")
            .unwrap_or_default(),
        encrypted_key_value: extract_attr(enc_key_attrs, "encryptedKeyValue").unwrap_or_default(),
    })
}

fn find_tag_attrs<'a>(xml: &'a str, tag: &str) -> Option<&'a str> {
    let needle = format!("<{tag} ");
    let pos = xml.find(&needle)?;
    let rest = &xml[pos + needle.len()..];
    let end = rest.find('>')?;
    Some(&rest[..end])
}

fn extract_attr(attrs: &str, name: &str) -> Option<String> {
    let needle = format!("{name}=\"");
    let pos = attrs.find(&needle)?;
    let rest = &attrs[pos + needle.len()..];
    let end = rest.find('"')?;
    Some(xml_unescape(&rest[..end]))
}

fn parse_u32_attr(attrs: &str, name: &str) -> Option<u32> {
    extract_attr(attrs, name)?.parse::<u32>().ok()
}

fn parse_u32_attr_checked(attrs: &str, name: &str) -> Result<Option<u32>, PackageError> {
    match extract_attr(attrs, name) {
        None => Ok(None),
        Some(raw) => raw.trim().parse::<u32>().map(Some).map_err(|_| {
            PackageError::CorruptZip(format!("invalid {name} in EncryptionInfo: '{raw}'"))
        }),
    }
}
