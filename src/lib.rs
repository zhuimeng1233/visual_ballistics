//! Visual Ballistics — Horizon client mod for vanilla Bow & Crossbow trajectory & impact prediction.
#![deny(unsafe_code)]

pub mod ballistics;
pub mod render;

use crate::ballistics::{
    ARROW_ENTITY_MARGIN, BallisticWorld, EntityHitInfo, MAX_SIMULATION_TICKS, WeaponParams,
    simulate,
};
use crate::render::{HudSnapshot, draw_hud, draw_world};
use mod_api::{
    self, ClientHost, ClientTickPostEvent, ClipBlock, ClipFluid, ComponentId, EntityRef, FluidKey,
    Hand, Hooks, Identifier, ItemResource, ItemStack, KeyConflictContext, KeyRegistration,
    LevelRef, Registrar, RegistrationContext, RenderGuiPostEvent, SettingSpec,
    SubmitCustomGeometryEvent, Tag, Text,
};
use std::sync::Mutex;

pub const MOD_ID: &str = "visual_ballistics";
const KEY_TOGGLE: &str = "toggle";

const SETTING_ENABLED: &str = "enabled";
const SETTING_SHOW_ARC: &str = "show_arc";
const SETTING_SHOW_MARKER: &str = "show_marker";
const SETTING_SHOW_HUD: &str = "show_hud";

static LAST_HUD: Mutex<Option<HudSnapshot>> = Mutex::new(None);

pub fn settings() -> [SettingSpec; 4] {
    [
        SettingSpec::toggle(SETTING_ENABLED, "visual_ballistics.setting.enabled", true)
            .tooltip("visual_ballistics.setting.enabled.tooltip"),
        SettingSpec::toggle(SETTING_SHOW_ARC, "visual_ballistics.setting.show_arc", true)
            .tooltip("visual_ballistics.setting.show_arc.tooltip"),
        SettingSpec::toggle(
            SETTING_SHOW_MARKER,
            "visual_ballistics.setting.show_marker",
            true,
        )
        .tooltip("visual_ballistics.setting.show_marker.tooltip"),
        SettingSpec::toggle(SETTING_SHOW_HUD, "visual_ballistics.setting.show_hud", true)
            .tooltip("visual_ballistics.setting.show_hud.tooltip"),
    ]
}

struct HorizonWorldAdapter<'a> {
    host: &'a dyn ClientHost,
    level: LevelRef,
    player_entity: EntityRef,
    water_key: Option<FluidKey>,
    flowing_water_key: Option<FluidKey>,
}

impl BallisticWorld for HorizonWorldAdapter<'_> {
    fn clip_block(&self, from: [f64; 3], to: [f64; 3]) -> Option<[f64; 3]> {
        let hit = self
            .level
            .clip(self.host, from, to, ClipBlock::Collider, ClipFluid::None)?;
        if hit.miss { None } else { Some(hit.location) }
    }

    fn ray_trace_entity(&self, from: [f64; 3], to: [f64; 3]) -> Option<EntityHitInfo> {
        let hits = self.level.ray_trace_entities(
            self.host,
            from,
            to,
            ARROW_ENTITY_MARGIN,
            Some(self.player_entity),
        )?;
        let hit = hits.into_iter().find(|h| {
            h.entity != self.player_entity
                && h.entity.is_alive(self.host).unwrap_or(true)
                && !h.entity.spectator(self.host).unwrap_or(false)
        })?;

        let target_name = hit
            .entity
            .name(self.host)
            .unwrap_or_else(|| "Entity".to_owned());

        let is_headshot = match (
            hit.entity.position(self.host),
            hit.entity.eye_height(self.host),
        ) {
            (Some(pos), Some(eye_h)) => hit.location[1] >= pos[1] + eye_h - 0.28,
            _ => false,
        };

        Some(EntityHitInfo {
            location: hit.location,
            target_name,
            is_headshot,
        })
    }

    fn is_water(&self, block_pos: [i32; 3]) -> bool {
        let Some(state) = self.level.fluid_state(self.host, block_pos) else {
            return false;
        };
        if state.is_empty() {
            return false;
        }
        Some(state.fluid) == self.water_key || Some(state.fluid) == self.flowing_water_key
    }
}

fn resolve_active_weapon(host: &dyn ClientHost) -> Option<WeaponParams> {
    let bow_key = Identifier::parse("minecraft:bow")
        .ok()
        .and_then(|id| host.item_key(&id));
    let crossbow_key = Identifier::parse("minecraft:crossbow")
        .ok()
        .and_then(|id| host.item_key(&id));

    // 1. Drawing vanilla Bow (client-side read: `living.item_use_remaining` is server-only in Horizon)
    if let Some(item_use) = host.local_item_use()
        && let Some(stack) = host
            .local_item_in_use()
            .or_else(|| host.local_held_stack(item_use.hand))
        && Some(stack.item()) == bow_key
    {
        return WeaponParams::bow(item_use.ticks_used);
    }

    // 2. Holding a charged vanilla Crossbow in main hand or offhand
    for hand in [Hand::Main, Hand::Off] {
        if let Some(stack) = host.local_held_stack(hand)
            && Some(stack.item()) == crossbow_key
            && let Some(is_firework) = inspect_charged_crossbow(host, &stack)
        {
            return Some(if is_firework {
                WeaponParams::crossbow_firework()
            } else {
                WeaponParams::crossbow_arrow()
            });
        }
    }

    None
}

/// Returns `Some(true)` if charged with a firework rocket, `Some(false)` if charged with an arrow,
/// or `None` if the crossbow is not currently charged.
fn inspect_charged_crossbow(host: &dyn ClientHost, stack: &ItemStack) -> Option<bool> {
    let component = ComponentId::new("minecraft:charged_projectiles")?;
    let tag = ItemResource::of(stack).value(host, &component)?;
    let Tag::List(entries) = tag else {
        return None;
    };
    if entries.is_empty() {
        return None;
    }
    let is_firework = entries.iter().any(|entry| match entry {
        Tag::Compound(map) => map.iter().any(|(k, v)| {
            k.to_string_lossy() == "id"
                && matches!(v, Tag::String(s) if s.to_string_lossy() == "minecraft:firework_rocket")
        }),
        _ => false,
    });
    Some(is_firework)
}

fn lerp(a: f64, b: f64, t: f64) -> f64 {
    a + (b - a) * t
}

fn lerp_angle(a: f32, b: f32, t: f32) -> f32 {
    let mut diff = (b - a) % 360.0;
    if diff > 180.0 {
        diff -= 360.0;
    } else if diff < -180.0 {
        diff += 360.0;
    }
    a + diff * t
}

fn set_hud_snapshot(snapshot: Option<HudSnapshot>) {
    if let Ok(mut guard) = LAST_HUD.lock() {
        *guard = snapshot;
    }
}

#[derive(Default)]
struct VisualBallistics;

#[mod_api::horizon_mod]
impl Hooks for VisualBallistics {
    fn register(&self, r: &mut dyn Registrar, _: &RegistrationContext) {
        for setting in settings() {
            let _ = r.register_setting(setting);
        }
        let _ = r.register_key_mapping(
            KeyRegistration::new(KEY_TOGGLE, "key.keyboard.v")
                .label("visual_ballistics.key.toggle")
                .category("visual_ballistics.key.category")
                .context(KeyConflictContext::InGame),
        );
    }

    fn client_tick_post(&self, host: &mut dyn ClientHost, _: &mut ClientTickPostEvent) {
        if !host.on(MOD_ID) {
            return;
        }
        if host.consume_click(MOD_ID, KEY_TOGGLE) {
            let next = !host.setting_bool(SETTING_ENABLED).unwrap_or(true);
            host.set_setting(MOD_ID, SETTING_ENABLED, if next { "true" } else { "false" });
            if !next {
                set_hud_snapshot(None);
            }
            let key = if next {
                "visual_ballistics.msg.enabled"
            } else {
                "visual_ballistics.msg.disabled"
            };
            let _ = host.chat_line(Text::translate(key, Vec::new()));
        }
    }

    fn submit_custom_geometry(
        &self,
        host: &dyn ClientHost,
        event: &mut SubmitCustomGeometryEvent<'_>,
    ) {
        if !host.on(MOD_ID) || !host.setting_bool(SETTING_ENABLED).unwrap_or(true) {
            set_hud_snapshot(None);
            return;
        }

        let Some(player) = host.local_player() else {
            set_hud_snapshot(None);
            return;
        };
        let player_entity = player.entity();
        let Some(level) = player_entity.level(host) else {
            set_hud_snapshot(None);
            return;
        };
        let Some(params) = resolve_active_weapon(host) else {
            set_hud_snapshot(None);
            return;
        };

        let pt = event.view.partial_tick;
        let pt64 = f64::from(pt);

        let Some(pos) = player_entity.position(host) else {
            set_hud_snapshot(None);
            return;
        };
        let prev_pos = player_entity.previous_position(host).unwrap_or(pos);
        let eye_h = player_entity.eye_height(host).unwrap_or(1.62);
        let eye_pos = [
            lerp(prev_pos[0], pos[0], pt64),
            lerp(prev_pos[1], pos[1], pt64) + eye_h,
            lerp(prev_pos[2], pos[2], pt64),
        ];

        let Some([yaw, pitch]) = player_entity.rotation(host) else {
            set_hud_snapshot(None);
            return;
        };
        let [prev_yaw, prev_pitch] = player_entity
            .previous_rotation(host)
            .unwrap_or([yaw, pitch]);
        let interp_yaw = lerp_angle(prev_yaw, yaw, pt);
        let interp_pitch = lerp_angle(prev_pitch, pitch, pt);

        let velocity = player_entity.velocity(host).unwrap_or([0.0; 3]);
        let on_ground = player_entity.on_ground(host).unwrap_or(true);

        let adapter = HorizonWorldAdapter {
            host,
            level,
            player_entity,
            water_key: host.fluid_key("minecraft:water"),
            flowing_water_key: host.fluid_key("minecraft:flowing_water"),
        };
        let result = simulate(
            &adapter,
            eye_pos,
            interp_yaw,
            interp_pitch,
            velocity,
            on_ground,
            params,
            MAX_SIMULATION_TICKS,
        );

        let show_arc = host.setting_bool(SETTING_SHOW_ARC).unwrap_or(true);
        let show_marker = host.setting_bool(SETTING_SHOW_MARKER).unwrap_or(true);
        draw_world(event.draw, event.view.camera, &result, show_arc, show_marker);

        set_hud_snapshot(Some(HudSnapshot::from_result(&result)));
    }

    fn render_gui_post(&self, host: &dyn ClientHost, event: &mut RenderGuiPostEvent<'_>) {
        if !host.on(MOD_ID)
            || !host.setting_bool(SETTING_ENABLED).unwrap_or(true)
            || !host.setting_bool(SETTING_SHOW_HUD).unwrap_or(true)
        {
            return;
        }
        let snapshot = LAST_HUD.lock().ok().and_then(|g| g.clone());
        let Some(snapshot) = snapshot else {
            return;
        };

        let hit_prefix = host
            .text_string(&Text::translate(
                "visual_ballistics.hud.hit_prefix",
                Vec::new(),
            ))
            .unwrap_or_else(|_| "HIT: ".to_owned());

        draw_hud(&mut *event.draw, &snapshot, &hit_prefix);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_specs_are_valid() {
        for spec in settings() {
            assert_eq!(spec.check(), Ok(()), "invalid setting: {}", spec.key);
        }
    }
}
