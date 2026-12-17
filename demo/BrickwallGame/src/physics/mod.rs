//! Pure 2D physics primitives, playfield bounds, ball kinematics, and collision contracts.
//!
//! Kept independent of rendering and windowing APIs so simulation logic can be
//! unit-tested headlessly across Linux, Windows, and macOS.

pub mod ball;
pub mod brick;

pub use ball::{
    ANTI_STUCK_HORIZONTAL_NUDGE_RATIO, BallAntiStuckState, BallContactEvent, BallPhysicsConfig,
    BallStepEvents, DEFAULT_BALL_RADIUS, DEFAULT_BALL_SPEED, DEFAULT_SERVE_ANGLE_DEG,
    MAX_BALL_SPEED,
    MAX_BALL_SUBSTEPS, MAX_CONSECUTIVE_VERTICAL_BOUNCES, MAX_CONSECUTIVE_WALL_BOUNCES,
    MAX_PADDLE_BOUNCE_ANGLE_DEG, MAX_SERVE_ANGLE_DEG, MAX_SUBSTEP_RADIUS_FRACTION, MIN_BALL_SPEED,
    MIN_HORIZONTAL_SPEED_RATIO, MIN_SERVE_ANGLE_DEG, MIN_VERTICAL_SPEED_RATIO, clamp_ball_speed,
    compute_ball_substeps, compute_paddle_bounce_velocity, compute_serve_velocity,
    enforce_min_vertical_velocity, reflect_off_playfield_walls, resolve_ball_paddle_collision,
    step_ball, step_ball_with_bricks,
};
pub use brick::{
    BrickCollider, BrickCollisionEvent, BrickResolution, MAX_BRICK_RESOLUTIONS_PER_SUBSTEP,
    closest_point_on_rect, reflect_velocity_off_brick, resolve_ball_brick_collision,
};

use std::ops::{Add, Mul, Neg, Sub};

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

    pub fn is_finite(self) -> bool {
        self.x.is_finite() && self.y.is_finite()
    }

    pub fn length_squared(self) -> f32 {
        self.x * self.x + self.y * self.y
    }

    pub fn length(self) -> f32 {
        self.length_squared().sqrt()
    }

    pub fn dot(self, other: Self) -> f32 {
        self.x * other.x + self.y * other.y
    }

    pub fn normalized(self) -> Self {
        let len = self.length();
        if len.is_finite() && len > f32::EPSILON {
            Self::new(self.x / len, self.y / len)
        } else {
            Self::ZERO
        }
    }
}

impl Add for Vec2 {
    type Output = Self;

    fn add(self, rhs: Self) -> Self::Output {
        Self::new(self.x + rhs.x, self.y + rhs.y)
    }
}

impl Sub for Vec2 {
    type Output = Self;

    fn sub(self, rhs: Self) -> Self::Output {
        Self::new(self.x - rhs.x, self.y - rhs.y)
    }
}

impl Mul<f32> for Vec2 {
    type Output = Self;

    fn mul(self, rhs: f32) -> Self::Output {
        Self::new(self.x * rhs, self.y * rhs)
    }
}

impl Neg for Vec2 {
    type Output = Self;

    fn neg(self) -> Self::Output {
        Self::new(-self.x, -self.y)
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

/// Default thickness of the solid left, right, and top playfield walls in virtual units.
pub const DEFAULT_WALL_THICKNESS: f32 = 10.0;
/// Default depth of the open bottom miss zone below the playfield floor line in virtual units.
pub const DEFAULT_MISS_ZONE_DEPTH: f32 = 24.0;

/// Solid walls bounding the playfield interior on the left, right, and top sides.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlayfieldWall {
    Left,
    Right,
    Top,
}

impl PlayfieldWall {
    /// Unit normal pointing inward from this wall into the playable interior.
    pub const fn inward_normal(self) -> Vec2 {
        match self {
            Self::Left => Vec2::new(1.0, 0.0),
            Self::Right => Vec2::new(-1.0, 0.0),
            Self::Top => Vec2::new(0.0, 1.0),
        }
    }
}

/// Result of a collision check against a wall, paddle, or brick.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CollisionHit {
    pub normal: Vec2,
    pub penetration: f32,
}

/// Checks overlap between a circle (`center`, `radius`) and an axis-aligned rectangle `rect`.
///
/// Returns `Some(CollisionHit)` with a unit normal pointing from `rect` toward `center`
/// and positive penetration depth when strictly overlapping (tangent contact returns `None`).
pub fn circle_vs_rect(center: Vec2, radius: f32, rect: &Rect) -> Option<CollisionHit> {
    if !center.is_finite()
        || !radius.is_finite()
        || radius <= 0.0
        || !rect.x.is_finite()
        || !rect.y.is_finite()
        || !rect.width.is_finite()
        || !rect.height.is_finite()
        || rect.width <= 0.0
        || rect.height <= 0.0
    {
        return None;
    }

    let closest_x = center.x.clamp(rect.left(), rect.right());
    let closest_y = center.y.clamp(rect.top(), rect.bottom());
    let dx = center.x - closest_x;
    let dy = center.y - closest_y;
    let dist_sq = dx * dx + dy * dy;
    let r_sq = radius * radius;

    if dist_sq >= r_sq {
        return None;
    }

    if dist_sq > f32::EPSILON * f32::EPSILON {
        let dist = dist_sq.sqrt();
        Some(CollisionHit {
            normal: Vec2::new(dx / dist, dy / dist),
            penetration: radius - dist,
        })
    } else {
        // Circle center lies inside or on the boundary of the rectangle; push out along
        // the shallowest escape edge (preferring top when tied).
        let pen_top = (center.y - rect.top()).abs();
        let pen_bottom = (rect.bottom() - center.y).abs();
        let pen_left = (center.x - rect.left()).abs();
        let pen_right = (rect.right() - center.x).abs();

        let min_pen = pen_top.min(pen_bottom).min(pen_left).min(pen_right);
        let normal = if (min_pen - pen_top).abs() <= f32::EPSILON {
            Vec2::new(0.0, -1.0)
        } else if (min_pen - pen_bottom).abs() <= f32::EPSILON {
            Vec2::new(0.0, 1.0)
        } else if (min_pen - pen_left).abs() <= f32::EPSILON {
            Vec2::new(-1.0, 0.0)
        } else {
            Vec2::new(1.0, 0.0)
        };

        Some(CollisionHit {
            normal,
            penetration: min_pen + radius,
        })
    }
}

/// Outcome of checking a circular entity (such as a ball) against the bounded playfield
/// walls (left, right, top) and open bottom miss zone.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PlayfieldCircleContact {
    /// Center position clamped so the circle does not penetrate the left, right, or top walls.
    pub clamped_position: Vec2,
    /// Contact against the solid left wall, if any.
    pub hit_left: Option<CollisionHit>,
    /// Contact against the solid right wall, if any.
    pub hit_right: Option<CollisionHit>,
    /// Contact against the solid top wall, if any.
    pub hit_top: Option<CollisionHit>,
    /// `true` once the circle has dropped completely past the bottom miss line.
    pub entered_miss_zone: bool,
}

impl PlayfieldCircleContact {
    pub const fn hit_any_wall(&self) -> bool {
        self.hit_left.is_some() || self.hit_right.is_some() || self.hit_top.is_some()
    }

    pub const fn hit_horizontal_wall(&self) -> bool {
        self.hit_left.is_some() || self.hit_right.is_some()
    }

    pub const fn hit_top_wall(&self) -> bool {
        self.hit_top.is_some()
    }
}

/// Bounded playfield interior where the paddle, balls, bricks, and pickups move.
///
/// The left, right, and top edges are solid walls; the bottom edge opens into a miss zone.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PlayfieldBounds {
    pub area: Rect,
    pub wall_thickness: f32,
    pub miss_zone_depth: f32,
}

impl PlayfieldBounds {
    /// Default playfield bounds within the canonical 1280x720 virtual 16:9 canvas.
    pub const fn default_virtual() -> Self {
        Self::new(Rect::new(168.0, 96.0, 944.0, 600.0))
    }

    /// Creates playfield bounds for the given interior area with default wall thickness
    /// and bottom miss-zone depth.
    pub const fn new(area: Rect) -> Self {
        Self::with_walls(area, DEFAULT_WALL_THICKNESS, DEFAULT_MISS_ZONE_DEPTH)
    }

    /// Creates playfield bounds with explicit solid wall thickness and miss-zone depth.
    pub const fn with_walls(area: Rect, wall_thickness: f32, miss_zone_depth: f32) -> Self {
        Self {
            area,
            wall_thickness,
            miss_zone_depth,
        }
    }

    /// Inner X coordinate of the solid left wall.
    pub fn left(&self) -> f32 {
        self.area.left()
    }

    /// Inner X coordinate of the solid right wall.
    pub fn right(&self) -> f32 {
        self.area.right()
    }

    /// Inner Y coordinate of the solid top wall.
    pub fn top(&self) -> f32 {
        self.area.top()
    }

    /// Bottom edge of the playable interior where the open miss zone begins.
    pub fn bottom(&self) -> f32 {
        self.area.bottom()
    }

    /// Y threshold below which balls and pickups enter the bottom miss zone.
    pub fn miss_line_y(&self) -> f32 {
        self.area.bottom()
    }

    /// Geometry of the solid left wall bordering the playfield interior.
    pub fn left_wall(&self) -> Rect {
        let t = self.wall_thickness.max(0.0);
        Rect::new(self.left() - t, self.top() - t, t, self.area.height + t)
    }

    /// Geometry of the solid right wall bordering the playfield interior.
    pub fn right_wall(&self) -> Rect {
        let t = self.wall_thickness.max(0.0);
        Rect::new(self.right(), self.top() - t, t, self.area.height + t)
    }

    /// Geometry of the solid top wall bordering the playfield interior.
    pub fn top_wall(&self) -> Rect {
        let t = self.wall_thickness.max(0.0);
        Rect::new(self.left() - t, self.top() - t, self.area.width + t * 2.0, t)
    }

    /// Returns all three solid playfield walls (left, right, top) with their geometry.
    pub fn solid_walls(&self) -> [(PlayfieldWall, Rect); 3] {
        [
            (PlayfieldWall::Left, self.left_wall()),
            (PlayfieldWall::Right, self.right_wall()),
            (PlayfieldWall::Top, self.top_wall()),
        ]
    }

    /// Geometry of the open bottom miss zone below the playable interior.
    pub fn miss_zone(&self) -> Rect {
        Rect::new(
            self.left(),
            self.miss_line_y(),
            self.area.width,
            self.miss_zone_depth.max(0.0),
        )
    }

    /// Clamps the left X coordinate of an entity with the given `width` so it stays strictly
    /// within the left and right solid walls.
    pub fn clamp_horizontal_x(&self, x: f32, width: f32) -> f32 {
        let w = width.max(0.0);
        let min_x = self.left();
        let max_x = self.right() - w;

        if min_x > max_x {
            return self.area.center().x - w * 0.5;
        }
        if !x.is_finite() {
            return self.area.center().x - w * 0.5;
        }

        x.clamp(min_x, max_x)
    }

    /// Clamps a target center X coordinate for an entity of `width` so its left and right edges
    /// stay strictly inside the left and right solid walls.
    pub fn clamp_horizontal_center(&self, center_x: f32, width: f32) -> f32 {
        let w = width.max(0.0);
        self.clamp_horizontal_x(center_x - w * 0.5, w) + w * 0.5
    }

    /// Returns a copy of `rect` clamped horizontally inside the left and right solid walls.
    pub fn clamp_rect_horizontal(&self, rect: Rect) -> Rect {
        Rect::new(
            self.clamp_horizontal_x(rect.x, rect.width),
            rect.y,
            rect.width,
            rect.height,
        )
    }

    /// Returns `true` when a circle has completely dropped past the bottom miss line.
    pub fn is_circle_in_miss_zone(&self, center: Vec2, radius: f32) -> bool {
        center.y.is_finite() && center.y - radius.max(0.0) > self.miss_line_y()
    }

    /// Returns `true` when an axis-aligned rectangle has dropped completely past the bottom miss line.
    pub fn is_rect_in_miss_zone(&self, rect: &Rect) -> bool {
        rect.top().is_finite() && rect.top() > self.miss_line_y()
    }

    /// Checks a circle against the left, right, and top solid walls and the open bottom miss zone.
    ///
    /// Penetrations into the left, right, or top walls are resolved in `clamped_position` and
    /// reported via `CollisionHit`. The bottom edge is intentionally open: circles crossing
    /// `miss_line_y()` are not clamped upward and instead set `entered_miss_zone = true`.
    pub fn check_circle_bounds(&self, position: Vec2, radius: f32) -> PlayfieldCircleContact {
        let r = radius.max(0.0);
        let min_x = self.left() + r;
        let max_x = self.right() - r;
        let min_y = self.top() + r;

        let mut clamped = position;
        let mut hit_left = None;
        let mut hit_right = None;
        let mut hit_top = None;

        if min_x > max_x {
            clamped.x = self.area.center().x;
        } else if position.x < min_x {
            hit_left = Some(CollisionHit {
                normal: PlayfieldWall::Left.inward_normal(),
                penetration: min_x - position.x,
            });
            clamped.x = min_x;
        } else if position.x > max_x {
            hit_right = Some(CollisionHit {
                normal: PlayfieldWall::Right.inward_normal(),
                penetration: position.x - max_x,
            });
            clamped.x = max_x;
        }

        if position.y < min_y {
            hit_top = Some(CollisionHit {
                normal: PlayfieldWall::Top.inward_normal(),
                penetration: min_y - position.y,
            });
            clamped.y = min_y;
        }

        let entered_miss_zone = self.is_circle_in_miss_zone(clamped, r);

        PlayfieldCircleContact {
            clamped_position: clamped,
            hit_left,
            hit_right,
            hit_top,
            entered_miss_zone,
        }
    }
}

impl Default for PlayfieldBounds {
    fn default() -> Self {
        Self::default_virtual()
    }
}
