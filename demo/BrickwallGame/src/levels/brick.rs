//! Brick archetypes, specifications, durability, and cracked/damage state modeling.
//!
//! Defines the four industrial brick types inspired by `Screenshot.jpeg`:
//! - **Terracotta** (`T`): standard 1-HP clay brick.
//! - **Reinforced Stone** (`S`): 2-HP concrete-stone block with a visible cracked state.
//! - **Riveted Metal** (`M`): 3-HP high-durability riveted steel plate with progressive cracking.
//! - **Steel Grate** (`G`): indestructible ventilated steel barrier.
//!
//! Kept 100% decoupled from Macroquad so brick definitions and damage transitions can be
//! unit-tested headlessly across Linux, Windows, and macOS.

use crate::physics::{BrickCollider, Rect};

/// Pure RGBA color descriptor (`0.0..=1.0` per channel) decoupled from rendering backends.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rgba {
    pub r: f32,
    pub g: f32,
    pub b: f32,
    pub a: f32,
}

impl Rgba {
    pub const fn new(r: f32, g: f32, b: f32, a: f32) -> Self {
        Self { r, g, b, a }
    }

    pub const fn rgb(r: f32, g: f32, b: f32) -> Self {
        Self { r, g, b, a: 1.0 }
    }

    pub const fn to_array(self) -> [f32; 4] {
        [self.r, self.g, self.b, self.a]
    }
}

/// Structural durability model for a brick archetype.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BrickDurability {
    /// Destructible brick with finite hit points (`>= 1`).
    Destructible(u8),
    /// Permanent obstacle that deflects balls and lasers without taking damage.
    Indestructible,
}

impl BrickDurability {
    pub const fn is_destructible(self) -> bool {
        matches!(self, Self::Destructible(_))
    }

    /// Returns finite max HP for destructible bricks, or `0` for indestructible bricks.
    pub const fn max_hp(self) -> u8 {
        match self {
            Self::Destructible(hp) => hp,
            Self::Indestructible => 0,
        }
    }
}

/// Surface detail motif drawn over a brick's base rectangle in simplified 2D primitive rendering.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BrickSurfaceDetail {
    /// Standard clay masonry brick with subtle bevels.
    PlainMasonry,
    /// Concrete/stone block with recessed stone framing and prominent crack rendering.
    StoneBlock,
    /// Heavy metallic plate featuring four corner rivets and inner plate seam.
    RivetedPlate,
    /// Indestructible steel barrier with vertical ventilation grate bars and corner rivets.
    SteelGrate,
}

/// Pure visual styling specification for a brick archetype.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BrickVisualSpec {
    /// Primary fill color when intact (or indestructible).
    pub base_fill: Rgba,
    /// Fill color when damaged into the [`BrickDamageState::Cracked`] state.
    pub damaged_fill: Rgba,
    /// Fill color when reduced to the [`BrickDamageState::HeavilyCracked`] state.
    pub critical_fill: Rgba,
    /// Top/left bevel highlight accent.
    pub highlight: Rgba,
    /// Dark outer mortar/frame outline color.
    pub border: Rgba,
    /// Accent color for rivets, steel grate slats, or inner stone seams.
    pub detail_accent: Rgba,
    /// Fracture line color for cracked and heavily cracked bricks.
    pub crack_color: Rgba,
    /// Structural detail style matching the industrial theme in `Screenshot.jpeg`.
    pub surface: BrickSurfaceDetail,
}

impl BrickVisualSpec {
    /// Selects the fill color corresponding to a brick's current [`BrickDamageState`].
    pub const fn fill_for_state(&self, state: BrickDamageState) -> Rgba {
        match state {
            BrickDamageState::Indestructible | BrickDamageState::Intact => self.base_fill,
            BrickDamageState::Cracked => self.damaged_fill,
            BrickDamageState::HeavilyCracked | BrickDamageState::Destroyed => self.critical_fill,
        }
    }
}

/// Brick archetypes inspired by the industrial brickwall in `Screenshot.jpeg`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BrickKind {
    /// Standard terracotta brick (1 HP, breaks on a single hit).
    Terracotta,
    /// Reinforced stone brick (2 HP, enters visible cracked state after first hit).
    ReinforcedStone,
    /// Riveted metal plate brick (3 HP, high durability with cracked and heavily cracked states).
    RivetedMetal,
    /// Indestructible steel grate obstacle (cannot be damaged or destroyed).
    SteelGrate,
}

/// Complete immutable gameplay and visual specification for a [`BrickKind`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BrickSpec {
    pub kind: BrickKind,
    /// Human-readable industrial display name.
    pub name: &'static str,
    /// Single-character ASCII symbol used in data-driven sector/level layouts.
    pub symbol: char,
    /// Hit-point durability or indestructibility rule.
    pub durability: BrickDurability,
    /// Base score awarded when this brick is destroyed.
    pub base_points: u32,
    /// Non-lethal chip score awarded when a multi-HP brick takes damage without breaking.
    pub chip_points: u32,
    /// Base probability (`0.0..=1.0`) of dropping a falling power-up when destroyed.
    pub drop_chance: f32,
    /// Pure visual styling metadata matched to `Screenshot.jpeg`.
    pub visual: BrickVisualSpec,
}

impl BrickKind {
    /// All supported brick archetypes in canonical order.
    pub const ALL: [Self; 4] = [
        Self::Terracotta,
        Self::ReinforcedStone,
        Self::RivetedMetal,
        Self::SteelGrate,
    ];

    /// Returns the full gameplay and visual specification for this brick archetype.
    pub const fn spec(self) -> BrickSpec {
        match self {
            Self::Terracotta => BrickSpec {
                kind: Self::Terracotta,
                name: "Terracotta",
                symbol: 'T',
                durability: BrickDurability::Destructible(1),
                base_points: 100,
                chip_points: 0,
                drop_chance: 0.12,
                visual: BrickVisualSpec {
                    base_fill: Rgba::rgb(0.75, 0.37, 0.23),
                    damaged_fill: Rgba::rgb(0.66, 0.31, 0.19),
                    critical_fill: Rgba::rgb(0.58, 0.26, 0.16),
                    highlight: Rgba::rgb(0.86, 0.50, 0.34),
                    border: Rgba::rgb(0.14, 0.11, 0.10),
                    detail_accent: Rgba::rgb(0.58, 0.27, 0.17),
                    crack_color: Rgba::rgb(0.16, 0.10, 0.08),
                    surface: BrickSurfaceDetail::PlainMasonry,
                },
            },
            Self::ReinforcedStone => BrickSpec {
                kind: Self::ReinforcedStone,
                name: "Reinforced Stone",
                symbol: 'S',
                durability: BrickDurability::Destructible(2),
                base_points: 200,
                chip_points: 25,
                drop_chance: 0.22,
                visual: BrickVisualSpec {
                    base_fill: Rgba::rgb(0.68, 0.67, 0.63),
                    damaged_fill: Rgba::rgb(0.57, 0.56, 0.52),
                    critical_fill: Rgba::rgb(0.47, 0.46, 0.43),
                    highlight: Rgba::rgb(0.80, 0.79, 0.75),
                    border: Rgba::rgb(0.15, 0.16, 0.17),
                    detail_accent: Rgba::rgb(0.49, 0.48, 0.45),
                    crack_color: Rgba::rgb(0.13, 0.14, 0.15),
                    surface: BrickSurfaceDetail::StoneBlock,
                },
            },
            Self::RivetedMetal => BrickSpec {
                kind: Self::RivetedMetal,
                name: "Riveted Metal",
                symbol: 'M',
                durability: BrickDurability::Destructible(3),
                base_points: 500,
                chip_points: 50,
                drop_chance: 0.35,
                visual: BrickVisualSpec {
                    base_fill: Rgba::rgb(0.44, 0.48, 0.53),
                    damaged_fill: Rgba::rgb(0.38, 0.41, 0.46),
                    critical_fill: Rgba::rgb(0.33, 0.33, 0.36),
                    highlight: Rgba::rgb(0.60, 0.65, 0.70),
                    border: Rgba::rgb(0.13, 0.15, 0.18),
                    detail_accent: Rgba::rgb(0.74, 0.78, 0.83),
                    crack_color: Rgba::rgb(0.10, 0.11, 0.13),
                    surface: BrickSurfaceDetail::RivetedPlate,
                },
            },
            Self::SteelGrate => BrickSpec {
                kind: Self::SteelGrate,
                name: "Steel Grate",
                symbol: 'G',
                durability: BrickDurability::Indestructible,
                base_points: 0,
                chip_points: 0,
                drop_chance: 0.0,
                visual: BrickVisualSpec {
                    base_fill: Rgba::rgb(0.28, 0.31, 0.35),
                    damaged_fill: Rgba::rgb(0.28, 0.31, 0.35),
                    critical_fill: Rgba::rgb(0.28, 0.31, 0.35),
                    highlight: Rgba::rgb(0.47, 0.51, 0.56),
                    border: Rgba::rgb(0.10, 0.12, 0.14),
                    detail_accent: Rgba::rgb(0.56, 0.60, 0.65),
                    crack_color: Rgba::rgb(0.10, 0.12, 0.14),
                    surface: BrickSurfaceDetail::SteelGrate,
                },
            },
        }
    }

    /// Parses a brick archetype from its single-character layout symbol (case-insensitive).
    ///
    /// Recognized symbols:
    /// - `'T'` / `'t'` -> [`BrickKind::Terracotta`]
    /// - `'S'` / `'s'` -> [`BrickKind::ReinforcedStone`]
    /// - `'M'` / `'m'` -> [`BrickKind::RivetedMetal`]
    /// - `'G'` / `'g'` -> [`BrickKind::SteelGrate`]
    pub const fn from_symbol(symbol: char) -> Option<Self> {
        match symbol {
            'T' | 't' => Some(Self::Terracotta),
            'S' | 's' => Some(Self::ReinforcedStone),
            'M' | 'm' => Some(Self::RivetedMetal),
            'G' | 'g' => Some(Self::SteelGrate),
            _ => None,
        }
    }

    /// Human-readable display name for this brick kind.
    pub const fn name(self) -> &'static str {
        self.spec().name
    }

    /// Canonical uppercase ASCII layout symbol for this brick kind.
    pub const fn symbol(self) -> char {
        self.spec().symbol
    }

    /// Structural durability model for this brick kind.
    pub const fn durability(self) -> BrickDurability {
        self.spec().durability
    }

    /// Default hit points for this brick kind (`0` means indestructible).
    pub const fn max_hp(self) -> u8 {
        self.spec().durability.max_hp()
    }

    /// Base score awarded when this brick is destroyed.
    pub const fn base_points(self) -> u32 {
        self.spec().base_points
    }

    /// Score awarded on non-lethal hits against multi-HP bricks.
    pub const fn chip_points(self) -> u32 {
        self.spec().chip_points
    }

    /// Base probability (`0.0..=1.0`) of dropping a power-up upon destruction.
    pub const fn drop_chance(self) -> f32 {
        self.spec().drop_chance
    }

    /// Whether this brick can be destroyed to advance sector completion.
    pub const fn is_destructible(self) -> bool {
        self.spec().durability.is_destructible()
    }

    /// Whether this brick kind transitions through a visible cracked state before breaking.
    pub const fn has_cracked_state(self) -> bool {
        self.max_hp() >= 2
    }

    /// Visual styling specification for this brick kind.
    pub const fn visual(self) -> BrickVisualSpec {
        self.spec().visual
    }
}

/// Structural integrity and visual damage state of a brick instance.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BrickDamageState {
    /// Indestructible obstacle (`SteelGrate`) that never cracks or breaks.
    Indestructible,
    /// Undamaged destructible brick at full HP.
    Intact,
    /// Multi-HP brick that has taken damage and displays visible cracks.
    Cracked,
    /// High-HP brick at critical durability (1 HP remaining on a 3+ HP brick).
    HeavilyCracked,
    /// Destroyed destructible brick (0 HP, no longer solid or rendered).
    Destroyed,
}

impl BrickDamageState {
    /// Returns `true` if the brick is still solid and present in the playfield.
    pub const fn is_alive(self) -> bool {
        !matches!(self, Self::Destroyed)
    }

    /// Returns `true` if the brick is alive and displaying structural cracks.
    pub const fn is_cracked(self) -> bool {
        matches!(self, Self::Cracked | Self::HeavilyCracked)
    }

    /// Severity tier for crack rendering (`0` = none, `1` = cracked, `2` = heavily cracked).
    pub const fn crack_level(self) -> u8 {
        match self {
            Self::Cracked => 1,
            Self::HeavilyCracked => 2,
            Self::Indestructible | Self::Intact | Self::Destroyed => 0,
        }
    }
}

/// Result of applying damage to a [`Brick`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BrickHitOutcome {
    /// Brick absorbed damage, remained alive, and transitioned to `state`.
    Damaged {
        remaining_hp: u8,
        state: BrickDamageState,
        chip_points: u32,
    },
    /// Brick was destroyed by this hit and awards `points` base score.
    Destroyed { points: u32 },
    /// Brick is indestructible (`SteelGrate`) and deflected the impact without damage.
    Deflected,
    /// Hit had no effect (brick was already destroyed or damage amount was `0`).
    Ignored,
}

impl BrickHitOutcome {
    pub const fn is_destroyed(self) -> bool {
        matches!(self, Self::Destroyed { .. })
    }

    pub const fn was_damaged(self) -> bool {
        matches!(self, Self::Damaged { .. })
    }

    pub const fn was_deflected(self) -> bool {
        matches!(self, Self::Deflected)
    }
}

/// Individual brick instance placed inside the playfield.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Brick {
    pub kind: BrickKind,
    pub bounds: Rect,
    pub hp: u8,
    pub max_hp: u8,
}

impl Brick {
    /// Creates a new brick using the default HP defined by `kind`.
    pub const fn new(kind: BrickKind, bounds: Rect) -> Self {
        let max_hp = kind.max_hp();
        Self {
            kind,
            bounds,
            hp: max_hp,
            max_hp,
        }
    }

    /// Creates a brick with a custom max HP override for special layouts.
    ///
    /// Indestructible kinds (`SteelGrate`) always stay at `0` HP (`Indestructible`);
    /// destructible kinds clamp `max_hp` to at least `1`.
    pub const fn with_hp(kind: BrickKind, bounds: Rect, max_hp: u8) -> Self {
        if !kind.is_destructible() {
            Self {
                kind,
                bounds,
                hp: 0,
                max_hp: 0,
            }
        } else {
            let effective_hp = if max_hp == 0 { 1 } else { max_hp };
            Self {
                kind,
                bounds,
                hp: effective_hp,
                max_hp: effective_hp,
            }
        }
    }

    pub const fn spec(&self) -> BrickSpec {
        self.kind.spec()
    }

    pub const fn is_destructible(&self) -> bool {
        self.kind.is_destructible()
    }

    pub const fn is_alive(&self) -> bool {
        !self.is_destructible() || self.hp > 0
    }

    pub const fn base_points(&self) -> u32 {
        self.kind.base_points()
    }

    /// Total hit points of damage absorbed by this brick so far (`0` for indestructible bricks).
    pub const fn damage_taken(&self) -> u8 {
        if !self.is_destructible() {
            0
        } else {
            self.max_hp.saturating_sub(self.hp)
        }
    }

    /// Remaining health fraction in `[0.0, 1.0]` (`1.0` for indestructible bricks).
    pub fn health_ratio(&self) -> f32 {
        if !self.is_destructible() {
            1.0
        } else if self.max_hp == 0 {
            0.0
        } else {
            (self.hp as f32 / self.max_hp as f32).clamp(0.0, 1.0)
        }
    }

    /// Computes the brick's current structural/visual damage state.
    pub const fn damage_state(&self) -> BrickDamageState {
        if !self.is_destructible() {
            return BrickDamageState::Indestructible;
        }
        if self.hp == 0 {
            return BrickDamageState::Destroyed;
        }
        if self.hp >= self.max_hp {
            return BrickDamageState::Intact;
        }
        if self.max_hp >= 3 && (self.hp == 1 || (self.hp as u16) * 3 <= self.max_hp as u16) {
            BrickDamageState::HeavilyCracked
        } else {
            BrickDamageState::Cracked
        }
    }

    /// Returns `true` when this brick is alive and currently in a cracked damage state.
    pub const fn is_cracked(&self) -> bool {
        self.damage_state().is_cracked()
    }

    /// Returns the fill color appropriate for this brick's kind and current damage state.
    pub const fn fill_color(&self) -> Rgba {
        self.kind.visual().fill_for_state(self.damage_state())
    }

    /// Applies `amount` hit points of damage and returns the detailed [`BrickHitOutcome`].
    pub fn take_damage(&mut self, amount: u8) -> BrickHitOutcome {
        if !self.is_destructible() {
            return BrickHitOutcome::Deflected;
        }
        if self.hp == 0 || amount == 0 {
            return BrickHitOutcome::Ignored;
        }

        self.hp = self.hp.saturating_sub(amount);
        if self.hp == 0 {
            BrickHitOutcome::Destroyed {
                points: self.kind.base_points(),
            }
        } else {
            BrickHitOutcome::Damaged {
                remaining_hp: self.hp,
                state: self.damage_state(),
                chip_points: self.kind.chip_points(),
            }
        }
    }

    /// Applies one standard hit of damage and returns the detailed [`BrickHitOutcome`].
    pub fn hit(&mut self) -> BrickHitOutcome {
        self.take_damage(1)
    }

    /// Applies one hit of damage to this brick.
    ///
    /// Destructible bricks decrement `hp` by 1 and return `true` on the hit that destroys them.
    /// Indestructible bricks (`SteelGrate`) and already-destroyed bricks return `false`.
    pub fn apply_hit(&mut self) -> bool {
        self.hit().is_destroyed()
    }
}

impl BrickCollider for Brick {
    fn is_solid(&self) -> bool {
        self.is_alive()
    }

    fn collider_bounds(&self) -> Rect {
        self.bounds
    }

    fn on_ball_hit(&mut self) -> bool {
        self.apply_hit()
    }
}
