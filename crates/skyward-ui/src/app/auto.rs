//! The automatic brightness: the panel keeps the light of the room it
//! stands in by itself, from the light sensor where the kernel answers
//! for one, and from what the phone can otherwise tell of the room — the
//! charger lighting the desk, the hour of the night, the heat of the
//! battery, and how long the page has stood untouched. What it reads it
//! reads once in a while, not at every panel.

use crate::app::App;
use jiff::tz::TimeZone;
use skyward_info::light_now;

/// What the room the phone stands in is like, as far as the phone tells.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AutoLight {
    /// When the room was last read, in the clock the pages keep.
    at: u64,
    /// The light a sensor of the room answers with, in lux; none where
    /// the kernel answers for no sensor, as on the phones whose sensor
    /// the firmware of another processor keeps.
    lux: Option<f32>,
    /// The charger or a computer powers the phone.
    plugged: bool,
    /// The battery stands hot, past 42 °C.
    hot: bool,
    /// The hour the clock keeps stands between ten at night and seven in
    /// the morning.
    night: bool,
    /// The page has stood untouched long enough to settle to a low light,
    /// for a recovery left standing on a table: dimmer than any room, so
    /// the panel neither lights the room nor drains the battery.
    settled: bool,
}

/// The room is read again this often, in ms: slowly, for the room hardly
/// moves while the recovery stands.
const EVERY_MS: u64 = 5_000;

/// The light the panel stands at on a battery, as a share of the level
/// the slider sets: the phone runs on its own store, so it holds back.
const BATTERY_SHARE: f32 = 0.75;
/// The light it stands at over night, past ten and before seven: the
/// room is dark, and the eyes are.
const NIGHT_SHARE: f32 = 0.6;
/// The light it holds to while the battery stands hot.
const HOT_SHARE: f32 = 0.8;
/// The light it settles to with nothing touched for [`SETTLE_MS`]: the
/// page stands as it was left, and the panel quiets.
const SETTLED_SHARE: f32 = 0.4;
/// Nothing touched for this long, in ms, settles the panel.
const SETTLE_MS: u64 = 30_000;
/// What the panel stands at, at the darkest and the brightest a room
/// makes of the level the slider sets.
const FLOOR: f32 = 0.3;
const CEILING: f32 = 1.15;
/// A light past this many lux is the sun through a window, and the panel
/// stands at its full share.
const SUNNY_LUX: f32 = 800.0;

impl Default for AutoLight {
    fn default() -> Self {
        AutoLight { at: 0, lux: None, plugged: false, hot: false, night: false, settled: false }
    }
}

impl AutoLight {
    /// The room is read, where it was last read longer than [`EVERY_MS`]
    /// ago: the sensor's light, and where none answers, the charger, the
    /// heat of the battery and the hour by the zone the clock keeps.
    pub fn read(&mut self, now: u64, zone: &TimeZone, unix: i64) {
        if now.saturating_sub(self.at) < EVERY_MS {
            return;
        }
        self.at = now;
        self.lux = light_now().ok().flatten();
        if self.lux.is_none() {
            if let Ok(Some(battery)) = skyward_info::battery_now() {
                self.plugged = battery.plugged;
                self.hot = battery.temp.is_some_and(|t| t > 420);
            }
        }
        // The hour by the zone the clock keeps; none known, the day is
        // kept.
        self.night = unix > 0
            && jiff::Timestamp::from_second(unix)
                .map(|at| {
                    let hour = (unix + zone.to_offset(at).seconds() as i64).rem_euclid(86_400) / 3_600;
                    hour >= 22 || hour < 7
                })
                .unwrap_or(false);
    }

    /// The page has stood untouched since `active`, the moment it was last
    /// touched, in the clock the pages keep.
    pub fn settle(&mut self, now: u64, active: Option<u64>) {
        self.settled = active.is_some_and(|a| now.saturating_sub(a) >= SETTLE_MS);
    }

    /// The share of the level the slider sets the panel stands at, from
    /// what the room was read to be: the sensor's light where one
    /// answers, and the charger, the hour, the heat and the still page
    /// where none does.
    pub fn share(&self) -> f32 {
        if let Some(lux) = self.lux {
            // The sensor's counts step with the light of the room on a
            // scale of decades: a tenth of the sun lights half again, and
            // the sun itself, the whole of it.
            let decades = (lux.max(1.0) / SUNNY_LUX).log10();
            return (1.0 + decades * 0.5).clamp(FLOOR, CEILING);
        }
        let mut share = if self.plugged { 1.0 } else { BATTERY_SHARE };
        if self.hot {
            share *= HOT_SHARE;
        }
        if self.night {
            share *= NIGHT_SHARE;
        }
        if self.settled {
            share *= SETTLED_SHARE;
        }
        share.clamp(BATTERY_SHARE * NIGHT_SHARE * SETTLED_SHARE, CEILING)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::testing::*;

    /// The zone the pages start with, and a Unix noon there.
    fn zone() -> TimeZone {
        crate::fmt::rules(crate::app::listed("Asia/Shanghai").unwrap()).clone()
    }
    /// 2023-11-14 04:00 UTC, 12:00 in Shanghai.
    fn noon() -> i64 {
        1_699_934_400
    }

    #[test]
    fn the_room_is_read_slowly_and_kept_while_it_stands() {
        let mut room = AutoLight::default();
        // A first read at the very start waits, the clock not having run
        // yet; it is read at the first wait past it.
        room.read(0, &zone(), noon());
        assert_eq!(room.at, 0, "the start does not count as a wait past it");
        room.read(EVERY_MS, &zone(), noon());
        assert_eq!(room.at, EVERY_MS, "the room was read");
        // A read soon after keeps what was read.
        room.night = true;
        room.read(EVERY_MS - 1, &zone(), noon());
        assert!(room.night, "the room was not read again yet");
        assert_eq!(room.at, EVERY_MS);
    }

    #[test]
    fn a_sensor_of_the_room_sets_the_share_by_its_light() {
        let room = AutoLight { at: 0, lux: Some(SUNNY_LUX), plugged: false, hot: false, night: false, settled: false };
        assert_eq!(room.share(), 1.0, "the sun asks the whole of the level set");
        let room = AutoLight { at: 0, lux: Some(SUNNY_LUX / 10.0), plugged: false, hot: false, night: false, settled: false };
        assert_eq!(room.share(), 1.0 - 0.5, "a tenth of the sun, half again down");
        let room = AutoLight { at: 0, lux: Some(1.0), plugged: false, hot: false, night: false, settled: false };
        assert_eq!(room.share(), FLOOR, "the dark of night is the floor");
        let room = AutoLight { at: 0, lux: Some(SUNNY_LUX * 100.0), plugged: false, hot: false, night: false, settled: false };
        assert_eq!(room.share(), CEILING, "brighter than the sun the panel stands no higher");
        // A sensor of the room outranks what the phone otherwise tells, the
        // still page and the night as much as the battery.
        let room = AutoLight { at: 0, lux: Some(SUNNY_LUX), plugged: false, hot: true, night: true, settled: true };
        assert_eq!(room.share(), 1.0, "the sensor's light is read alone");
    }

    #[test]
    fn without_a_sensor_the_charger_the_night_the_heat_and_the_still_page_dim_the_panel() {
        let day = AutoLight { at: 0, lux: None, plugged: true, hot: false, night: false, settled: false };
        assert_eq!(day.share(), 1.0, "the charger lights the room");
        let saved = AutoLight { at: 0, lux: None, plugged: false, hot: false, night: false, settled: false };
        assert_eq!(saved.share(), BATTERY_SHARE, "the battery holds back");
        let hot = AutoLight { at: 0, lux: None, plugged: false, hot: true, night: false, settled: false };
        assert_eq!(hot.share(), BATTERY_SHARE * HOT_SHARE, "a hot battery holds back further");
        let night = AutoLight { at: 0, lux: None, plugged: false, hot: false, night: true, settled: false };
        assert_eq!(night.share(), BATTERY_SHARE * NIGHT_SHARE, "the night holds back further still");
        let still = AutoLight { at: 0, lux: None, plugged: true, hot: false, night: false, settled: true };
        assert_eq!(still.share(), SETTLED_SHARE, "a still page quiets the panel even on the charger");
    }

    #[test]
    fn a_still_page_settles_and_a_touch_lifts_it() {
        let mut room = AutoLight::default();
        // Touched a moment ago: not yet.
        room.settle(1_000, Some(900));
        assert!(!room.settled);
        // Untouched for the settle time: it quiets.
        room.settle(SETTLE_MS + 100, Some(100));
        assert!(room.settled);
        // A touch lifts it at once.
        room.settle(SETTLE_MS + 200, Some(SETTLE_MS + 100));
        assert!(!room.settled);
        // A display never touched is not settled either.
        room.settle(SETTLE_MS * 2, None);
        assert!(!room.settled);
    }

    #[test]
    fn the_hour_the_clock_keeps_says_the_night() {
        let mut room = AutoLight::default();
        // Noon: no night.
        room.read(0, &zone(), noon());
        assert!(!room.night);
        // 2023-11-14 15:00 UTC, 23:00 in Shanghai: the night.
        room.read(EVERY_MS, &zone(), noon() + 39_600);
        assert!(room.night, "past ten at night, the room is the night's");
        // 2023-11-14 20:00 UTC, 04:00 the next morning in Shanghai: the
        // night still.
        room.read(EVERY_MS * 2, &zone(), noon() + 57_600);
        assert!(room.night, "before seven in the morning, the room is the night's");
        // 2023-11-14 01:00 UTC, 09:00 in Shanghai: the day again.
        room.read(EVERY_MS * 3, &zone(), noon() - 10_800);
        assert!(!room.night);
        // No hour known: the day is kept.
        room.read(EVERY_MS * 4, &zone(), 0);
        assert!(!room.night);
    }
}
