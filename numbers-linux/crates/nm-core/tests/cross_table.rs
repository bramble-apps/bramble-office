//! Formulas typed with other tables' cells ("Table 2::B2", "Sheet 2::Table 1::C3"): stored as
//! Numbers stores them (N9), shown back, calculated, recalculated when the other table changes,
//! and the same after saving and reopening (issue #30).

use nm_core::kn_format::ObjId;
use nm_core::kn_model::edit::History;
use nm_core::kn_model::tablecells::CellInput;
use nm_core::kn_model::tablerows::Axis;
use nm_core::{sheets, Workbook};

fn cell(wb: &Workbook, t: ObjId, r: u32, c: u32) -> String {
    let td = wb.table_data(t).unwrap();
    td.cells[(r * td.cols + c) as usize].clone()
}

/// Sheet 1: Table 1 and Table 2; Sheet 2: another "Table 1". Returns (wb, t1, t2, t3).
fn workbook(h: &mut History) -> (Workbook, ObjId, ObjId, ObjId) {
    let mut wb = Workbook::open_bytes("Blank.numbers", nm_core::BLANK).unwrap();
    let s1 = wb.sheets().remove(0);
    let t1 = wb.tables(&s1)[0].info;
    let (donor, info) = sheets::blank_donor().unwrap();
    wb.doc.begin(h, "setup");
    let t2 = sheets::insert_table(&mut wb.doc, h, s1.id, &donor, info, 500.0, 0.0).unwrap();
    assert!(sheets::rename_table(&mut wb.doc, h, t1, "Table 1"));
    assert!(sheets::rename_table(&mut wb.doc, h, t2, "Table 2"));
    let s2 = sheets::add_sheet(&mut wb.doc, h, s1.id, "Sheet 2", 1).unwrap();
    let t3 = sheets::insert_table(&mut wb.doc, h, s2, &donor, info, 0.0, 0.0).unwrap();
    assert!(sheets::rename_table(&mut wb.doc, h, t3, "Table 1"));
    for (r, v) in [(1, 1.0), (2, 2.0), (3, 3.0), (4, 4.0)] {
        wb.doc.set_cell(h, t2, r, 1, &CellInput::Number(v)).unwrap();
    }
    wb.doc.set_cell(h, t3, 2, 2, &CellInput::Number(10.0)).unwrap();
    wb.doc.set_cell(h, t1, 1, 0, &CellInput::Number(5.0)).unwrap();
    wb.doc.end(h);
    (wb, t1, t2, t3)
}

#[test]
fn typed_cross_table_formulas() {
    let mut h = History::default();
    let (mut wb, t1, t2, t3) = workbook(&mut h);
    let typed = [
        // (cell, typed, shown, value)
        ((1, 1), "=Table 2::B2", "=Table 2::B2", "1"),
        ((2, 1), "=SUM(table 2::B2:B5)", "=SUM(Table 2::B2:B5)", "10"),
        ((3, 1), "=Sheet 2::Table 1::C3*2", "=Sheet 2::Table 1::C3×2", "20"),
        ((4, 1), "=A2+Table 2::B2", "=A2+Table 2::B2", "6"),
        // this table by its own name: an ordinary reference
        ((5, 1), "=Table 1::A2", "=A2", "5"),
    ];
    wb.doc.begin(&mut h, "formulas");
    for ((r, c), f, ..) in typed {
        wb.doc.set_formula_text(&mut h, t1, r, c, f).unwrap_or_else(|e| panic!("{f}: {e}"));
    }
    wb.doc.end(&mut h);
    for ((r, c), f, shown, v) in typed {
        assert_eq!(wb.doc.formula_text(t1, r, c).as_deref(), Some(shown), "{f}");
        assert_eq!(cell(&wb, t1, r, c), v, "{f}");
    }

    // an unknown table is an error, nothing is written
    wb.doc.begin(&mut h, "bad");
    let e = wb.doc.set_formula_text(&mut h, t1, 6, 1, "=Table 9::B2").unwrap_err().to_string();
    wb.doc.end(&mut h);
    assert!(e.contains("Table 9"), "{e}");
    assert!(wb.doc.formula_text(t1, 6, 1).is_none());

    // the other table changes: the formulas reading it follow at once
    wb.doc.begin(&mut h, "edit");
    wb.doc.set_cell(&mut h, t2, 1, 1, &CellInput::Number(100.0)).unwrap();
    wb.doc.end(&mut h);
    assert_eq!(cell(&wb, t1, 1, 1), "100");
    assert_eq!(cell(&wb, t1, 2, 1), "109");
    assert_eq!(cell(&wb, t1, 4, 1), "105");

    // saved and reopened: the same text (also as read straight from the stored AST, by the
    // owner uid's family as Numbers' own files are) and values
    let back = Workbook::open_bytes("x.numbers", &wb.doc.to_bytes().unwrap()).unwrap();
    for ((r, c), f, shown, _) in typed {
        assert_eq!(back.doc.formula_text(t1, r, c).as_deref(), Some(shown), "{f}");
        if f.contains("::") && !f.starts_with("=Table 1") {
            assert_eq!(nm_core::formula::formula_text(back.file(), t1, r, c).as_deref(), Some(shown), "{f} from the AST");
        }
    }
    assert_eq!(cell(&back, t1, 3, 1), "20");

    // the calculation engine: edges with the other tables' owners, and their uuid references
    let k = back.file();
    let fods: Vec<_> = k.objects_of("TSCE.FormulaOwnerDependenciesArchive").map(|(_, m)| m).collect();
    let refs = fods.iter().filter_map(|m| m.msg("uuid_references")).map(|u| u.count("table_refs")).max().unwrap_or(0);
    assert_eq!(refs, 2, "Table 2 and Sheet 2's Table 1");
    let edges = k.objects_of("TSCE.CellRecordTileArchive").flat_map(|(_, m)| m.msgs("cell_records").cloned().collect::<Vec<_>>()).filter(|r| r.msg("expanded_edges").is_some_and(|e| !e.u64s("internal_owner_id_for_edge").is_empty())).count();
    assert!(edges >= 3, "{edges}");

    // reopened, it still recalculates; and rows added above move the formula, not its target
    let mut back = back;
    back.doc.begin(&mut h, "edit 2");
    back.doc.set_cell(&mut h, t3, 2, 2, &CellInput::Number(7.0)).unwrap();
    back.doc.end(&mut h);
    assert_eq!(cell(&back, t1, 3, 1), "14");
    back.doc.begin(&mut h, "rows");
    back.doc.table_insert(&mut h, t1, Axis::Row, 1, 1).unwrap();
    back.doc.end(&mut h);
    assert_eq!(back.doc.formula_text(t1, 2, 1).as_deref(), Some("=Table 2::B2"));
    assert_eq!(back.doc.formula_text(t1, 4, 1).as_deref(), Some("=Sheet 2::Table 1::C3×2"));
    assert_eq!(cell(&back, t1, 4, 1), "14");

    // rows added to / removed from the table that is read: the references follow its cells
    assert_eq!(back.doc.table_edit_blocker(t2), None);
    back.doc.begin(&mut h, "rows 2");
    back.doc.table_insert(&mut h, t2, Axis::Row, 1, 1).unwrap();
    back.doc.end(&mut h);
    assert_eq!(back.doc.formula_text(t1, 2, 1).as_deref(), Some("=Table 2::B3"));
    assert_eq!(back.doc.formula_text(t1, 3, 1).as_deref(), Some("=SUM(Table 2::B3:B6)"));
    assert_eq!(cell(&back, t1, 2, 1), "100");
    back.doc.begin(&mut h, "rows 3");
    back.doc.table_delete(&mut h, t2, Axis::Row, 1).unwrap();
    back.doc.end(&mut h);
    assert_eq!(back.doc.formula_text(t1, 2, 1).as_deref(), Some("=Table 2::B2"));
    assert_eq!(cell(&back, t1, 3, 1), "109");

    // a cross-table loop doesn't hang: each table is recalculated once per change
    back.doc.begin(&mut h, "loop");
    back.doc.set_formula_text(&mut h, t2, 6, 1, "=Table 1::B3+1").unwrap();
    back.doc.set_formula_text(&mut h, t1, 8, 1, "=Table 2::B7+1").unwrap();
    back.doc.set_cell(&mut h, t2, 1, 1, &CellInput::Number(1.0)).unwrap();
    back.doc.end(&mut h);
    assert_eq!(cell(&back, t2, 6, 1), "2");
    assert_eq!(cell(&back, t1, 8, 1), "3");
    // ... and formulas reading each other in a circle stop after a few rounds
    back.doc.begin(&mut h, "circle");
    back.doc.set_formula_text(&mut h, t2, 7, 1, "=Table 1::B10+1").unwrap();
    back.doc.set_formula_text(&mut h, t1, 9, 1, "=Table 2::B8+1").unwrap();
    back.doc.set_cell(&mut h, t2, 1, 1, &CellInput::Number(2.0)).unwrap();
    back.doc.end(&mut h);
    assert_eq!(cell(&back, t1, 8, 1), "4");
}
