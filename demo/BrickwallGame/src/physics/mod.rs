//! Pure 2D physics primitives, playfield bounds, and collision contracts.
//!
//! Kept independent of rendering and windowing APIs so simulation logic can be
//! unit-tested headlessly across Linux, Windows, and macOS.

/// 2D vector in virtual playfield coordinates.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Vec2 {
    pub x: f32,
    pub y: f32,
}

impl Vec2 {
    pub const ZERO: Self = Self { x: 0.0, y: 0.0 };

    pub const fn new(x: f32, y: f32) -> Self {
        Self { x, y }
    }

    pub fn length(self) -> f32 {
        (self.x * self.x + self.y * self.y).sqrt()
    }

    pub fn normalized(self) -> Self {
        let len = self.length();
        if len > f32::EPSILON {
            Self::new(self.x / len, self.y / len)
        } else {
            Self::ZERO
        }
    }
}

/// Axis-aligned bounding box in virtual playfield coordinates.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

impl Rect {
    pub const fn new(x: f32, y: f32, width: f32, height: f32) -> Self {
        Self {
            x,
            y,
            width,
            height,
        }
    }

    pub fn left(&self) -> f32 {
        self.x
    }

    pub fn right(&self) -> f32 {
        self.x + self.width
    }

    pub fn top(&self) -> f32 {
        self.y
    }

    pub fn bottom(&self) -> f32 {
        self.y + self.height
    }

    pub fn center(&self) -> Vec2 {
        Vec2::new(self.x + self.width * 0.5, self.y + self.height * 0.5)
    }

    pub fn intersects(&self, other: &Rect) -> bool {
        self.left() < other.right()
            && self.right() > other.left()
            && self.top() < other.bottom()
            && self.bottom() > other.top()
    }
}

/// Bounded playfield interior where the paddle, balls, bricks, and pickups move.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PlayfieldBounds {
    pub area: Rect,
}

impl PlayfieldBounds {
    /// Default playfield bounds within the canonical 1280x720 virtual 16:9 canvas.
    pub const fn default_virtual() -> Self {
        Self {
            area: Rect::new(168.0, 96.0, 944.0, 600.0),
        }
    }
}

impl Default for PlayfieldBounds {
    fn default() -> Self {
        Self::default_virtual()
    }
}

/// Result of a collision check against a wall, paddle, or brick.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CollisionHit {
    pub normal: Vec2,
    pub penetration: f32,
}
