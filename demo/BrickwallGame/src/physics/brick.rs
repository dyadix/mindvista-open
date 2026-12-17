//! Circle-vs-AABB brick collision detection and resolution.
//!
//! Kept decoupled from level/game types via [`BrickCollider`] so pure collision physics
//! can be unit-tested independently and composed inside sub-stepped ball simulation.

use crate::physics::ball::{
    BallAntiStuckState, BallPhysicsConfig, apply_vertical_loop_nudge, clamp_ball_speed,
    enforce_min_vertical_velocity, reflect_off_playfield_walls,
};
use crate::physics::{
    CollisionHit, PlayfieldBounds, PlayfieldCircleContact, Rect, Vec2, circle_vs_rect,
};

/// Tiny extra push-out margin applied after resolving a brick overlap so floating-point
/// rounding never leaves a resolved ball fractionally penetrating the same brick.
const BRICK_SEPARATION_EPSILON: f32 = 1e-4;
/// Penetration tie tolerance when choosing between multiple simultaneously overlapped bricks.
const PENETRATION_TIE_EPSILON: f32 = 1e-4;
/// Upper bound on brick collision resolution passes inside a single displacement substep.
pub const MAX_BRICK_RESOLUTIONS_PER_SUBSTEP: usize = 4;

/// Contract for an axis-aligned brick obstacle participating in ball collision resolution.
///
/// Using a trait keeps `crate::physics` decoupled from `crate::levels::Brick` while allowing
/// destructible bricks to update solidity immediately during sub-stepped simulation.
pub trait BrickCollider {
    /// Returns `true` if this brick currently blocks balls.
    fn is_solid(&self) -> bool;

    /// Returns the brick's axis-aligned bounding box in virtual playfield coordinates.
    fn collider_bounds(&self) -> Rect;

    /// Called immediately when a ball impacts this brick inside a substep.
    ///
    /// Implementations may decrement durability (potentially causing subsequent `is_solid()`
    /// checks in later substeps to return `false`) and return `true` when this hit destroyed
    /// the brick.
    fn on_ball_hit(&mut self) -> bool {
        false
    }
}

impl BrickCollider for Rect {
    fn is_solid(&self) -> bool {
        self.width.is_finite()
            && self.height.is_finite()
            && self.x.is_finite()
            && self.y.is_finite()
            && self.width > 0.0
            && self.height > 0.0
    }

    fn collider_bounds(&self) -> Rect {
        *self
    }
}

/// Record of a single resolved ball-vs-brick impact during a simulation step.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BrickCollisionEvent {
    /// Index of the hit brick in the slice passed to the physics stepper.
    pub brick_index: usize,
    /// Unit contact normal pointing from the brick toward the ball and overlap depth.
    pub hit: CollisionHit,
    /// Closest point on the brick's AABB surface where the ball made contact.
    pub contact_point: Vec2,
    /// `true` if this hit destroyed the brick (as reported by [`BrickCollider::on_ball_hit`]).
    pub destroyed: bool,
}

/// Full outcome of resolving a single approaching ball-vs-brick collision.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BrickResolution {
    pub position: Vec2,
    pub velocity: Vec2,
    pub event: BrickCollisionEvent,
    pub velocity_adjusted: bool,
}

/// Returns the closest point to `point` clamped to the interior/boundary of `rect`.
pub fn closest_point_on_rect(point: Vec2, rect: &Rect) -> Vec2 {
    Vec2::new(
        point.x.clamp(rect.left(), rect.right()),
        point.y.clamp(rect.top(), rect.bottom()),
    )
}

/// Reflects `velocity` away from a brick contact `normal`, enforcing speed clamping,
/// minimum vertical velocity ratio, and strict separation (`adjusted.dot(normal) >= 0.0`).
///
/// Returns `(resolved_velocity, was_vertical_adjusted)`.
pub fn reflect_velocity_off_brick(
    velocity: Vec2,
    normal: Vec2,
    config: &BallPhysicsConfig,
) -> (Vec2, bool) {
    let clamped = clamp_ball_speed(velocity, config);
    let unit_normal = normal.normalized();
    if unit_normal.length_squared() <= f32::EPSILON {
        return enforce_min_vertical_velocity(clamped, config);
    }

    let dot = clamped.dot(unit_normal);
    let reflected = if dot < 0.0 {
        clamped - unit_normal * (2.0 * dot)
    } else {
        clamped
    };

    let (mut adjusted, was_adjusted) = enforce_min_vertical_velocity(reflected, config);

    // Ensure anti-stuck vertical lifting never turns the ball back into the brick surface.
    if adjusted.dot(unit_normal) < 0.0 {
        if unit_normal.y.abs() > f32::EPSILON && adjusted.y * unit_normal.y < 0.0 {
            adjusted.y = -adjusted.y;
        }
        if adjusted.dot(unit_normal) < 0.0 {
            let rem_dot = adjusted.dot(unit_normal);
            adjusted = clamp_ball_speed(adjusted - unit_normal * (2.0 * rem_dot), config);
        }
    }

    (adjusted, was_adjusted)
}

#[derive(Debug, Clone, Copy)]
struct BrickCandidate {
    index: usize,
    bounds: Rect,
    hit: CollisionHit,
    approach_dot: f32,
}

fn find_primary_approaching_brick<B: BrickCollider>(
    position: Vec2,
    velocity: Vec2,
    radius: f32,
    bricks: &[B],
) -> Option<BrickCandidate> {
    let mut best: Option<BrickCandidate> = None;

    for (index, brick) in bricks.iter().enumerate() {
        if !brick.is_solid() {
            continue;
        }
        let bounds = brick.collider_bounds();
        let Some(hit) = circle_vs_rect(position, radius, &bounds) else {
            continue;
        };
        let approach_dot = velocity.dot(hit.normal);
        if approach_dot >= 0.0 {
            continue;
        }

        let candidate = BrickCandidate {
            index,
            bounds,
            hit,
            approach_dot,
        };

        let is_better = match best {
            None => true,
            Some(current) => {
                let pen_diff = candidate.hit.penetration - current.hit.penetration;
                if pen_diff > PENETRATION_TIE_EPSILON {
                    true
                } else if pen_diff < -PENETRATION_TIE_EPSILON {
                    false
                } else {
                    // On equal penetration (e.g. exact seam hit), prefer the more head-on normal.
                    candidate.approach_dot < current.approach_dot - 1e-4
                }
            }
        };

        if is_better {
            best = Some(candidate);
        }
    }

    best
}

/// Detects and resolves the primary approaching circle-vs-AABB collision against `bricks`.
///
/// Selection prioritizes the deepest penetration (breaking ties by most head-on approach)
/// so balls striking flat seams between adjacent bricks bounce cleanly off the face instead
/// of catching an internal ghost corner.
///
/// Immediately invokes [`BrickCollider::on_ball_hit`] on the impacted brick so subsequent
/// substeps observe updated durability/solidity.
pub fn resolve_ball_brick_collision<B: BrickCollider>(
    position: Vec2,
    velocity: Vec2,
    radius: f32,
    bricks: &mut [B],
    config: &BallPhysicsConfig,
) -> Option<BrickResolution> {
    if !position.is_finite() || !radius.is_finite() || radius <= 0.0 || bricks.is_empty() {
        return None;
    }

    let clamped_vel = clamp_ball_speed(velocity, config);
    let candidate = find_primary_approaching_brick(position, clamped_vel, radius, bricks)?;

    let contact_point = closest_point_on_rect(position, &candidate.bounds);
    let resolved_pos =
        position + candidate.hit.normal * (candidate.hit.penetration + BRICK_SEPARATION_EPSILON);
    let (resolved_vel, velocity_adjusted) =
        reflect_velocity_off_brick(clamped_vel, candidate.hit.normal, config);
    let destroyed = bricks[candidate.index].on_ball_hit();

    Some(BrickResolution {
        position: resolved_pos,
        velocity: resolved_vel,
        event: BrickCollisionEvent {
            brick_index: candidate.index,
            hit: candidate.hit,
            contact_point,
            destroyed,
        },
        velocity_adjusted,
    })
}

/// Pushes a ball cleanly out of any brick it still overlaps while already moving away
/// (`velocity.dot(normal) >= 0.0`), without reflecting velocity or damaging the brick.
///
/// This cleans up tiny residual overlaps on neighboring bricks after a mortar-seam bounce.
fn depenetrate_separating_bricks<B: BrickCollider>(
    position: &mut Vec2,
    velocity: Vec2,
    radius: f32,
    bricks: &[B],
) -> bool {
    let mut moved = false;
    for _ in 0..2 {
        let mut deepest: Option<CollisionHit> = None;
        for brick in bricks {
            if !brick.is_solid() {
                continue;
            }
            let bounds = brick.collider_bounds();
            let Some(hit) = circle_vs_rect(*position, radius, &bounds) else {
                continue;
            };
            if velocity.dot(hit.normal) < 0.0 {
                continue;
            }
            if deepest.is_none_or(|cur| hit.penetration > cur.penetration) {
                deepest = Some(hit);
            }
        }

        if let Some(hit) = deepest {
            *position = *position + hit.normal * (hit.penetration + BRICK_SEPARATION_EPSILON);
            moved = true;
        } else {
            break;
        }
    }
    moved
}

fn handle_brick_anti_stuck(
    position: Vec2,
    velocity: &mut Vec2,
    normal: Vec2,
    playfield: &PlayfieldBounds,
    anti_stuck: &mut BallAntiStuckState,
    config: &BallPhysicsConfig,
) -> bool {
    anti_stuck.on_brick_hit(*velocity, config);

    if config.max_consecutive_vertical_bounces > 0
        && anti_stuck.consecutive_vertical_bounces >= config.max_consecutive_vertical_bounces
    {
        let forced_x = if normal.x.abs() > 0.1 {
            Some(normal.x.signum())
        } else {
            None
        };
        let mut nudged = apply_vertical_loop_nudge(
            position, *velocity, playfield, anti_stuck, config, forced_x,
        );
        if nudged.dot(normal) < 0.0 {
            let dot = nudged.dot(normal);
            nudged = clamp_ball_speed(nudged - normal * (2.0 * dot), config);
        }
        *velocity = nudged;
        return true;
    }

    false
}

/// Summary of brick and secondary wall events produced within a single substep.
#[derive(Debug, Default)]
pub(crate) struct SubstepBrickOutcome {
    pub brick_hits: Vec<BrickCollisionEvent>,
    pub secondary_wall_contacts: Vec<PlayfieldCircleContact>,
    pub anti_stuck_triggered: bool,
}

/// Resolves up to [`MAX_BRICK_RESOLUTIONS_PER_SUBSTEP`] brick collisions within a single
/// displacement substep (handling flat seams, corners, and 90° L-shaped inner pockets),
/// while keeping the ball clamped inside the solid playfield walls.
#[allow(clippy::too_many_arguments)]
pub(crate) fn resolve_ball_bricks_substep<B: BrickCollider>(
    position: &mut Vec2,
    velocity: &mut Vec2,
    radius: f32,
    bricks: &mut [B],
    playfield: &PlayfieldBounds,
    anti_stuck: &mut BallAntiStuckState,
    config: &BallPhysicsConfig,
) -> SubstepBrickOutcome {
    let mut outcome = SubstepBrickOutcome::default();
    if bricks.is_empty() {
        return outcome;
    }

    for _ in 0..MAX_BRICK_RESOLUTIONS_PER_SUBSTEP {
        if let Some(res) =
            resolve_ball_brick_collision(*position, *velocity, radius, bricks, config)
        {
            *position = res.position;
            *velocity = res.velocity;

            if res.velocity_adjusted {
                outcome.anti_stuck_triggered = true;
                anti_stuck.total_nudges = anti_stuck.total_nudges.saturating_add(1);
            }
            if handle_brick_anti_stuck(
                *position,
                velocity,
                res.event.hit.normal,
                playfield,
                anti_stuck,
                config,
            ) {
                outcome.anti_stuck_triggered = true;
            }

            outcome.brick_hits.push(res.event);

            // Keep ball strictly inside solid playfield walls if brick separation pushed against a boundary.
            let (clamped_pos, reflected_vel, wall_contact, wall_adjusted) =
                reflect_off_playfield_walls(*position, *velocity, radius, playfield, config);
            if wall_contact.hit_any_wall() {
                *position = clamped_pos;
                *velocity = reflected_vel;
                outcome.secondary_wall_contacts.push(wall_contact);
                if wall_adjusted {
                    outcome.anti_stuck_triggered = true;
                    anti_stuck.total_nudges = anti_stuck.total_nudges.saturating_add(1);
                }
            }
        } else {
            if depenetrate_separating_bricks(position, *velocity, radius, bricks) {
                let post_contact = playfield.check_circle_bounds(*position, radius);
                *position = post_contact.clamped_position;
            }
            break;
        }
    }

    outcome
}
