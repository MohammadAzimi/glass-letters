//! Short sampled cues driven by actual impact events.

use crate::game::{Impact, ImpactKind};
use exact_game::{
    audio::{self, Audio, Sample, Voices},
    math, World,
};

const BERRY_BANK: [&str; 3] = ["berry-1", "berry-2", "berry-3"];
const GLASS_BANK: [&str; 3] = ["glass-1", "glass-2", "glass-3"];
const MAX_PER_TICK: usize = 3;
const MAX_ACTIVE: usize = 6;

pub(crate) const ASSETS: &[&str] = &[
    "berry-1.sound",
    "berry-2.sound",
    "berry-3.sound",
    "glass-1.sound",
    "glass-2.sound",
    "glass-3.sound",
];

pub(crate) fn setup(world: &mut World) {
    world.sounds([
        (BERRY_BANK[0], Sample::new(ASSETS[0])),
        (BERRY_BANK[1], Sample::new(ASSETS[1])),
        (BERRY_BANK[2], Sample::new(ASSETS[2])),
        (GLASS_BANK[0], Sample::new(ASSETS[3])),
        (GLASS_BANK[1], Sample::new(ASSETS[4])),
        (GLASS_BANK[2], Sample::new(ASSETS[5])),
    ]);
}

/// Mix the strongest audible contacts, keeping the simulation's tick voice budget.
/// `pan_at` maps a contact's world position to a screen-relative stereo balance.
pub(crate) fn tick(
    world: &mut World,
    impacts: Vec<Impact>,
    muted: bool,
    pan_at: impl Fn([f32; 3]) -> f32,
) {
    world.resource_mut::<Audio>().master = if muted { 0.0 } else { 1.0 };
    if muted {
        let playing: Vec<_> = world
            .resource::<Voices>()
            .voices
            .iter()
            .map(|voice| voice.id)
            .collect();
        for id in playing {
            audio::stop(world, id);
        }
        audio::step(world);
        return;
    }

    let boundary = world.tick().saturating_add(1);
    let (active, next_id) = {
        let voices = world.resource::<Voices>();
        let active = voices.voices.iter().filter(|v| v.ends > boundary).count();
        (active, voices.next_id)
    };
    let budget = MAX_ACTIVE.saturating_sub(active).min(MAX_PER_TICK);
    let mut audible: Vec<_> = impacts
        .into_iter()
        .filter_map(|impact| contact_gain(&impact).map(|gain| (impact, gain)))
        .collect();
    audible.sort_by(|(_, a), (_, b)| b.total_cmp(a));

    for (index, (impact, gain)) in audible.into_iter().take(budget).enumerate() {
        let bank = match impact.kind {
            ImpactKind::Berry => &BERRY_BANK,
            ImpactKind::Glass => &GLASS_BANK,
        };
        let slot = (next_id.wrapping_add(index as u64) % bank.len() as u64) as usize;
        world
            .play(bank[slot])
            .ui()
            .gain(gain)
            .pan(pan_at(impact.point).clamp(-0.8, 0.8))
            .start();
    }
    audio::step(world);
}

fn contact_gain(impact: &Impact) -> Option<f32> {
    let quiet_speed = match impact.kind {
        ImpactKind::Berry => 0.40,
        ImpactKind::Glass => 0.50,
    };
    if !impact.speed.is_finite() || impact.speed < quiet_speed {
        return None;
    }
    let strength = ((impact.speed - quiet_speed) / (5.0 - quiet_speed)).clamp(0.0, 1.0);
    // Even six aligned samples leave headroom on either channel.
    Some(0.07 + 0.18 * math::sqrt(strength))
}
