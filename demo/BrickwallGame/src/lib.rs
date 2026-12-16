//! Brickwall Game core library.
//!
//! Pure game logic modules (`game`, `physics`, `levels`, `powerups`) are decoupled
//! from Macroquad rendering (`render`) so simulation logic can be tested headlessly.

pub mod game;
pub mod levels;
pub mod physics;
pub mod powerups;
pub mod render;

#[cfg(test)]
mod tests {
    use crate::game::{GamePhase, GameState, INITIAL_INTEGRITY, InputState};
    use crate::levels::{Brick, BrickKind, SectorProgress};
    use crate::physics::{Rect, Vec2};
    use crate::powerups::PowerUpKind;

    #[test]
    fn initial_game_state_is_consistent() {
        let state = GameState::new();
        assert_eq!(state.phase, GamePhase::Title);
        assert_eq!(state.integrity, INITIAL_INTEGRITY);
        assert_eq!(state.balls.len(), 1);
        assert!(state.balls[0].attached_to_paddle);
        assert_eq!(state.score.score, 0);
        assert_eq!(state.score.combo_multiplier, 1);
    }

    #[test]
    fn rect_intersection_and_vec_normalization_work() {
        let a = Rect::new(0.0, 0.0, 10.0, 10.0);
        let b = Rect::new(5.0, 5.0, 10.0, 10.0);
        let c = Rect::new(20.0, 20.0, 5.0, 5.0);
        assert!(a.intersects(&b));
        assert!(!a.intersects(&c));

        let n = Vec2::new(3.0, 4.0).normalized();
        assert!((n.x - 0.6).abs() < 1e-5);
        assert!((n.y - 0.8).abs() < 1e-5);
    }

    #[test]
    fn sector_progress_ignores_indestructible_steel_grates() {
        let mut destroyed_terracotta = Brick::new(BrickKind::Terracotta, Rect::new(0.0, 0.0, 40.0, 20.0));
        destroyed_terracotta.hp = 0;

        let bricks = vec![
            destroyed_terracotta,
            Brick::new(BrickKind::ReinforcedStone, Rect::new(40.0, 0.0, 40.0, 20.0)),
            Brick::new(BrickKind::SteelGrate, Rect::new(80.0, 0.0, 40.0, 20.0)),
        ];

        let progress = SectorProgress::from_bricks(&bricks);
        assert_eq!(progress.total_destructible, 2);
        assert_eq!(progress.destroyed, 1);
        assert!((progress.ratio() - 0.5).abs() < 1e-5);
        assert!(!progress.is_cleared());
    }

    #[test]
    fn active_modules_tick_and_expire() {
        let mut state = GameState::new();
        state.phase = GamePhase::Playing;
        state
            .active_modules
            .activate_or_refresh(PowerUpKind::OversizedBeam, 5.0);
        assert!(state.active_modules.is_active(PowerUpKind::OversizedBeam));

        state.update(3.0, &InputState::default());
        assert!(state.active_modules.is_active(PowerUpKind::OversizedBeam));

        state.update(2.5, &InputState::default());
        assert!(!state.active_modules.is_active(PowerUpKind::OversizedBeam));
    }
}
