//! Headless unit tests for declarative `.sector` level parsing, disk loading, catalog
//! consistency, and running-bond / staggered / uniform wall layout geometry
//! (decoupled from rendering / Macroquad).

use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use brickwall_game::levels::{
    BUILTIN_SECTOR_SOURCES, BrickKind, SectorBlueprint, SectorCatalog, SectorLayoutError,
    SectorLoadError, SectorParseError, WallLayoutConfig, WallLayoutStyle, build_wall_bricks,
    load_sector_from_file,
};
use brickwall_game::physics::PlayfieldBounds;

#[test]
fn parses_crlf_comments_mixed_case_headers_and_whitespace_separated_rows() {
    let source = concat!(
        "# Leading full-line comment\r\n",
        "\r\n",
        "CODE: SECTOR 99-Z  # inline comment\r\n",
        "Title:   TEST FOUNDRY  \r\n",
        "Style: Running-Bond\r\n",
        "Columns: 4\r\n",
        "brick_height: 30.0\r\n",
        "gap_x: 4.0\r\n",
        "gap_y: 6.0\r\n",
        "margin_x: 10.0\r\n",
        "margin_top: 14.0\r\n",
        "min_bottom_clearance: 110.0\r\n",
        "LAYOUT: # start of masonry grid\r\n",
        "  t  s  m  g  # even row: 4 cells\r\n",
        "  .  T  S  M  .  # odd row: 5 cells (columns + 1)\r\n",
    );

    let bp = SectorBlueprint::parse(source).expect("valid CRLF sector must parse");
    assert_eq!(bp.code, "SECTOR 99-Z");
    assert_eq!(bp.title, "TEST FOUNDRY");
    assert_eq!(bp.display_header(), "SECTOR 99-Z // TEST FOUNDRY");
    assert_eq!(bp.layout.style, WallLayoutStyle::RunningBond);
    assert_eq!(bp.layout.columns, 4);
    assert!((bp.layout.brick_height - 30.0).abs() < 1e-5);
    assert!((bp.layout.gap_y - 6.0).abs() < 1e-5);
    assert_eq!(bp.row_count(), 2);
    assert_eq!(bp.total_brick_count(), 7);
    assert_eq!(bp.destructible_brick_count(), 6);
    assert_eq!(bp.indestructible_brick_count(), 1);
    assert_eq!(
        bp.rows[0],
        vec![
            Some(BrickKind::Terracotta),
            Some(BrickKind::ReinforcedStone),
            Some(BrickKind::RivetedMetal),
            Some(BrickKind::SteelGrate),
        ]
    );
    assert_eq!(
        bp.rows[1],
        vec![
            None,
            Some(BrickKind::Terracotta),
            Some(BrickKind::ReinforcedStone),
            Some(BrickKind::RivetedMetal),
            None,
        ]
    );
}

#[test]
fn layout_style_aliases_and_column_inference_work_for_all_three_styles() {
    assert_eq!(WallLayoutStyle::parse("running_bond"), Some(WallLayoutStyle::RunningBond));
    assert_eq!(WallLayoutStyle::parse("running-bond"), Some(WallLayoutStyle::RunningBond));
    assert_eq!(WallLayoutStyle::parse("RunningBond"), Some(WallLayoutStyle::RunningBond));
    assert_eq!(WallLayoutStyle::parse("staggered_full_only"), Some(WallLayoutStyle::StaggeredFullOnly));
    assert_eq!(WallLayoutStyle::parse("staggered"), Some(WallLayoutStyle::StaggeredFullOnly));
    assert_eq!(WallLayoutStyle::parse("uniform_grid"), Some(WallLayoutStyle::UniformGrid));
    assert_eq!(WallLayoutStyle::parse("grid"), Some(WallLayoutStyle::UniformGrid));
    assert_eq!(WallLayoutStyle::parse("hexagonal"), None);

    let pf = PlayfieldBounds::default_virtual();

    // UniformGrid infers columns from row 0 (5 cells) and requires 5 cells on every row.
    let uniform_src = "\
code: SECTOR U-1
title: UNIFORM TEST
style: grid
layout:
TSMGT
..T..
";
    let uniform_bp = SectorBlueprint::parse(uniform_src).expect("uniform grid");
    assert_eq!(uniform_bp.layout.columns, 5);
    let uniform_def = uniform_bp.instantiate(&pf).expect("instantiate uniform");
    assert_eq!(uniform_def.bricks.len(), 6);
    // All bricks in uniform grid have identical full width.
    let w = uniform_def.bricks[0].bounds.width;
    for b in &uniform_def.bricks {
        assert!((b.bounds.width - w).abs() < 1e-4);
    }

    // StaggeredFullOnly infers columns = 4 from row 0, expects 3 cells on odd row 1.
    let staggered_src = "\
code: SECTOR S-1
title: STAGGERED TEST
style: staggered_full_only
layout:
TTTT
SMS
";
    let staggered_bp = SectorBlueprint::parse(staggered_src).expect("staggered full only");
    assert_eq!(staggered_bp.layout.columns, 4);
    let staggered_def = staggered_bp.instantiate(&pf).expect("instantiate staggered");
    assert_eq!(staggered_def.bricks.len(), 7);
    // Odd row's first brick (index 4) starts half a pitch inward from even row's first brick (index 0).
    let row0_x = staggered_def.bricks[0].bounds.x;
    let row1_x = staggered_def.bricks[4].bounds.x;
    let pitch = staggered_def.bricks[1].bounds.x - row0_x;
    assert!(((row1_x - row0_x) - pitch * 0.5).abs() < 1e-3);
}

#[test]
fn parser_reports_exact_diagnostics_for_every_malformed_input_category() {
    // Missing required code
    let err = SectorBlueprint::parse("title: X\nlayout:\nTTTT\n").unwrap_err();
    assert_eq!(err, SectorParseError::MissingField("code"));

    // Missing required title
    let err = SectorBlueprint::parse("code: SECTOR 01\nlayout:\nTTTT\n").unwrap_err();
    assert_eq!(err, SectorParseError::MissingField("title"));

    // Header line without colon
    let err = SectorBlueprint::parse("code: SECTOR 01\nbad header line\ntitle: X\nlayout:\nTTTT\n")
        .unwrap_err();
    assert_eq!(err, SectorParseError::InvalidHeaderLine { line: 2 });

    // Unknown header field
    let err = SectorBlueprint::parse("code: SECTOR 01\ntitle: X\ngravity: 9.8\nlayout:\nTTTT\n")
        .unwrap_err();
    assert_eq!(
        err,
        SectorParseError::UnknownField {
            line: 3,
            key: "gravity".to_string()
        }
    );

    // Non-empty value on layout: directive
    let err = SectorBlueprint::parse("code: SECTOR 01\ntitle: X\nlayout: inline\nTTTT\n")
        .unwrap_err();
    assert!(matches!(err, SectorParseError::InvalidFieldValue { line: 3, ref key, .. } if key == "layout"));

    // Empty code or title value
    assert!(matches!(
        SectorBlueprint::parse("code:   \ntitle: X\nlayout:\nTTTT\n"),
        Err(SectorParseError::InvalidFieldValue { line: 1, ref key, .. }) if key == "code"
    ));

    // Non-finite float fields (NaN / inf) rejected
    assert!(matches!(
        SectorBlueprint::parse("code: S\ntitle: T\nbrick_height: NaN\nlayout:\nTTTT\n"),
        Err(SectorParseError::InvalidFieldValue { line: 3, ref key, .. }) if key == "brick_height"
    ));
    assert!(matches!(
        SectorBlueprint::parse("code: S\ntitle: T\ngap_x: inf\nlayout:\nTTTT\n"),
        Err(SectorParseError::InvalidFieldValue { line: 3, ref key, .. }) if key == "gap_x"
    ));

    // Empty layout section (missing layout or zero rows)
    assert_eq!(
        SectorBlueprint::parse("code: S\ntitle: T\n").unwrap_err(),
        SectorParseError::EmptyLayout
    );
    assert_eq!(
        SectorBlueprint::parse("code: S\ntitle: T\nlayout:\n# only comment\n").unwrap_err(),
        SectorParseError::EmptyLayout
    );

    // Unknown brick symbol with exact line/row/col
    let err = SectorBlueprint::parse("code: S\ntitle: T\nstyle: uniform\nlayout:\nTTXT\n")
        .unwrap_err();
    assert_eq!(
        err,
        SectorParseError::UnknownBrickSymbol {
            line: 5,
            row: 0,
            col: 2,
            symbol: 'X',
        }
    );

    // Row width mismatch in running_bond (odd row must have columns + 1 = 5 cells, got 4)
    let err = SectorBlueprint::parse("code: S\ntitle: T\nstyle: running_bond\nlayout:\nTTTT\nTTTT\n")
        .unwrap_err();
    assert_eq!(
        err,
        SectorParseError::RowWidthMismatch {
            line: 6,
            row: 1,
            expected: 5,
            actual: 4,
        }
    );

    // Invalid layout config (negative margin_x or columns=0)
    assert!(matches!(
        SectorBlueprint::parse("code: S\ntitle: T\nmargin_x: -5\nlayout:\nTTTT\n"),
        Err(SectorParseError::InvalidLayoutConfig(SectorLayoutError::InvalidConfig(_)))
    ));
    assert!(matches!(
        SectorBlueprint::parse("code: S\ntitle: T\ncolumns: 0\nlayout:\nTTTT\n"),
        Err(SectorParseError::InvalidLayoutConfig(SectorLayoutError::InvalidConfig(_)))
    ));

    // Layout containing only SteelGrate / empty cells has zero destructible bricks
    assert_eq!(
        SectorBlueprint::parse("code: S\ntitle: T\nstyle: uniform\nlayout:\nG.G.\n.G.G\n")
            .unwrap_err(),
        SectorParseError::NoDestructibleBricks
    );
}

#[test]
fn layout_instantiation_rejects_overflowing_height_and_degenerate_playfields() {
    let pf = PlayfieldBounds::default_virtual();

    // Too many tall rows exceed max_wall_bottom (violating paddle clearance).
    let cfg = WallLayoutConfig {
        style: WallLayoutStyle::UniformGrid,
        columns: 4,
        brick_height: 200.0,
        min_bottom_clearance: 150.0,
        ..WallLayoutConfig::default()
    };
    let rows = vec![vec![Some(BrickKind::Terracotta); 4]; 4];
    assert!(matches!(
        build_wall_bricks(&rows, &cfg, &pf),
        Err(SectorLayoutError::ExceedsPlayfieldHeight { .. })
    ));

    // Zero-sized playfield is rejected cleanly.
    let bad_pf = PlayfieldBounds::new(brickwall_game::physics::Rect::new(0.0, 0.0, 0.0, 400.0));
    assert!(matches!(
        build_wall_bricks(&rows[..1], &WallLayoutConfig::default(), &bad_pf),
        Err(SectorLayoutError::InvalidPlayfield)
    ));
}

#[test]
fn disk_sector_files_match_embedded_builtin_catalog_and_instantiate_cleanly() {
    let catalog = SectorCatalog::builtin();
    assert_eq!(catalog.len(), BUILTIN_SECTOR_SOURCES.len());
    assert!(!catalog.is_empty());

    let asset_files = [
        "assets/sectors/sector_03b_brick_fabrication.sector",
        "assets/sectors/sector_04a_foundry_kiln.sector",
        "assets/sectors/sector_05c_smelter_baffles.sector",
        "assets/sectors/sector_06d_slag_reactor.sector",
    ];
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let pf = PlayfieldBounds::default_virtual();

    for (idx, rel_path) in asset_files.iter().enumerate() {
        let full_path = manifest_dir.join(rel_path);
        let loaded = load_sector_from_file(&full_path)
            .unwrap_or_else(|e| panic!("failed to load {}: {e}", full_path.display()));
        let builtin = catalog.get(idx).expect("matching builtin sector");
        assert_eq!(
            &loaded, builtin,
            "on-disk {} must stay in sync with embedded BUILTIN_SECTOR_SOURCES[{idx}]",
            rel_path
        );

        // Case-insensitive lookup by code succeeds.
        let (found_idx, _) = catalog
            .find_by_code(&loaded.code.to_ascii_lowercase())
            .expect("find_by_code must match");
        assert_eq!(found_idx, idx);

        // Instantiate bricks and verify strict geometric invariants:
        // 1. Every brick stays strictly inside playfield bounds with positive size.
        // 2. Every brick preserves bottom paddle clearance.
        // 3. No two bricks overlap.
        let def = loaded
            .instantiate(&pf)
            .unwrap_or_else(|e| panic!("failed to instantiate {}: {e}", loaded.code));
        assert!(def.bricks.iter().any(|b| b.is_destructible()));

        let max_bottom = pf.bottom() - loaded.layout.min_bottom_clearance + 1e-3;
        for (i, a) in def.bricks.iter().enumerate() {
            assert!(a.bounds.width > 0.0 && a.bounds.height > 0.0);
            assert!(a.bounds.left() >= pf.left() - 1e-3);
            assert!(a.bounds.right() <= pf.right() + 1e-3);
            assert!(a.bounds.top() >= pf.top() - 1e-3);
            assert!(a.bounds.bottom() <= max_bottom);

            for b in &def.bricks[(i + 1)..] {
                assert!(
                    !a.bounds.intersects(&b.bounds),
                    "bricks must never overlap in {}",
                    loaded.code
                );
            }
        }
    }
}

#[test]
fn load_sector_from_file_distinguishes_io_and_parse_errors() {
    let unique = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let missing = std::env::temp_dir().join(format!("nonexistent_sector_{unique}.sector"));
    assert!(matches!(load_sector_from_file(&missing), Err(SectorLoadError::Io(_))));

    let bad_file = std::env::temp_dir().join(format!("malformed_sector_{unique}.sector"));
    std::fs::write(&bad_file, "code: BAD\ntitle: BAD\nlayout:\n????\n").unwrap();
    assert!(matches!(
        load_sector_from_file(&bad_file),
        Err(SectorLoadError::Parse(SectorParseError::UnknownBrickSymbol { .. }))
    ));
    let _ = std::fs::remove_file(&bad_file);
}
