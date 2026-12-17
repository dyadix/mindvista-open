//! Headless unit tests for brick durability, damage states, and sector progress
//! (decoupled from rendering / Macroquad).

use brickwall_game::levels::{
    Brick, BrickDamageState, BrickDurability, BrickHitOutcome, BrickKind, BrickSurfaceDetail,
    SectorProgress,
};
use brickwall_game::physics::{BrickCollider, Rect};

const SAMPLE_RECT: Rect = Rect::new(100.0, 100.0, 80.0, 34.0);

#[test]
fn all_four_brick_archetypes_have_consistent_specs_and_symbols() {
    assert_eq!(BrickKind::ALL.len(), 4);

    // Terracotta: 1-HP standard masonry
    let t = BrickKind::Terracotta;
    assert_eq!(t.durability(), BrickDurability::Destructible(1));
    assert_eq!(t.max_hp(), 1);
    assert!(t.is_destructible());
    assert!(!t.has_cracked_state());
    assert_eq!(t.base_points(), 100);
    assert_eq!(t.chip_points(), 0);
    assert_eq!(t.symbol(), 'T');
    assert_eq!(t.visual().surface, BrickSurfaceDetail::PlainMasonry);

    // Reinforced Stone: 2-HP stone block with cracked state
    let s = BrickKind::ReinforcedStone;
    assert_eq!(s.durability(), BrickDurability::Destructible(2));
    assert_eq!(s.max_hp(), 2);
    assert!(s.is_destructible());
    assert!(s.has_cracked_state());
    assert_eq!(s.base_points(), 200);
    assert_eq!(s.chip_points(), 25);
    assert_eq!(s.symbol(), 'S');
    assert_eq!(s.visual().surface, BrickSurfaceDetail::StoneBlock);

    // Riveted Metal: 3-HP riveted steel plate with cracked & heavily cracked states
    let m = BrickKind::RivetedMetal;
    assert_eq!(m.durability(), BrickDurability::Destructible(3));
    assert_eq!(m.max_hp(), 3);
    assert!(m.is_destructible());
    assert!(m.has_cracked_state());
    assert_eq!(m.base_points(), 500);
    assert_eq!(m.chip_points(), 50);
    assert_eq!(m.symbol(), 'M');
    assert_eq!(m.visual().surface, BrickSurfaceDetail::RivetedPlate);

    // Steel Grate: indestructible barrier
    let g = BrickKind::SteelGrate;
    assert_eq!(g.durability(), BrickDurability::Indestructible);
    assert_eq!(g.max_hp(), 0);
    assert!(!g.is_destructible());
    assert!(!g.has_cracked_state());
    assert_eq!(g.base_points(), 0);
    assert_eq!(g.chip_points(), 0);
    assert_eq!(g.drop_chance(), 0.0);
    assert_eq!(g.symbol(), 'G');
    assert_eq!(g.visual().surface, BrickSurfaceDetail::SteelGrate);

    // Case-insensitive symbol round-trip and rejection of unknown symbols.
    for kind in BrickKind::ALL {
        let upper = kind.symbol();
        let lower = upper.to_ascii_lowercase();
        assert_eq!(BrickKind::from_symbol(upper), Some(kind));
        assert_eq!(BrickKind::from_symbol(lower), Some(kind));
    }
    for unknown in ['.', ' ', 'X', '0', '#', '?'] {
        assert_eq!(BrickKind::from_symbol(unknown), None);
    }
}

#[test]
fn terracotta_single_hit_destruction_and_post_destruction_invariants() {
    let mut brick = Brick::new(BrickKind::Terracotta, SAMPLE_RECT);
    assert!(brick.is_alive());
    assert!(brick.is_solid());
    assert_eq!(brick.damage_state(), BrickDamageState::Intact);
    assert_eq!(brick.damage_state().crack_level(), 0);
    assert_eq!(brick.damage_taken(), 0);
    assert!((brick.health_ratio() - 1.0).abs() < 1e-6);
    assert_eq!(brick.fill_color(), BrickKind::Terracotta.visual().base_fill);

    // Zero damage is ignored and leaves brick untouched.
    assert_eq!(brick.take_damage(0), BrickHitOutcome::Ignored);
    assert_eq!(brick.hp, 1);

    // Single hit destroys it and awards 100 base points.
    let outcome = brick.hit();
    assert_eq!(outcome, BrickHitOutcome::Destroyed { points: 100 });
    assert!(outcome.is_destroyed());
    assert!(!outcome.was_damaged());
    assert!(!outcome.was_deflected());

    assert_eq!(brick.hp, 0);
    assert!(!brick.is_alive());
    assert!(!brick.is_solid());
    assert_eq!(brick.damage_state(), BrickDamageState::Destroyed);
    assert!(!brick.damage_state().is_alive());
    assert!(!brick.is_cracked());
    assert_eq!(brick.damage_taken(), 1);
    assert!((brick.health_ratio() - 0.0).abs() < 1e-6);

    // Subsequent hits on an already-destroyed brick are ignored.
    assert_eq!(brick.hit(), BrickHitOutcome::Ignored);
    assert!(!brick.apply_hit());
    assert!(!brick.on_ball_hit());
}

#[test]
fn reinforced_stone_transitions_intact_to_cracked_to_destroyed() {
    let mut stone = Brick::new(BrickKind::ReinforcedStone, SAMPLE_RECT);
    assert_eq!(stone.hp, 2);
    assert_eq!(stone.damage_state(), BrickDamageState::Intact);
    assert!(!stone.is_cracked());

    // First hit chips stone into Cracked state (crack_level 1) with 25 chip points.
    let first = stone.hit();
    assert_eq!(
        first,
        BrickHitOutcome::Damaged {
            remaining_hp: 1,
            state: BrickDamageState::Cracked,
            chip_points: 25,
        }
    );
    assert!(first.was_damaged());
    assert!(stone.is_alive() && stone.is_solid());
    assert!(stone.is_cracked());
    assert_eq!(stone.damage_state(), BrickDamageState::Cracked);
    assert_eq!(stone.damage_state().crack_level(), 1);
    assert_eq!(stone.damage_taken(), 1);
    assert!((stone.health_ratio() - 0.5).abs() < 1e-6);
    assert_eq!(stone.fill_color(), BrickKind::ReinforcedStone.visual().damaged_fill);

    // Second hit breaks stone and awards 200 base points.
    let second = stone.hit();
    assert_eq!(second, BrickHitOutcome::Destroyed { points: 200 });
    assert!(!stone.is_alive() && !stone.is_solid());
    assert_eq!(stone.damage_state(), BrickDamageState::Destroyed);
    assert_eq!(stone.damage_taken(), 2);
}

#[test]
fn riveted_metal_progresses_through_intact_cracked_heavily_cracked_and_destroyed() {
    let mut metal = Brick::new(BrickKind::RivetedMetal, SAMPLE_RECT);
    assert_eq!(metal.hp, 3);
    assert_eq!(metal.damage_state(), BrickDamageState::Intact);
    assert_eq!(metal.fill_color(), BrickKind::RivetedMetal.visual().base_fill);

    // Hit 1: 3 -> 2 HP (Cracked, crack_level 1)
    let hit1 = metal.hit();
    assert_eq!(
        hit1,
        BrickHitOutcome::Damaged {
            remaining_hp: 2,
            state: BrickDamageState::Cracked,
            chip_points: 50,
        }
    );
    assert_eq!(metal.damage_state(), BrickDamageState::Cracked);
    assert_eq!(metal.damage_state().crack_level(), 1);
    assert!((metal.health_ratio() - (2.0 / 3.0)).abs() < 1e-5);
    assert_eq!(metal.fill_color(), BrickKind::RivetedMetal.visual().damaged_fill);

    // Hit 2: 2 -> 1 HP (HeavilyCracked, crack_level 2)
    let hit2 = metal.hit();
    assert_eq!(
        hit2,
        BrickHitOutcome::Damaged {
            remaining_hp: 1,
            state: BrickDamageState::HeavilyCracked,
            chip_points: 50,
        }
    );
    assert!(metal.is_cracked());
    assert_eq!(metal.damage_state(), BrickDamageState::HeavilyCracked);
    assert_eq!(metal.damage_state().crack_level(), 2);
    assert!((metal.health_ratio() - (1.0 / 3.0)).abs() < 1e-5);
    assert_eq!(metal.fill_color(), BrickKind::RivetedMetal.visual().critical_fill);

    // Hit 3: 1 -> 0 HP (Destroyed, 500 points)
    let hit3 = metal.hit();
    assert_eq!(hit3, BrickHitOutcome::Destroyed { points: 500 });
    assert!(!metal.is_solid());
    assert_eq!(metal.damage_state(), BrickDamageState::Destroyed);
    assert_eq!(metal.damage_state().crack_level(), 0);
}

#[test]
fn steel_grate_is_permanently_indestructible_under_repeated_and_massive_damage() {
    let mut grate = Brick::new(BrickKind::SteelGrate, SAMPLE_RECT);
    assert!(!grate.is_destructible());
    assert!(grate.is_alive());
    assert!(grate.is_solid());
    assert_eq!(grate.damage_state(), BrickDamageState::Indestructible);
    assert!(!grate.is_cracked());
    assert_eq!(grate.damage_taken(), 0);
    assert!((grate.health_ratio() - 1.0).abs() < 1e-6);

    for dmg in [0u8, 1, 5, u8::MAX] {
        let out = grate.take_damage(dmg);
        assert_eq!(out, BrickHitOutcome::Deflected);
        assert!(out.was_deflected());
        assert!(grate.is_alive());
        assert!(grate.is_solid());
        assert_eq!(grate.hp, 0);
        assert_eq!(grate.damage_state(), BrickDamageState::Indestructible);
    }

    assert!(!grate.on_ball_hit());
    assert!(grate.is_solid());
}

#[test]
fn custom_hp_and_multi_damage_saturate_cleanly_and_scale_heavy_crack_threshold() {
    // Custom 0 HP on a destructible brick clamps safely to 1 HP.
    let clamped = Brick::with_hp(BrickKind::Terracotta, SAMPLE_RECT, 0);
    assert_eq!(clamped.max_hp, 1);
    assert_eq!(clamped.hp, 1);

    // Custom HP on SteelGrate is ignored (stays 0 / Indestructible).
    let custom_grate = Brick::with_hp(BrickKind::SteelGrate, SAMPLE_RECT, 10);
    assert_eq!(custom_grate.max_hp, 0);
    assert_eq!(custom_grate.hp, 0);
    assert_eq!(custom_grate.damage_state(), BrickDamageState::Indestructible);

    // Custom 6-HP reinforced plate transitions: 6 (Intact) -> 4 (Cracked) -> 2 (HeavilyCracked, 2/6 <= 1/3) -> 0 (Destroyed).
    let mut heavy = Brick::with_hp(BrickKind::RivetedMetal, SAMPLE_RECT, 6);
    assert_eq!(heavy.damage_state(), BrickDamageState::Intact);

    let d1 = heavy.take_damage(2);
    assert_eq!(
        d1,
        BrickHitOutcome::Damaged {
            remaining_hp: 4,
            state: BrickDamageState::Cracked,
            chip_points: 50,
        }
    );

    let d2 = heavy.take_damage(2);
    assert_eq!(
        d2,
        BrickHitOutcome::Damaged {
            remaining_hp: 2,
            state: BrickDamageState::HeavilyCracked,
            chip_points: 50,
        }
    );

    // Over-damage saturates cleanly to 0 HP without underflow.
    let d3 = heavy.take_damage(u8::MAX);
    assert_eq!(d3, BrickHitOutcome::Destroyed { points: 500 });
    assert_eq!(heavy.hp, 0);
    assert_eq!(heavy.damage_taken(), 6);
}

#[test]
fn sector_progress_accurately_tracks_durability_depletion_and_never_falsely_rounds_to_100() {
    // 200 terracotta bricks + 5 indestructible steel grates.
    let mut bricks: Vec<Brick> = (0..200)
        .map(|i| Brick::new(BrickKind::Terracotta, Rect::new(i as f32, 0.0, 10.0, 10.0)))
        .collect();
    for i in 0..5 {
        bricks.push(Brick::new(
            BrickKind::SteelGrate,
            Rect::new(i as f32, 20.0, 10.0, 10.0),
        ));
    }

    let initial = SectorProgress::from_bricks(&bricks);
    assert_eq!(initial.total_destructible, 200);
    assert_eq!(initial.destroyed, 0);
    assert_eq!(initial.remaining(), 200);
    assert_eq!(initial.percentage_rounded(), 0);
    assert!(!initial.is_cleared());

    // Destroy 199 of 200 bricks (99.5%): rounded percentage MUST cap at 99% until all 200 are gone.
    for brick in bricks.iter_mut().take(199) {
        assert!(brick.on_ball_hit());
    }
    let almost = SectorProgress::from_bricks(&bricks);
    assert_eq!(almost.destroyed, 199);
    assert_eq!(almost.remaining(), 1);
    assert!((almost.percentage() - 99.5).abs() < 1e-4);
    assert_eq!(almost.percentage_rounded(), 99, "must not display 100% while 1 brick remains");
    assert!(!almost.is_cleared());

    // Destroy final destructible brick while SteelGrates remain intact.
    assert!(bricks[199].on_ball_hit());
    let cleared = SectorProgress::from_bricks(&bricks);
    assert_eq!(cleared.destroyed, 200);
    assert_eq!(cleared.remaining(), 0);
    assert_eq!(cleared.percentage_rounded(), 100);
    assert!(cleared.is_cleared());
}
