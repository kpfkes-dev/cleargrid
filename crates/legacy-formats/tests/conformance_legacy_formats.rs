#![forbid(unsafe_code)]

use engine_core::{CellError, CellValue};
use legacy_formats::{
    decode_biff8_record, decode_rk, decode_xlsb_id, decode_xlsb_len, detect_delimiter,
    detect_encoding, infer_csv_value, parse_csv, parse_csv_strict, parse_fixed_width,
    parse_ods_value, parse_spreadsheetml_2003, CsvError, DetectedEncoding,
};

#[test]
fn csv_encoding_delimiter_quoting_and_fixed_width() {
    assert_eq!(detect_encoding(&[0xEF, 0xBB, 0xBF, b'a']), DetectedEncoding::Utf8Bom);
    assert_eq!(detect_encoding(&[0xFF, 0xFE, b'a', 0x00]), DetectedEncoding::Utf16Le);
    assert_eq!(detect_encoding(&[0xFE, 0xFF, 0x00, b'a']), DetectedEncoding::Utf16Be);
    assert_eq!(detect_encoding(b"hello"), DetectedEncoding::Utf8);
    assert_eq!(detect_encoding(&[0xC0, 0xC1, 0xC2]), DetectedEncoding::Legacy8Bit);

    assert_eq!(detect_delimiter("a,b,c\n1,2,3"), ',');
    assert_eq!(detect_delimiter("a;b;c\n1;2;3"), ';');
    assert_eq!(detect_delimiter("a\tb\tc\n1\t2\t3"), '\t');
    assert_eq!(detect_delimiter("\"a,b\";c\n\"1,2\";3"), ';');

    let rows = parse_csv("\"a,b\",c,\"d\"\"e\"\n1,2,", ',');
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0], vec!["a,b", "c", "d\"e"]);
    assert_eq!(rows[1], vec!["1", "2", ""]);

    let fw = parse_fixed_width("Alice  42  \nBob    7   ", &[7, 4]);
    assert_eq!(fw[0], vec!["Alice", "42"]);
    assert_eq!(fw[1], vec!["Bob", "7"]);

    assert_eq!(infer_csv_value("42"), CellValue::Number(42.0));
    assert_eq!(infer_csv_value("-0.0"), CellValue::Number(0.0));
    assert_eq!(infer_csv_value("true"), CellValue::Bool(true));
    assert_eq!(infer_csv_value(""), CellValue::Empty);
    assert_eq!(infer_csv_value("NaN"), CellValue::Text("NaN".into()));

    // Regression #7: strict CSV rejects trailing junk after closing quote and unclosed quote at EOF.
    assert_eq!(
        parse_csv_strict("\"x\"junk,2", ','),
        Err(CsvError::TrailingCharsAfterQuote)
    );
    assert_eq!(
        parse_csv_strict("\"unclosed", ','),
        Err(CsvError::UnclosedQuote)
    );
}

#[test]
fn biff8_xlsb_ods_and_xml2003() {
    assert_eq!(decode_rk(6), CellValue::Number(1.0));
    assert_eq!(decode_rk(503), CellValue::Number(1.25));
    assert_eq!(decode_rk(4_294_967_294), CellValue::Number(-1.0));
    assert_eq!(decode_rk(1_072_693_248), CellValue::Number(1.0));
    assert_eq!(decode_rk(1_072_693_249), CellValue::Number(0.01));

    let rec = [0x09, 0x08, 0x02, 0x00, 0xAA, 0xBB];
    let (id, payload, consumed) = decode_biff8_record(&rec).expect("valid record");
    assert_eq!(id, 0x0809);
    assert_eq!(payload, &[0xAA, 0xBB]);
    assert_eq!(consumed, 6);
    assert!(decode_biff8_record(&[0x01, 0x02]).is_none());

    assert_eq!(decode_xlsb_id(&[0x05]).unwrap().0, 5);
    assert_eq!(decode_xlsb_id(&[0x81, 0x01]).unwrap().0, 129);
    assert_eq!(decode_xlsb_len(&[0x7F]).unwrap().0, 127);
    assert_eq!(decode_xlsb_len(&[0x80, 0x01]).unwrap().0, 128);
    assert_eq!(decode_xlsb_len(&[0xAC, 0x02]).unwrap().0, 300);

    assert_eq!(parse_ods_value("float", "12.5"), CellValue::Number(12.5));
    assert_eq!(parse_ods_value("currency", "99.95"), CellValue::Number(99.95));
    assert_eq!(parse_ods_value("boolean", "true"), CellValue::Bool(true));
    assert_eq!(parse_ods_value("string", "ClearGrid"), CellValue::Text("ClearGrid".into()));

    let xml = r#"<?xml version="1.0"?>
<Workbook>
  <Worksheet ss:Name="S1">
    <Table>
      <Row>
        <Cell><Data ss:Type="Number">123</Data></Cell>
        <Cell><Data ss:Type="String">A &amp; B</Data></Cell>
        <Cell><Data ss:Type="Boolean">1</Data></Cell>
        <Cell><Data ss:Type="Error">#DIV/0!</Data></Cell>
      </Row>
    </Table>
  </Worksheet>
</Workbook>"#;
    let sheets = parse_spreadsheetml_2003(xml).expect("valid xml2003");
    assert_eq!(sheets.len(), 1);
    assert_eq!(sheets[0].name, "S1");
    assert_eq!(
        sheets[0].rows[0],
        vec![
            CellValue::Number(123.0),
            CellValue::Text("A & B".into()),
            CellValue::Bool(true),
            CellValue::Error(CellError::Div0),
        ]
    );
    assert!(parse_spreadsheetml_2003("<!DOCTYPE x><Workbook/>").is_err());
}
