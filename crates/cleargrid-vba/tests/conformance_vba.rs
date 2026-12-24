#![forbid(unsafe_code)]

use cleargrid_vba::{
    decompress_ovba, execute_script_actions, parse_module, OvbaError, SandboxPolicy, ScriptAction,
    VbaError, VbaValue, VbaVm, WorkbookHost,
};
use engine_core::{CellCoord, CellValue, DateSystem, Workbook};

fn make_workbook() -> Workbook {
    let mut wb = Workbook::new(DateSystem::Date1900);
    wb.add_sheet("Sheet1").unwrap();
    wb
}

#[test]
fn ovba_decompression_literal_copy_and_guards() {
    // 1. Invalid signature
    assert_eq!(decompress_ovba(&[0x00, 0x00], 1024), Err(OvbaError::InvalidSignature));

    // 2. Compressed chunk: "abcabc" -> flag=0b0000_1000 (3 literals + 1 copy token)
    // After 3 literals, decomp_offset=3, bit_count=4, length_mask=0x0FFF.
    // offset=3 -> (3-1)<<12 = 0x2000; length=3 -> (3-3)=0 -> token = 0x2000 LE [0x00, 0x20].
    let payload = [0x08u8, b'a', b'b', b'c', 0x00, 0x20];
    let header_val = 0xB000u16 | ((payload.len() + 2 - 3) as u16);
    let mut stream = vec![0x01u8];
    stream.extend_from_slice(&header_val.to_le_bytes());
    stream.extend_from_slice(&payload);

    let out = decompress_ovba(&stream, 64).expect("valid OVBA stream");
    assert_eq!(out, b"abcabc");

    // 3. Decompression bomb limit
    assert_eq!(
        decompress_ovba(&stream, 4),
        Err(OvbaError::SizeLimitExceeded { limit: 4 })
    );
}

#[test]
fn vba_macro_loops_ranges_functions_and_option_explicit() {
    let src = r#"
        Option Explicit

        Function DoublePlus(ByVal x As Double) As Double
            DoublePlus = x * 2 + 1
        End Function

        Sub FillTable()
            Dim i As Long
            Dim total As Double
            total = 0
            For i = 1 To 4
                Cells(i, 1).Value = DoublePlus(i)
                total = total + Cells(i, 1).Value
            Next i
            Range("B1").Value = total
            Range("B2").Formula = "=SUM(A1:A4)"
            If total > 20 Then
                Range("C1").Value = "HIGH"
            Else
                Range("C1").Value = "LOW"
            End If
            MsgBox "Done: " & CStr(total)
        End Sub
    "#;

    let module = parse_module(src).expect("parse VBA module");
    assert!(module.option_explicit);

    let mut wb = make_workbook();
    let mut host = WorkbookHost::new(&mut wb, 0);
    let vm = VbaVm::new(SandboxPolicy::default());
    let report = vm.run(&module, "FillTable", &[], &mut host).expect("run FillTable");

    assert_eq!(report.cells_written, 7);
    assert_eq!(report.logs, vec!["Done: 24"]);

    assert_eq!(host.formulas.get(&(0, CellCoord::new(2, 2).unwrap())).map(String::as_str), Some("=SUM(A1:A4)"));
    let sh = wb.sheet(0).unwrap();
    assert_eq!(sh.get(CellCoord::new(1, 1).unwrap()), CellValue::Number(3.0));
    assert_eq!(sh.get(CellCoord::new(2, 1).unwrap()), CellValue::Number(5.0));
    assert_eq!(sh.get(CellCoord::new(3, 1).unwrap()), CellValue::Number(7.0));
    assert_eq!(sh.get(CellCoord::new(4, 1).unwrap()), CellValue::Number(9.0));
    assert_eq!(sh.get(CellCoord::new(1, 2).unwrap()), CellValue::Number(24.0));
    assert_eq!(sh.get(CellCoord::new(1, 3).unwrap()), CellValue::Text("HIGH".into()));

    // Undeclared variable rejected under Option Explicit
    let bad = parse_module("Option Explicit\nSub Bad()\nx = 1\nEnd Sub").unwrap();
    let mut wb2 = make_workbook();
    let mut host2 = WorkbookHost::new(&mut wb2, 0);
    assert!(matches!(
        vm.run(&bad, "Bad", &[], &mut host2),
        Err(VbaError::UndeclaredVariable(_))
    ));
}

#[test]
fn vba_sandbox_blocks_shell_createobject_infinite_loops_and_runs_scripts_api() {
    let vm = VbaVm::new(SandboxPolicy {
        max_steps: 200,
        max_call_depth: 8,
        max_cells_written: 10,
    });

    // Shell blocked
    let m_shell = parse_module("Sub Pwn()\nShell \"cmd.exe\"\nEnd Sub").unwrap();
    let mut wb = make_workbook();
    let mut host = WorkbookHost::new(&mut wb, 0);
    assert!(matches!(
        vm.run(&m_shell, "Pwn", &[], &mut host),
        Err(VbaError::SecurityBlocked(_))
    ));

    // CreateObject blocked
    let m_obj = parse_module("Sub Pwn()\nSet o = CreateObject(\"WScript.Shell\")\nEnd Sub").unwrap();
    assert!(matches!(
        vm.run(&m_obj, "Pwn", &[], &mut host),
        Err(VbaError::SecurityBlocked(_))
    ));

    // Infinite loop halted by step budget
    let m_loop = parse_module("Sub Hang()\nDo While True\nLoop\nEnd Sub").unwrap();
    assert!(matches!(
        vm.run(&m_loop, "Hang", &[], &mut host),
        Err(VbaError::StepLimitExceeded(200))
    ));

    // Office Scripts host API
    let actions = vec![
        ScriptAction::SetCellValue { cell: "A1".into(), value: CellValue::Number(42.0) },
        ScriptAction::SetCellFormula { cell: "B1".into(), formula: "=A1*2".into() },
        ScriptAction::GetCellValue { cell: "A1".into() },
        ScriptAction::Log { message: "script ok".into() },
    ];
    let res = execute_script_actions(&actions, &SandboxPolicy::default(), &mut host).unwrap();
    assert_eq!(res.cells_written, 2);
    assert_eq!(res.read_values, vec![("A1".to_owned(), CellValue::Number(42.0))]);
    assert_eq!(res.logs, vec!["script ok"]);
    assert_eq!(VbaValue::Number(42.0).as_text(), "42");
}
