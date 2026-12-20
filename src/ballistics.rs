//! Pure vanilla Bow & Crossbow ballistic physics simulation (no Horizon engine coupling).

/// Vanilla `BowItem.MAX_DRAW_DURATION` (72,000 ticks).
pub const BOW_MAX_USE_DURATION: i32 = 72_000;
/// Maximum ticks simulated per frame (160 ticks = 8.0 seconds of arrow flight).
pub const MAX_SIMULATION_TICKS: usize = 160;
/// Vanilla `AbstractArrow` entity raycast inflation margin.
pub const ARROW_ENTITY_MARGIN: f64 = 0.3;

/// Initial launch physics for the active bow or crossbow.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WeaponParams {
    pub speed: f64,
    pub gravity: f64,
    pub air_drag: f64,
    pub water_drag: f64,
    pub inherit_player_velocity: bool,
}

impl WeaponParams {
    /// Vanilla `BowItem.getPowerForTime(charge)` multiplied by `3.0`.
    pub fn bow(use_ticks: i32) -> Option<Self> {
        let power = bow_power_for_time(use_ticks);
        if power < 0.1 {
            return None;
        }
        Some(Self {
            speed: f64::from(power) * 3.0,
            gravity: 0.05,
            air_drag: 0.99,
            water_drag: 0.60,
            inherit_player_velocity: true,
        })
    }

    /// Vanilla charged `CrossbowItem` firing a standard arrow (`3.15` blocks/tick).
    pub fn crossbow_arrow() -> Self {
        Self {
            speed: 3.15,
            gravity: 0.05,
            air_drag: 0.99,
            water_drag: 0.60,
            inherit_player_velocity: true,
        }
    }

    /// Vanilla charged `CrossbowItem` firing a firework rocket (`1.6` blocks/tick, no gravity).
    pub fn crossbow_firework() -> Self {
        Self {
            speed: 1.6,
            gravity: 0.0,
            air_drag: 1.0,
            water_drag: 1.0,
            inherit_player_velocity: false,
        }
    }
}

/// Exact vanilla `BowItem.getPowerForTime`.
pub fn bow_power_for_time(charge_ticks: i32) -> f32 {
    let f = charge_ticks.max(0) as f32 / 20.0;
    ((f * f + f * 2.0) / 3.0).min(1.0)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HitKind {
    None,
    Block,
    Entity,
}

/// Entity collision returned by [`BallisticWorld::ray_trace_entity`].
#[derive(Clone, Debug, PartialEq)]
pub struct EntityHitInfo {
    pub location: [f64; 3],
    pub target_name: String,
    pub is_headshot: bool,
}

/// World collision queries needed by the simulator; abstracted for unit testing.
pub trait BallisticWorld {
    fn clip_block(&self, from: [f64; 3], to: [f64; 3]) -> Option<[f64; 3]>;
    fn ray_trace_entity(&self, from: [f64; 3], to: [f64; 3]) -> Option<EntityHitInfo>;
    fn is_water(&self, block_pos: [i32; 3]) -> bool;
}

/// Output of one frame's ballistic simulation.
#[derive(Clone, Debug)]
pub struct BallisticResult {
    pub points: Vec<[f64; 3]>,
    pub impact_pos: [f64; 3],
    pub distance: f64,
    pub flight_seconds: f32,
    pub hit_kind: HitKind,
    pub hit_entity_name: Option<String>,
    pub is_headshot: bool,
}

/// Simulates a single arrow/rocket flight tick-by-tick from the player's eye position and rotation.
pub fn simulate<W: BallisticWorld>(
    world: &W,
    eye_pos: [f64; 3],
    yaw_deg: f32,
    pitch_deg: f32,
    player_vel: [f64; 3],
    on_ground: bool,
    params: WeaponParams,
    max_ticks: usize,
) -> BallisticResult {
    // Exact vanilla AbstractArrow spawn offset: eyeY - 0.1
    let mut pos = [eye_pos[0], eye_pos[1] - 0.10000000149011612, eye_pos[2]];

    let yaw_rad = f64::from(yaw_deg).to_radians();
    let pitch_rad = f64::from(pitch_deg).to_radians();
    let cos_pitch = pitch_rad.cos();

    let dir = [
        -yaw_rad.sin() * cos_pitch,
        -pitch_rad.sin(),
        yaw_rad.cos() * cos_pitch,
    ];
    let dir_len = (dir[0] * dir[0] + dir[1] * dir[1] + dir[2] * dir[2]).sqrt().max(1e-9);
    let mut vel = [
        dir[0] / dir_len * params.speed,
        dir[1] / dir_len * params.speed,
        dir[2] / dir_len * params.speed,
    ];

    if params.inherit_player_velocity {
        vel[0] += player_vel[0];
        if !on_ground {
            vel[1] += player_vel[1];
        }
        vel[2] += player_vel[2];
    }

    let mut points = Vec::with_capacity(max_ticks.min(MAX_SIMULATION_TICKS) + 1);
    points.push(pos);

    let mut impact_pos = pos;
    let mut hit_kind = HitKind::None;
    let mut hit_entity_name = None;
    let mut is_headshot = false;
    let mut hit_tick = max_ticks;

    for tick in 1..=max_ticks {
        let next_pos = [pos[0] + vel[0], pos[1] + vel[1], pos[2] + vel[2]];
        let block_hit = world.clip_block(pos, next_pos);
        let search_end = block_hit.unwrap_or(next_pos);

        if let Some(entity_hit) = world.ray_trace_entity(pos, search_end) {
            impact_pos = entity_hit.location;
            hit_kind = HitKind::Entity;
            hit_entity_name = Some(entity_hit.target_name);
            is_headshot = entity_hit.is_headshot;
            hit_tick = tick;
            points.push(impact_pos);
            break;
        }

        if let Some(hit) = block_hit {
            impact_pos = hit;
            hit_kind = HitKind::Block;
            hit_tick = tick;
            points.push(impact_pos);
            break;
        }

        pos = next_pos;
        impact_pos = pos;
        points.push(pos);

        let block_pos = [
            pos[0].floor() as i32,
            pos[1].floor() as i32,
            pos[2].floor() as i32,
        ];
        let drag = if world.is_water(block_pos) {
            params.water_drag
        } else {
            params.air_drag
        };
        vel[0] *= drag;
        vel[1] = vel[1] * drag - params.gravity;
        vel[2] *= drag;
    }

    let dx = impact_pos[0] - eye_pos[0];
    let dy = impact_pos[1] - eye_pos[1];
    let dz = impact_pos[2] - eye_pos[2];
    let distance = (dx * dx + dy * dy + dz * dz).sqrt();
    let flight_seconds = hit_tick as f32 / 20.0;

    BallisticResult {
        points,
        impact_pos,
        distance,
        flight_seconds,
        hit_kind,
        hit_entity_name,
        is_headshot,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct FlatGroundWorld {
        ground_y: f64,
    }

    impl BallisticWorld for FlatGroundWorld {
        fn clip_block(&self, from: [f64; 3], to: [f64; 3]) -> Option<[f64; 3]> {
            if from[1] >= self.ground_y && to[1] <= self.ground_y {
                let denom = from[1] - to[1];
                let t = if denom.abs() > 1e-9 {
                    ((from[1] - self.ground_y) / denom).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                return Some([
                    from[0] + (to[0] - from[0]) * t,
                    self.ground_y,
                    from[2] + (to[2] - from[2]) * t,
                ]);
            }
            None
        }

        fn ray_trace_entity(&self, _from: [f64; 3], _to: [f64; 3]) -> Option<EntityHitInfo> {
            None
        }

        fn is_water(&self, _block_pos: [i32; 3]) -> bool {
            false
        }
    }

    #[test]
    fn bow_power_curve_matches_vanilla() {
        assert_eq!(bow_power_for_time(0), 0.0);
        assert!(WeaponParams::bow(1).is_none());
        let full = bow_power_for_time(20);
        assert!((full - 1.0).abs() < 1e-6);
        assert_eq!(bow_power_for_time(40), 1.0);
    }

    #[test]
    fn full_bow_horizontal_shot_hits_flat_ground_around_24_blocks() {
        let world = FlatGroundWorld { ground_y: 64.0 };
        let params = WeaponParams::bow(20).unwrap();
        // Player standing at y=64, eye at 65.62, facing +Z (yaw=0, pitch=0)
        let res = simulate(&world, [0.0, 65.62, 0.0], 0.0, 0.0, [0.0; 3], true, params, 160);
        assert_eq!(res.hit_kind, HitKind::Block);
        assert!((res.impact_pos[1] - 64.0).abs() < 1e-6);
        assert!(res.distance > 20.0 && res.distance < 27.0, "dist={}", res.distance);
    }

    #[test]
    fn crossbow_arrow_reaches_farther_than_bow() {
        let world = FlatGroundWorld { ground_y: 64.0 };
        let bow = simulate(
            &world,
            [0.0, 65.62, 0.0],
            0.0,
            -20.0,
            [0.0; 3],
            true,
            WeaponParams::bow(20).unwrap(),
            160,
        );
        let crossbow = simulate(
            &world,
            [0.0, 65.62, 0.0],
            0.0,
            -20.0,
            [0.0; 3],
            true,
            WeaponParams::crossbow_arrow(),
            160,
        );
        assert!(crossbow.distance > bow.distance);
    }

    #[test]
    fn firework_flies_straight_without_drop() {
        let world = FlatGroundWorld { ground_y: 0.0 };
        let res = simulate(
            &world,
            [0.0, 65.62, 0.0],
            0.0,
            0.0,
            [0.0; 3],
            true,
            WeaponParams::crossbow_firework(),
            20,
        );
        assert_eq!(res.hit_kind, HitKind::None);
        assert!((res.impact_pos[1] - (65.62 - 0.1)).abs() < 1e-6);
        assert!((res.impact_pos[2] - 32.0).abs() < 1e-4);
    }
}
