use std::collections::BTreeMap;

use xlsx_io::{
    deflate_raw, inflate_raw, is_cfb_encrypted_container, parse_agile_encryption_info,
    parse_xml_maps, read_zip_store, write_zip_deflate, ZipLimits, CFB_MAGIC,
};

#[test]
fn deflate_raw_round_trip_and_compression() {
    let cases: [&[u8]; 4] = [
        b"",
        b"hi",
        b"ClearGrid RFC 1951 DEFLATE round-trip!",
        b"<row r=\"1\"><c r=\"A1\"><v>12345</v></c><c r=\"B1\"><v>67890</v></c></row>\n",
    ];
    for data in cases {
        let comp = deflate_raw(data);
        let back = inflate_raw(&comp, 1_048_576).unwrap();
        assert_eq!(back, data);
    }

    // Repetitive XML should compress significantly
    let big = "<row r=\"1\"><c r=\"A1\"><v>42</v></c></row>\n".repeat(200);
    let comp = deflate_raw(big.as_bytes());
    assert!(comp.len() * 3 < big.len(), "expected >=3x compression: {} vs {}", comp.len(), big.len());
    let back = inflate_raw(&comp, 1_048_576).unwrap();
    assert_eq!(back, big.as_bytes());
}

#[test]
fn write_zip_deflate_round_trips_through_reader() {
    let mut entries = BTreeMap::new();
    let sheet = "<worksheet><sheetData><row r=\"1\"><c r=\"A1\"><v>99</v></c></row></sheetData></worksheet>\n".repeat(30);
    entries.insert("xl/worksheets/sheet1.xml".to_owned(), sheet.into_bytes());
    entries.insert("xl/sharedStrings.xml".to_owned(), b"<sst><si><t>Hello</t></si></sst>".to_vec());

    let zip_bytes = write_zip_deflate(&entries).unwrap();
    let read_back = read_zip_store(&zip_bytes, &ZipLimits::default()).unwrap();
    assert_eq!(read_back, entries);
}

#[test]
fn xml_maps_and_agile_encryption_descriptor() {
    let xml_maps = r#"<?xml version="1.0" encoding="UTF-8"?>
<MapInfo xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">
  <Map ID="1" Name="Invoices_Map" RootElement="Invoices" SchemaID="Schema1"/>
  <Map ID="2" Name="Customers_Map" RootElement="Customers" SchemaID="Schema2"/>
</MapInfo>"#;
    let parsed = parse_xml_maps(xml_maps).unwrap();
    assert_eq!(parsed.len(), 2);
    assert_eq!(parsed[0].id, "1");
    assert_eq!(parsed[0].name, "Invoices_Map");
    assert_eq!(parsed[0].root_element, "Invoices");
    assert_eq!(parsed[1].schema_id, "Schema2");

    // XXE guard on xmlMaps
    assert!(parse_xml_maps("<!DOCTYPE x [<!ENTITY e SYSTEM \"file:///etc/passwd\">]>").is_err());

    // CFB container detection
    let mut fake_cfb = CFB_MAGIC.to_vec();
    fake_cfb.extend_from_slice(&[0u8; 16]);
    assert!(is_cfb_encrypted_container(&fake_cfb));
    assert!(!is_cfb_encrypted_container(b"PK\x03\x04"));

    // Agile Encryption descriptor ([MS-OFFCRYPTO] §2.3.4.10)
    let enc_xml = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<encryption xmlns="http://schemas.microsoft.com/office/2006/encryption" xmlns:p="http://schemas.microsoft.com/office/2006/keyEncryptor/password">
  <keyData saltSize="16" blockSize="16" keyBits="256" hashSize="64" cipherAlgorithm="AES" cipherChaining="ChainingModeCBC" hashAlgorithm="SHA512" saltValue="AAAA"/>
  <keyEncryptors>
    <keyEncryptor uri="http://schemas.microsoft.com/office/2006/keyEncryptor/password">
      <p:encryptedKey spinCount="100000" saltSize="16" blockSize="16" keyBits="256" hashSize="64" cipherAlgorithm="AES" cipherChaining="ChainingModeCBC" hashAlgorithm="SHA512" saltValue="BBBB" encryptedVerifierHashInput="CCCC" encryptedVerifierHashValue="DDDD" encryptedKeyValue="EEEE"/>
    </keyEncryptor>
  </keyEncryptors>
</encryption>"#;
    let info = parse_agile_encryption_info(enc_xml).unwrap();
    assert_eq!(info.cipher_algorithm, "AES");
    assert_eq!(info.cipher_chaining, "ChainingModeCBC");
    assert_eq!(info.hash_algorithm, "SHA512");
    assert_eq!(info.key_bits, 256);
    assert_eq!(info.spin_count, 100_000);
    assert_eq!(info.salt_value, "BBBB");
    assert_eq!(info.encrypted_key_value, "EEEE");
}
