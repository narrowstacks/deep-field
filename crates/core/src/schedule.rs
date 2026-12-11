//! Changing the wallpaper over time, for both apps (the Mac's reaches slots, switches and
//! continuations through crates/ffi/src/schedule.rs, with its own calendar). Rotate steps through the entries every
//! `interval_minutes` (in order or shuffled); Timed switches to each entry at its time of day on
//! its weekdays, and holds it until the next one. Each switch takes `fade_seconds`, in the
//! `transition` style.
//!
//! The schedule is kept in schedule.json in `config_store::dir()` (%APPDATA%\DeepField on Windows), in the Mac's format, apart from the
//! look so presets never carry it. The wallpaper runs it and records the last switch in
//! schedule-state.json, which the Customize window reads for its status line.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::config::{SceneKind, WallpaperConfig};
use crate::config_store::dir;
use crate::customization::visible_settings;
use crate::presets::{new_id, usable_id, UserPreset};
use crate::saved::{Format, OnInvalid, Reload, SaveError, Saved, SavedFile, State, Storage, Unreadable};
use crate::store::write_atomic;
use crate::text::text;
use crate::tr;
use crate::transition::TransitionStyle;

/// Times here count seconds from 2001-01-01 UTC, as Swift's `Date` encodes, so a schedule saved
/// by either app reads in the other.
pub const REFERENCE_UNIX: f64 = 978_307_200.0;

pub fn now() -> f64 {
    SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0) - REFERENCE_UNIX
}

/// What an entry switches to: a saved preset (its whole look), or a scene (keeping the current
/// settings, as picking it in the gallery does). Encoded as Swift encodes the enum.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ScheduleTarget {
    #[serde(rename = "preset")]
    Preset {
        #[serde(rename = "_0")]
        id: String,
    },
    #[serde(rename = "scene")]
    Scene {
        #[serde(rename = "_0")]
        kind: SceneKind,
    },
}

impl ScheduleTarget {
    /// The target as slot keys spell it: Swift's description of the enum, so keys the Mac saved
    /// before the core made them still match ("scene(DeepField.SceneKind.blackHole)").
    pub fn key(&self) -> String {
        match self {
            ScheduleTarget::Preset { id } => format!("preset({id})"),
            ScheduleTarget::Scene { kind } => format!("scene(DeepField.SceneKind.{})", kind.raw()),
        }
    }

    pub fn title(&self, presets: &[UserPreset]) -> String {
        match self {
            ScheduleTarget::Preset { id } => {
                presets.iter().find(|p| is_preset(p, id)).map_or(text("schedule-deleted-preset").to_string(), |p| p.name.clone())
            }
            ScheduleTarget::Scene { kind } => kind.title().to_string(),
        }
    }

    /// The config this target makes from `current`, or None if its preset is gone.
    pub fn applied(&self, current: &WallpaperConfig, presets: &[UserPreset]) -> Option<WallpaperConfig> {
        match self {
            ScheduleTarget::Preset { id } => presets.iter().find(|p| is_preset(p, id)).map(|p| p.applied(current)),
            ScheduleTarget::Scene { kind } => {
                if !kind.is_listed() {
                    return None;
                }
                let mut c = current.clone();
                c.set_scene(*kind);
                Some(c)
            }
        }
    }
}

fn all_days() -> BTreeSet<i64> {
    (1..=7).collect()
}
fn nine() -> i64 {
    9 * 60
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ScheduleEntry {
    #[serde(default = "new_id")]
    pub id: String,
    pub target: ScheduleTarget,
    /// Timed mode: when it starts, in minutes after midnight, local time.
    #[serde(default = "nine")]
    pub minute: i64,
    /// Timed mode: the days it starts on, 1 = Sunday ... 7 = Saturday (as Swift's `Calendar`).
    #[serde(default = "all_days")]
    pub weekdays: BTreeSet<i64>,
}

impl ScheduleEntry {
    pub fn new(target: ScheduleTarget) -> ScheduleEntry {
        ScheduleEntry { id: new_id(), target, minute: nine(), weekdays: all_days() }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Mode {
    Rotate,
    Timed,
}

impl Mode {
    pub fn title(self) -> &'static str {
        crate::text::text(match self {
            Mode::Rotate => "schedule-mode-rotate",
            Mode::Timed => "schedule-mode-timed",
        })
    }
}

/// An entry removed while it was the current one, which stays current until its step ends.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Removed {
    pub entry: ScheduleEntry,
    pub step: i64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WallpaperSchedule {
    pub enabled: bool,
    pub mode: Mode,
    pub entries: Vec<ScheduleEntry>,
    pub interval_minutes: f64,
    pub shuffle: bool,
    pub fade_seconds: f64,
    pub transition: TransitionStyle,
    /// Rotation counts whole intervals from here, so the order survives relaunches.
    pub anchor: f64,
    /// Added to the step to get the place in the rotation, so an edit can move the current
    /// entry's place while the step, and with it the slot's key, stays the same.
    pub shift: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub removed: Option<Removed>,
}

impl Default for WallpaperSchedule {
    fn default() -> Self {
        WallpaperSchedule {
            enabled: false, mode: Mode::Rotate, entries: Vec::new(), interval_minutes: 60.0, shuffle: false,
            fade_seconds: 8.0, transition: TransitionStyle::Dissolve, anchor: now(), shift: 0, removed: None,
        }
    }
}

pub const INTERVALS: [f64; 9] = [1.0, 5.0, 15.0, 30.0, 60.0, 120.0, 240.0, 480.0, 1440.0];
pub const FADES: [f64; 7] = [0.0, 2.0, 4.0, 8.0, 15.0, 30.0, 60.0];

/// The entry that should be showing, and a key that changes exactly when a new switch is due (a
/// new rotation step, or a new timed start), so a relaunch or a manual edit in between doesn't
/// repeat one.
#[derive(Clone, Debug, PartialEq)]
pub struct Slot {
    pub entry: ScheduleEntry,
    pub key: String,
    /// When the next switch is due, if there is one.
    pub next: Option<f64>,
}

/// A small seeded generator, so a shuffle is the same on every launch (SplitMix in Swift).
struct SplitMix(u64);
impl SplitMix {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
}

impl WallpaperSchedule {
    /// Lenient, like the config: a key missing from an older save, or one that no longer
    /// decodes, keeps its default, and an entry that doesn't read is left out alone.
    pub fn decode(json: &str) -> Option<WallpaperSchedule> {
        Self::decode_keeping(json).map(|(s, _)| s)
    }

    /// `decode`, with the entries this build can't read (a newer version's, say) as the JSON they
    /// were, each after the readable entry it followed, for a save to write back. None when it
    /// isn't a schedule at all: not a JSON object, or entries that aren't a list.
    fn decode_keeping(json: &str) -> Option<(WallpaperSchedule, Unread)> {
        let Value::Object(mut saved) = serde_json::from_str::<Value>(json).ok()? else { return None };
        // one at a time, so an entry that doesn't read is set aside instead of emptying the list
        let mut unread = Vec::new();
        match saved.get_mut("entries") {
            Some(Value::Array(list)) => {
                let mut read = Vec::new();
                let mut after = None;
                for v in std::mem::take(list) {
                    match serde_json::from_value::<ScheduleEntry>(v.clone()) {
                        // re-encoded, so an id made up for an entry without one is the one kept
                        Ok(e) => {
                            after = Some(e.id.clone());
                            read.push(serde_json::to_value(e).ok()?);
                        }
                        Err(_) => unread.push((after.clone(), v)),
                    }
                }
                *list = read;
            }
            Some(_) => return None,
            None => {}
        }
        let Value::Object(mut merged) = serde_json::to_value(WallpaperSchedule::default()).ok()? else { return None };
        let decodes = |m: &Map<String, Value>| serde_json::from_value::<WallpaperSchedule>(Value::Object(m.clone())).ok();
        for (k, v) in &saved {
            let mut trial = merged.clone();
            trial.insert(k.clone(), v.clone());
            if decodes(&trial).is_some() {
                merged = trial;
            }
        }
        decodes(&merged).map(|s| (s, unread))
    }

    pub fn slot(&self, date: f64, cal: &dyn LocalCalendar) -> Option<Slot> {
        if self.entries.is_empty() {
            return None;
        }
        match self.mode {
            Mode::Rotate => Some(self.rotation_slot(date)),
            Mode::Timed => self.timed_slot(date, cal),
        }
    }

    fn interval(&self) -> f64 {
        self.interval_minutes.max(1.0) * 60.0
    }

    fn step(&self, date: f64) -> i64 {
        ((date - self.anchor) / self.interval()).floor() as i64
    }

    fn rotation_slot(&self, date: f64) -> Slot {
        let step = self.step(date);
        let entry = match &self.removed {
            Some(r) if r.step == step => r.entry.clone(),
            _ => self.entry_at_step(step),
        };
        Slot {
            key: format!("rotate {step} {} {}", entry.id, entry.target.key()),
            entry,
            next: Some(self.anchor + (step + 1) as f64 * self.interval()),
        }
    }

    fn entry_at_step(&self, step: i64) -> ScheduleEntry {
        let n = self.entries.len() as i64;
        let place = step + self.shift;
        let index = place.rem_euclid(n) as usize;
        let i = if self.shuffle { Self::shuffled(n as usize, place.div_euclid(n))[index] } else { index };
        self.entries[i].clone()
    }

    /// This schedule as it should run when it replaces `old` at `now`. A rotation that was
    /// already running keeps its current entry and goes on from there; one that wasn't starts at
    /// the top.
    pub fn continued(&self, old: &WallpaperSchedule, now: f64) -> WallpaperSchedule {
        if !self.enabled || self.mode != Mode::Rotate || self.entries.is_empty() {
            return self.clone();
        }
        let mut s = self.clone();
        // whole seconds, so counting steps back from here can't round into the step before
        let seconds = now.floor();
        let n = self.entries.len() as i64;
        if !old.enabled || old.mode != Mode::Rotate || old.entries.is_empty() {
            s.anchor = seconds;
            // the time picks the shuffled round (or which of two goes first), so starts differ
            s.shift = seconds as i64 * if self.shuffle && n == 2 { 1 } else { n };
            s.removed = None;
            return s;
        }
        let step = old.step(now);
        if self.interval() != old.interval() {
            // a full interval from now: counted from the last switch, the next could be overdue
            s.anchor = seconds - step as f64 * self.interval();
        }
        let ids = |e: &[ScheduleEntry]| e.iter().map(|x| x.id.clone()).collect::<Vec<_>>();
        if self.shuffle == old.shuffle && ids(&self.entries) == ids(&old.entries) {
            return s;
        }
        // Line up the current entry with this step or, if it's gone, the first one left of those
        // that were to follow with the next step. Two rounds reach them all when shuffled.
        let current = old.rotation_slot(now).entry;
        let index = self.entries.iter().position(|e| e.id == current.id);
        s.removed = if index.is_none() { Some(Removed { entry: current, step }) } else { None };
        let following = (step + 1..=step + 2 * old.entries.len() as i64)
            .find_map(|i| {
                let id = old.entry_at_step(i).id;
                self.entries.iter().position(|e| e.id == id)
            });
        let first = index.or(following).unwrap_or(0);
        let place = if self.shuffle && n > 2 {
            // every round of two starts with the same one; with more, a round that starts with it,
            // so every other entry shows before any repeats
            let mut round = seconds as i64;
            while Self::shuffled(n as usize, round)[0] != first {
                round += 1;
            }
            round * n
        } else {
            first as i64
        };
        s.shift = place - if index.is_none() { step + 1 } else { step };
        s
    }

    /// A fixed shuffle per round, seeded by the round number. A round never starts with the entry
    /// the round before ended on, so the same look doesn't show twice in a row. Two entries can
    /// only alternate, so all their rounds are the same; with more, the swap leaves the last entry
    /// alone, so the round before needn't be swapped to compare with it.
    pub fn shuffled(n: usize, round: i64) -> Vec<usize> {
        if n <= 2 {
            return (0..n).collect();
        }
        let order = |r: i64| {
            let mut rng = SplitMix((r as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15).wrapping_add(1));
            let mut a: Vec<usize> = (0..n).collect();
            for i in (1..n).rev() {
                let j = (rng.next() % (i as u64 + 1)) as usize;
                a.swap(i, j);
            }
            a
        };
        let mut a = order(round);
        if a.first() == order(round - 1).last() {
            a.swap(0, 1);
        }
        a
    }

    /// The latest start at or before `date` across the past week, and the first one after it.
    fn timed_slot(&self, date: f64, cal: &dyn LocalCalendar) -> Option<Slot> {
        let mut best: Option<(f64, &ScheduleEntry)> = None;
        let mut next: Option<f64> = None;
        let today = cal.local_day(date);
        for day in today - 7..=today + 7 {
            let weekday = weekday(day);
            for entry in self.entries.iter().filter(|e| e.weekdays.contains(&weekday)) {
                let Some(start) = cal.start(day, entry.minute) else { continue };
                if start <= date {
                    // later entries win a tie, like the last line of a list
                    if best.is_none_or(|(b, _)| start >= b) {
                        best = Some((start, entry));
                    }
                } else if next.is_none_or(|n| start < n) {
                    next = Some(start);
                }
            }
        }
        let (start, entry) = best?;
        Some(Slot {
            key: format!("timed {} {} {}", (start + REFERENCE_UNIX) as i64, entry.id, entry.target.key()),
            entry: entry.clone(),
            next,
        })
    }

    /// Rotation only: this schedule moved on to the next entry now, with the interval starting
    /// over from here.
    pub fn skipped(&self, now: f64, cal: &dyn LocalCalendar) -> Option<WallpaperSchedule> {
        if self.mode != Mode::Rotate {
            return None;
        }
        let next = self.slot(now, cal)?.next?;
        let mut s = self.clone();
        s.anchor -= next - now;
        Some(s)
    }
}

/// 1 = Sunday ... 7 = Saturday for a day counted from 1970-01-01, which was a Thursday.
pub fn weekday(day: i64) -> i64 {
    (day + 4).rem_euclid(7) + 1
}

/// Local dates and times, for timed entries. The system one follows the platform's time zone, with its
/// daylight saving rules; tests use a fixed offset.
pub trait LocalCalendar {
    /// The local calendar day `t` falls on, counted from 1970-01-01.
    fn local_day(&self, t: f64) -> i64;
    /// When `minute` after midnight on local `day` is, or None if that day has no such time.
    fn start(&self, day: i64, minute: i64) -> Option<f64>;
    /// `t` as the status line shows it: the time alone today, else with the day.
    fn describe(&self, t: f64, now: f64) -> String;
}

/// Days from 1970-01-01 for a proleptic Gregorian date (Howard Hinnant's algorithm).
pub fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (m + if m > 2 { -3 } else { 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

pub fn civil_from_days(z: i64) -> (i64, i64, i64) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (if m <= 2 { y + 1 } else { y }, m, d)
}

/// A fixed offset from UTC, in seconds east.
pub struct FixedOffset(pub f64);

impl LocalCalendar for FixedOffset {
    fn local_day(&self, t: f64) -> i64 {
        ((t + REFERENCE_UNIX + self.0) / 86_400.0).floor() as i64
    }
    fn start(&self, day: i64, minute: i64) -> Option<f64> {
        Some(day as f64 * 86_400.0 + minute as f64 * 60.0 - self.0 - REFERENCE_UNIX)
    }
    fn describe(&self, t: f64, now: f64) -> String {
        let local = t + REFERENCE_UNIX + self.0;
        let minute = (local.rem_euclid(86_400.0) / 60.0).floor() as i64;
        let time = format!("{}:{:02}", minute / 60, minute % 60);
        match self.local_day(t) - self.local_day(now) {
            0 => time,
            1 => tr!("schedule-tomorrow", time = &time),
            _ => {
                let (y, m, d) = civil_from_days(self.local_day(t));
                tr!("schedule-date-time", date = &format!("{y}-{m:02}-{d:02}"), time = &time)
            }
        }
    }
}

// MARK: the last switch

/// What the wallpaper last switched to: the slot's key, and the look that switch left on screen
/// (for telling a change made by hand since).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScheduleState {
    pub last_slot: Option<String>,
    pub last_look: Option<LastLook>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LastLook {
    pub slot: String,
    pub config: WallpaperConfig,
}

impl ScheduleState {
    pub fn path() -> PathBuf {
        dir().join("schedule-state.json")
    }

    pub fn load_from(path: &Path) -> ScheduleState {
        std::fs::read_to_string(path).ok().and_then(|text| ScheduleState::decode(&text)).unwrap_or_default()
    }

    /// The state from its JSON, or None if that isn't an object. A key that doesn't read is left
    /// out alone.
    pub fn decode(text: &str) -> Option<ScheduleState> {
        let Ok(Value::Object(d)) = serde_json::from_str::<Value>(text) else { return None };
        let last_slot = d.get("lastSlot").and_then(Value::as_str).map(str::to_string);
        // the look through the config's lenient decoder, so one saved by another version reads
        let last_look = d.get("lastLook").and_then(Value::as_object).and_then(|l| {
            Some(LastLook {
                slot: l.get("slot")?.as_str()?.to_string(),
                config: WallpaperConfig::decode(&l.get("config")?.to_string())?,
            })
        });
        Some(ScheduleState { last_slot, last_look })
    }

    pub fn save_to(&self, path: &Path) -> std::io::Result<()> {
        let text = serde_json::to_string_pretty(self).map_err(std::io::Error::other)?;
        write_atomic(path, &text)
    }

    /// Applies an edit from `old` to `new`: turning the schedule on forgets the last slot, so the
    /// current entry shows now even if its slot was already shown before it was turned off.
    pub fn schedule_changed(&mut self, old: &WallpaperSchedule, new: &WallpaperSchedule) {
        if new.enabled && !old.enabled {
            self.last_slot = None;
        }
    }

    /// The look left by the last switch, if it was this slot's (an older one is never compared).
    pub fn look_for(&self, slot: &str) -> Option<&WallpaperConfig> {
        self.last_look.as_ref().filter(|l| Some(&l.slot) == self.last_slot.as_ref() && l.slot == slot).map(|l| &l.config)
    }
}

/// A switch the schedule wants made now.
#[derive(Clone, Debug, PartialEq)]
pub struct Switch {
    pub config: WallpaperConfig,
    /// 0 cuts straight over
    pub seconds: f64,
    /// never Random; that's resolved here
    pub style: TransitionStyle,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Evaluation {
    pub switch: Option<Switch>,
    /// When to look again: just after the next switch is due.
    pub next: Option<f64>,
}

/// Works out which entry is due and whether to switch to it (Scheduler.evaluate). Each switch
/// happens once, when its slot begins, so changes made by hand in between stay until the next
/// one. `fade` is false for the first look at launch, since nothing is on screen yet.
pub fn evaluate(s: &WallpaperSchedule, now: f64, config: &WallpaperConfig, presets: &[UserPreset],
                state: &mut ScheduleState, fade: bool, cal: &dyn LocalCalendar) -> Evaluation {
    let none = Evaluation { switch: None, next: None };
    if !s.enabled {
        return none;
    }
    let Some(slot) = s.slot(now, cal) else { return none };
    let next = slot.next.map(|n| n + 0.2);
    // an entry removed before it could show isn't switched to
    if state.last_slot.as_ref() == Some(&slot.key) || !s.entries.iter().any(|e| e.id == slot.entry.id) {
        return Evaluation { switch: None, next };
    }
    // a deleted preset leaves the wallpaper as it is
    let new = slot.entry.target.applied(config, presets);
    let after = new.clone().unwrap_or_else(|| config.clone());
    let switch = new.filter(|n| n != config).map(|n| Switch {
        config: n,
        seconds: if fade { s.fade_seconds } else { 0.0 },
        style: s.transition.resolved(),
    });
    state.last_slot = Some(slot.key.clone());
    // kept with its slot, so an old one is never compared after a later switch
    state.last_look = Some(LastLook { slot: slot.key, config: after });
    Evaluation { switch, next }
}

/// The Schedule section's line on what's showing and what comes next. `focus_active` is the
/// Mac's: a Focus filter has put up its own look, and the schedule waits for it to end.
pub fn status(s: &WallpaperSchedule, config: &WallpaperConfig, presets: &[UserPreset], state: &ScheduleState,
              focus_active: bool, now: f64, cal: &dyn LocalCalendar) -> String {
    if !s.enabled {
        return text("schedule-status-off").into();
    }
    let Some(slot) = s.slot(now, cal) else {
        return text(if s.entries.is_empty() { "schedule-status-empty" } else { "schedule-status-not-started" }).into();
    };
    if focus_active {
        return text("schedule-status-focus").into();
    }
    let mut text = showing(s, &slot, config, presets, state);
    if let Some(next) = slot.next {
        text += " ";
        text += &tr!("schedule-status-next", time = &cal.describe(next, now));
    }
    text
}

/// Whether `p` is the preset a schedule entry names by `id`. An entry made before the preset's
/// id was turned into a UUID (`presets::usable_id`, for a hand-edited one) names the old id.
pub fn is_preset(p: &UserPreset, id: &str) -> bool {
    p.id == id || p.id == usable_id(id)
}

fn showing(s: &WallpaperSchedule, slot: &Slot, config: &WallpaperConfig, presets: &[UserPreset], state: &ScheduleState) -> String {
    let removed = !s.entries.iter().any(|e| e.id == slot.entry.id);
    let last = state.last_slot.as_ref() == Some(&slot.key);
    if removed && !last {
        return text("schedule-status-removed").into();
    }
    if last && changed_by_hand(&slot.entry.target, config, presets, state.look_for(&slot.key)) {
        return text("schedule-status-by-hand").into();
    }
    if let ScheduleTarget::Preset { id } = &slot.entry.target {
        if !presets.iter().any(|p| is_preset(p, id)) {
            return text("schedule-status-preset-deleted").into();
        }
    }
    let name = slot.entry.target.title(presets);
    if removed { tr!("schedule-status-now-removed", name = &name) } else { tr!("schedule-status-now", name = &name) }
}

/// Compared with the look right after the switch: what the entry would apply now is no guide,
/// since a scene keeps any settings and a preset can be edited. A preset saved over with the
/// current look is showing, though, so that isn't a change.
fn changed_by_hand(target: &ScheduleTarget, config: &WallpaperConfig, presets: &[UserPreset],
                   last_look: Option<&WallpaperConfig>) -> bool {
    let Some(last_look) = last_look else { return false };
    let look = visible_settings(config);
    if look == visible_settings(last_look) {
        return false;
    }
    match (target, target.applied(config, presets)) {
        (ScheduleTarget::Preset { .. }, Some(now)) => look != visible_settings(&now),
        _ => true,
    }
}

// MARK: the saved schedule

/// Entries this build can't read, as the JSON they were, each with the id of the readable entry
/// it followed (None at the top), so entries added or removed elsewhere don't move it among its
/// neighbors.
type Unread = Vec<(Option<String>, Value)>;

/// What schedule.json holds: the schedule, and the entries this build can't read, which every
/// save writes back where they were.
#[derive(Clone, Debug, Default, PartialEq)]
struct ScheduleFile {
    schedule: WallpaperSchedule,
    unread: Unread,
}

struct ScheduleJson;

impl Format for ScheduleJson {
    type Value = ScheduleFile;

    fn decode(bytes: &[u8]) -> Result<ScheduleFile, String> {
        let text = std::str::from_utf8(bytes).map_err(|e| e.to_string())?;
        // a file with nothing in it holds no schedule to lose
        if text.trim().is_empty() {
            return Ok(ScheduleFile::default());
        }
        let (schedule, unread) = WallpaperSchedule::decode_keeping(text).ok_or("it isn't a valid schedule")?;
        Ok(ScheduleFile { schedule, unread })
    }

    fn encode(f: &ScheduleFile) -> Result<Vec<u8>, String> {
        let mut v = serde_json::to_value(&f.schedule).map_err(|e| e.to_string())?;
        if let Some(Value::Array(entries)) = v.get_mut("entries") {
            // each unread entry after the one it followed, in the order they were; at the end
            // when that one has been removed
            let id = |e: &Value| e.get("id").and_then(Value::as_str).map(str::to_string);
            let after = |anchor: &Option<String>| f.unread.iter().filter(|(a, _)| a == anchor).map(|(_, v)| v.clone()).collect::<Vec<_>>();
            let ids: Vec<Option<String>> = entries.iter().map(id).collect();
            let mut out = after(&None);
            // each group once, after the first entry with its id (a pasted duplicate shares one)
            let mut placed = Vec::new();
            for e in entries.drain(..) {
                let anchor = id(&e);
                out.push(e);
                if !placed.contains(&anchor) {
                    out.extend(after(&anchor));
                    placed.push(anchor);
                }
            }
            out.extend(f.unread.iter().filter(|(a, _)| a.is_some() && !ids.contains(a)).map(|(_, v)| v.clone()));
            *entries = out;
        }
        serde_json::to_string_pretty(&v).map(String::into_bytes).map_err(|e| e.to_string())
    }
}

/// schedule.json, re-read when another program changes it. A file that isn't a schedule is kept
/// as schedule.invalid.json (or a timestamped name beside it, when that holds an earlier copy) by
/// the next edit, as config.json is, rather than blocking edits as
/// presets.json does: a schedule is quick to make again, while a blocked one would leave the
/// Schedule section and the tray's switch doing nothing until the file is fixed by hand. One that
/// can't be read at all (locked, no permission) is never saved over. An edit is written first and
/// becomes the schedule only once it is (`saved::Saved`).
pub struct ScheduleStore<S: Storage = SavedFile> {
    doc: Saved<ScheduleJson, S>,
    /// Why the last `set` wrote nothing, until a save works or the file changes; the schedule
    /// stays as the file has it.
    pub save_error: Option<String>,
    /// A save replaced a file that wasn't a schedule, keeping it under this name.
    kept_copy: Option<String>,
    /// `save_error` says another program's change came first. `set` leaves that change for
    /// `reload_if_changed` to report, and the report leaves the error showing, so the user still
    /// learns why their edit is gone.
    refused_as_changed: bool,
}

impl ScheduleStore {
    pub fn load() -> ScheduleStore {
        Self::at(dir().join("schedule.json"))
    }

    pub fn at(path: PathBuf) -> ScheduleStore {
        Self::open(SavedFile::new(path))
    }
}

impl<S: Storage> ScheduleStore<S> {
    pub fn open(storage: S) -> ScheduleStore<S> {
        let doc: Saved<ScheduleJson, S> = Saved::open(storage, OnInvalid::KeepCopy);
        if let Some(u) = doc.unreadable() {
            crate::log_warn!("{} doesn't read: {}", doc.storage().name(), u.reason());
        }
        ScheduleStore { doc, save_error: None, kept_copy: None, refused_as_changed: false }
    }

    /// The schedule as last read or saved; the default while the file is missing or hasn't read.
    pub fn schedule(&self) -> &WallpaperSchedule {
        &self.doc.value().schedule
    }

    /// The schedule before the change, when another program changed the file (or deleted it,
    /// which leaves the default). A file that doesn't read keeps the schedule as it was, is read
    /// again next time, and shows in `problem`.
    pub fn reload_if_changed(&mut self) -> Option<WallpaperSchedule> {
        match self.doc.reload() {
            Reload::Changed(before) | Reload::Gone(before) => {
                // what the file holds now is what runs, so a failed edit's error is stale, except
                // the one saying this change came first, which `set` found and this reports
                if !std::mem::take(&mut self.refused_as_changed) {
                    self.save_error = None;
                }
                (before.schedule != *self.schedule()).then_some(before.schedule)
            }
            Reload::Unchanged => None,
            Reload::Unreadable(e) => {
                crate::log_warn!("{} doesn't read: {e}", self.doc.storage().name());
                None
            }
        }
    }

    /// Stores an edit, continued from the schedule it replaces (so a running rotation keeps its
    /// place). The schedule before, if the edit was saved; None when nothing changed or the save
    /// failed (`save_error` says why, and the schedule is as it was).
    pub fn set(&mut self, new: WallpaperSchedule) -> Option<WallpaperSchedule> {
        // `new` was made from the schedule this store shows, so an outside edit since that reads
        // isn't saved over (`Saved::edit_seen`; the next reload reports it); one that doesn't read
        // is kept aside first
        let saved = self.doc.edit_seen(|file| {
            let new = new.continued(&file.schedule, now());
            if new == file.schedule {
                return (None, None);
            }
            (Some(ScheduleFile { schedule: new, unread: file.unread.clone() }), Some(file.schedule.clone()))
        });
        match saved {
            Ok((old, kept)) => {
                if let Some(path) = kept {
                    let name = std::path::Path::new(&path).file_name().map(|n| n.to_string_lossy().into_owned());
                    self.kept_copy = name.or(Some(path));
                }
                if old.is_some() {
                    self.save_error = None;
                    self.refused_as_changed = false;
                }
                old
            }
            Err(e) => {
                self.refused_as_changed = matches!(e, SaveError::Changed);
                let why = e.describe("schedule.json");
                crate::log_warn!("couldn't save {}: {why}", self.doc.storage().name());
                self.save_error = Some(why);
                None
            }
        }
    }

    /// The Mac's save (crates/ffi/src/saved.rs): `new` as it is, since the app has already continued it,
    /// with the entries this build can't read written back where they were. A stored schedule
    /// that isn't one is kept aside first, as `set` does.
    pub fn replace(&mut self, new: WallpaperSchedule) -> Result<(), String> {
        let file = ScheduleFile { schedule: new, unread: self.doc.value().unread.clone() };
        self.doc.save(file).map(|_| ()).map_err(|e| e.describe(&self.doc.storage().name()))
    }

    /// The app couldn't use the schedule that read (its own decoder turned down what the core
    /// made of it), so the next save keeps the stored one aside first (`Saved::reject`).
    pub fn reject(&mut self, why: String) {
        self.doc.reject(why);
    }

    pub fn state(&self) -> &State {
        self.doc.state()
    }

    /// How many stored entries this build can't read (kept as they are).
    pub fn unread(&self) -> usize {
        self.doc.value().unread.len()
    }

    pub fn into_storage(self) -> S {
        self.doc.into_storage()
    }

    /// What is wrong, for the Customize window's caption and the tray's tooltip: a save that
    /// failed, or a file that doesn't read. None when all is well.
    pub fn problem(&self) -> Option<String> {
        if let Some(e) = &self.save_error {
            return Some(format!("couldn't save the schedule: {e}"));
        }
        match self.doc.unreadable()? {
            Unreadable::Blocked(e) => Some(format!("can't read schedule.json ({e}); not saving over it until it reads")),
            Unreadable::Invalid { reason, .. } => {
                Some(format!("schedule.json isn't valid ({reason}); the next change keeps a copy of it first"))
            }
        }
    }

    /// What the user should know that isn't a problem: where a replaced file went, or entries
    /// this version can't read, which are kept as they are.
    pub fn note(&self) -> Option<String> {
        if let Some(name) = &self.kept_copy {
            return Some(format!("kept the schedule that didn't read as {name}"));
        }
        match self.doc.value().unread.len() {
            0 => None,
            1 => Some("1 entry in schedule.json can't be read by this version; it is kept as it is".into()),
            n => Some(format!("{n} entries in schedule.json can't be read by this version; they are kept as they are")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entries(n: usize) -> Vec<ScheduleEntry> {
        SceneKind::listed().into_iter().take(n).map(|k| ScheduleEntry::new(ScheduleTarget::Scene { kind: k })).collect()
    }

    fn rotating(n: usize, shuffle: bool) -> WallpaperSchedule {
        WallpaperSchedule { enabled: true, entries: entries(n), shuffle, anchor: 0.0, ..Default::default() }
    }

    #[test]
    fn a_schedule_that_cant_be_written_says_so_until_it_can() {
        let dir = std::env::temp_dir().join(format!("deepfield-sched-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        // a file where the folder should be: the write fails on every platform
        let blocker = dir.join("blocker");
        std::fs::write(&blocker, "x").unwrap();
        let mut store = ScheduleStore::at(blocker.join("schedule.json"));
        assert_eq!(store.set(rotating(2, false)), None);
        assert!(store.save_error.is_some() && store.problem().is_some());
        assert!(store.schedule().entries.is_empty(), "an edit that wasn't written isn't the schedule");

        let mut store = ScheduleStore::at(dir.join("schedule.json"));
        assert!(store.set(rotating(2, false)).is_some());
        assert_eq!((store.save_error.as_ref(), store.problem()), (None, None));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn an_entry_naming_a_presets_old_id_still_finds_it() {
        // a preset whose hand-written id the core now reads as a UUID made from it
        let mut p = UserPreset::new("Night", WallpaperConfig::default());
        p.id = usable_id("night");
        let presets = [p];
        let old = ScheduleTarget::Preset { id: "night".into() };
        assert_eq!(old.title(&presets), "Night");
        assert!(old.applied(&WallpaperConfig::default(), &presets).is_some());
        let new = ScheduleTarget::Preset { id: presets[0].id.clone() };
        assert_eq!(new.title(&presets), "Night");
        let other = ScheduleTarget::Preset { id: "day".into() };
        assert_eq!(other.title(&presets), "Deleted preset");
        assert!(other.applied(&WallpaperConfig::default(), &presets).is_none());
    }

    use crate::saved::tests::Memory;

    fn stored(m: &Memory) -> Value {
        serde_json::from_str(&m.text().unwrap()).unwrap()
    }

    #[test]
    fn an_edit_whose_write_fails_changes_nothing() {
        let m = Memory::default();
        let mut store = ScheduleStore::open(m.clone());
        assert!(store.set(rotating(2, false)).is_some());
        let before = store.schedule().clone();
        m.0.borrow_mut().fail_writes = true;
        let mut on = before.clone();
        on.enabled = false;
        assert_eq!(store.set(on.clone()), None);
        assert_eq!(store.schedule(), &before);
        assert_eq!(WallpaperSchedule::decode(&m.text().unwrap()).as_ref(), Some(&before));
        assert!(store.problem().unwrap().contains("disk full"));
        // the next save that works clears it
        m.0.borrow_mut().fail_writes = false;
        assert!(store.set(on).is_some());
        assert_eq!(store.problem(), None);
        assert!(!store.schedule().enabled);
    }

    #[test]
    fn a_file_that_isnt_a_schedule_is_kept_aside_by_the_next_edit() {
        let m = Memory::holding("{ \"entries\": [");
        let mut store = ScheduleStore::open(m.clone());
        assert!(store.problem().unwrap().contains("keeps a copy"));
        assert!(store.schedule().entries.is_empty());
        // loading wrote nothing
        assert_eq!(m.0.borrow().writes, 0);
        // a copy that can't be kept means no write either
        m.0.borrow_mut().fail_copies = true;
        assert_eq!(store.set(rotating(1, false)), None);
        assert_eq!(m.text().as_deref(), Some("{ \"entries\": ["));
        m.0.borrow_mut().fail_copies = false;
        assert!(store.set(rotating(1, false)).is_some());
        assert_eq!(m.0.borrow().copy.as_deref(), Some(&b"{ \"entries\": ["[..]));
        assert_eq!(stored(&m)["entries"].as_array().unwrap().len(), 1);
        assert_eq!(store.problem(), None);
        assert!(store.note().unwrap().ends_with("as copy"), "names the copy the storage made");
        // entries that aren't a list don't make a schedule either
        assert!(ScheduleJson::decode(br#"{"entries": {"a": 1}}"#).is_err());
        assert_eq!(ScheduleJson::decode(b"  \n").unwrap().schedule.entries, Vec::new());
    }

    #[test]
    fn a_file_that_cannot_be_read_is_never_saved_over() {
        let m = Memory::holding("{}");
        m.0.borrow_mut().fail_reads = Some("locked".into());
        let mut store = ScheduleStore::open(m.clone());
        assert!(store.problem().unwrap().contains("locked"));
        assert_eq!(store.set(rotating(2, false)), None);
        assert!(store.save_error.as_ref().unwrap().contains("isn't saved over"));
        assert_eq!(m.0.borrow().writes, 0);
        // the lock goes: the file reads, the stale error goes, and edits save again
        m.0.borrow_mut().fail_reads = None;
        store.reload_if_changed();
        assert_eq!(store.problem(), None);
        assert!(store.set(rotating(2, false)).is_some());
    }

    #[test]
    fn an_entry_this_version_cannot_read_survives_every_edit() {
        let mut s = rotating(2, false);
        s.entries[1].target = ScheduleTarget::Preset { id: "P".into() };
        let mut v = serde_json::to_value(&s).unwrap();
        let stranger = serde_json::json!({"id": "N", "target": {"hologram": {"_0": "x"}}, "minute": 60});
        v["entries"].as_array_mut().unwrap().insert(1, stranger.clone());
        let m = Memory::holding(&v.to_string());
        let mut store = ScheduleStore::open(m.clone());
        // the readable ones run, and nothing is wrong, only noted
        assert_eq!(store.schedule().entries.len(), 2);
        assert_eq!(store.problem(), None);
        assert!(store.note().unwrap().starts_with("1 entry"));
        // an edit keeps it in its place
        let mut off = store.schedule().clone();
        off.enabled = false;
        assert!(store.set(off).is_some());
        assert_eq!(stored(&m)["entries"][1], stranger);
        // and removing every other entry keeps it too
        let mut empty = store.schedule().clone();
        empty.entries.clear();
        assert!(store.set(empty).is_some());
        assert_eq!(stored(&m)["entries"], serde_json::json!([stranger]));
        // the lenient decode leaves it out alone rather than emptying the list
        assert_eq!(WallpaperSchedule::decode(&v.to_string()).unwrap().entries.len(), 2);
    }

    #[test]
    fn an_unread_entry_keeps_its_place_among_its_neighbors() {
        let s = rotating(2, false);
        let (a, b) = (s.entries[0].clone(), s.entries[1].clone());
        let mut v = serde_json::to_value(&s).unwrap();
        let stranger = serde_json::json!({"id": "N", "target": {"hologram": {"_0": "x"}}});
        v["entries"].as_array_mut().unwrap().insert(1, stranger.clone());
        let m = Memory::holding(&v.to_string());
        let mut store = ScheduleStore::open(m.clone());
        // two added at the top: it still follows the entry it followed
        let mut more = store.schedule().clone();
        more.enabled = false;
        more.entries.insert(0, ScheduleEntry::new(ScheduleTarget::Scene { kind: SceneKind::GasGiant }));
        more.entries.insert(0, ScheduleEntry::new(ScheduleTarget::Scene { kind: SceneKind::GasGiant }));
        assert!(store.set(more).is_some());
        let ids: Vec<Value> = stored(&m)["entries"].as_array().unwrap().iter().map(|e| e["id"].clone()).collect();
        assert_eq!(ids[2..], [Value::from(a.id), Value::from("N"), Value::from(b.id)]);
    }

    #[test]
    fn an_unread_entry_after_a_duplicated_id_is_written_once() {
        let mut s = rotating(2, false);
        s.entries[1].id = s.entries[0].id.clone();
        let mut v = serde_json::to_value(&s).unwrap();
        v["entries"].as_array_mut().unwrap().insert(1, serde_json::json!({"id": "N", "target": {"hologram": {}}}));
        let mut bytes = v.to_string().into_bytes();
        for _ in 0..3 {
            let f = ScheduleJson::decode(&bytes).unwrap();
            assert_eq!((f.unread.len(), f.schedule.entries.len()), (1, 2));
            bytes = ScheduleJson::encode(&f).unwrap();
        }
    }

    #[test]
    fn an_edit_never_replaces_an_outside_change_it_did_not_see() {
        let m = Memory::default();
        let mut store = ScheduleStore::open(m.clone());
        assert!(store.set(rotating(2, false)).is_some());
        // a hand edit that reads, before the next look: refused, and reported by the next reload
        let mut theirs = store.schedule().clone();
        theirs.shuffle = true;
        m.set(&serde_json::to_string(&theirs).unwrap());
        let mut mine = store.schedule().clone();
        mine.fade_seconds = 2.0;
        assert_eq!(store.set(mine.clone()), None);
        assert!(store.problem().unwrap().contains("try again"));
        assert!(stored(&m)["shuffle"].as_bool().unwrap());
        assert_eq!(store.reload_if_changed().map(|s| s.shuffle), Some(false));
        assert_eq!(store.reload_if_changed(), None);
        // the retry, on the file as it is now, saves
        let mut mine = store.schedule().clone();
        mine.fade_seconds = 2.0;
        assert!(store.set(mine).is_some());
        assert_eq!(store.problem(), None);
        // a hand edit with a typo, before the next look: kept aside by the edit
        m.set("{ typo");
        let mut off = store.schedule().clone();
        off.enabled = false;
        assert!(store.set(off).is_some());
        assert_eq!(m.0.borrow().copy.as_deref(), Some(&b"{ typo"[..]));
    }

    #[test]
    fn another_programs_change_is_read_and_a_bad_one_keeps_the_schedule() {
        let m = Memory::default();
        let mut store = ScheduleStore::open(m.clone());
        assert!(store.set(rotating(2, false)).is_some());
        assert_eq!(store.reload_if_changed(), None, "its own save isn't a change");
        let mut other = store.schedule().clone();
        other.shuffle = true;
        m.set(&serde_json::to_string(&other).unwrap());
        assert_eq!(store.reload_if_changed().map(|s| s.shuffle), Some(false));
        assert!(store.schedule().shuffle);
        m.set("not json");
        assert_eq!(store.reload_if_changed(), None);
        assert!(store.schedule().shuffle, "the schedule stands");
        assert!(store.problem().is_some());
    }

    #[test]
    fn dates_round_trip() {
        for day in [-800_000, -1, 0, 59, 10_957, 20_783, 2_000_000] {
            let (y, m, d) = civil_from_days(day);
            assert_eq!(days_from_civil(y, m, d), day);
        }
        assert_eq!(civil_from_days(0), (1970, 1, 1));
        assert_eq!(weekday(0), 5); // a Thursday
        assert_eq!(weekday(days_from_civil(2026, 11, 26)), 5);
    }

    #[test]
    fn json_matches_the_mac() {
        let mut s = rotating(2, false);
        s.entries[1].target = ScheduleTarget::Preset { id: "ABC".into() };
        let text = serde_json::to_string(&s).unwrap();
        assert!(text.contains(r#""target":{"scene":{"_0":"blackHole"}}"#), "{text}");
        assert!(text.contains(r#""target":{"preset":{"_0":"ABC"}}"#));
        assert!(text.contains(r#""intervalMinutes":60.0"#) && text.contains(r#""transition":"dissolve""#));
        assert_eq!(WallpaperSchedule::decode(&text).unwrap(), s);
        // a bad key keeps its default alone
        let s = WallpaperSchedule::decode(r#"{"enabled":true,"mode":"sideways","fadeSeconds":4}"#).unwrap();
        assert!(s.enabled && s.mode == Mode::Rotate && s.fade_seconds == 4.0);
    }

    #[test]
    fn rotation_steps_and_shuffles_without_repeats() {
        let s = rotating(3, false);
        let ids: Vec<String> = (0..4).map(|i| s.slot(i as f64 * 3600.0 + 1.0, &FixedOffset(0.0)).unwrap().entry.id).collect();
        assert_eq!(ids[0], s.entries[0].id);
        assert_eq!(ids[1], s.entries[1].id);
        assert_eq!(ids[3], s.entries[0].id);
        // a shuffled round covers every entry once and never repeats across a round boundary
        let rounds: Vec<i64> = (-60..=60).chain([-800_000_000i64, 800_000_000, 1_000_000_000_000].iter().flat_map(|&b| b..=b + 60)).collect();
        for n in 1..=12 {
            for &round in &rounds {
                let a = WallpaperSchedule::shuffled(n, round);
                let mut sorted = a.clone();
                sorted.sort();
                assert_eq!(sorted, (0..n).collect::<Vec<_>>(), "shuffle of {n}, round {round}");
                if n > 1 {
                    assert_ne!(a.first(), WallpaperSchedule::shuffled(n, round - 1).last(), "a look twice in a row");
                }
            }
        }
        // saved rotations of three or more depend on these orders, so they can't change
        for (round, order) in [(-1i64, vec![2, 0, 1]), (2, vec![2, 1, 0]), (-7, vec![1, 3, 2, 4, 0]),
                               (800_000_000, vec![3, 0, 1, 4, 2]), (817_000_000, vec![9, 1, 4, 6, 2, 8, 11, 10, 3, 7, 0, 5])] {
            assert_eq!(WallpaperSchedule::shuffled(order.len(), round), order, "shuffle of {}, round {round}", order.len());
        }
    }

    #[test]
    fn edits_keep_the_current_entry() {
        let cal = FixedOffset(0.0);
        let now = 3.5 * 3600.0;
        let old = rotating(4, false);
        let showing = old.slot(now, &cal).unwrap().entry;
        // adding one, or shuffling, keeps what shows
        let mut new = old.clone();
        new.entries.push(ScheduleEntry::new(ScheduleTarget::Scene { kind: SceneKind::Comet }));
        assert_eq!(new.continued(&old, now).slot(now, &cal).unwrap().entry.id, showing.id);
        let mut new = old.clone();
        new.shuffle = true;
        assert_eq!(new.continued(&old, now).slot(now, &cal).unwrap().entry.id, showing.id);
        // removing it keeps it until its step ends, then goes on with the one that was next
        let next_up = old.slot(now + 3600.0, &cal).unwrap().entry;
        let mut new = old.clone();
        new.entries.retain(|e| e.id != showing.id);
        let c = new.continued(&old, now);
        assert_eq!(c.slot(now, &cal).unwrap().entry.id, showing.id);
        assert_eq!(c.slot(now + 3600.0, &cal).unwrap().entry.id, next_up.id);
        // turning it on starts at the top of a fresh interval
        let mut off = old.clone();
        off.enabled = false;
        let c = old.continued(&off, now);
        assert_eq!(c.anchor, now.floor());
        // skipping moves on now
        let skipped = old.skipped(now, &cal).unwrap();
        assert_eq!(skipped.slot(now, &cal).unwrap().entry.id, next_up.id);
    }

    #[test]
    fn timed_entries_hold_until_the_next() {
        let cal = FixedOffset(-5.0 * 3600.0);
        let mut s = WallpaperSchedule { enabled: true, mode: Mode::Timed, entries: entries(2), ..Default::default() };
        s.entries[0].minute = 8 * 60;
        s.entries[1].minute = 20 * 60;
        let day = days_from_civil(2026, 11, 26);
        let at = |h: i64, m: i64| cal.start(day, h * 60 + m).unwrap();
        assert_eq!(s.slot(at(12, 0), &cal).unwrap().entry.id, s.entries[0].id);
        assert_eq!(s.slot(at(12, 0), &cal).unwrap().next, Some(at(20, 0)));
        // overnight, the evening one holds
        assert_eq!(s.slot(at(3, 0), &cal).unwrap().entry.id, s.entries[1].id);
        // only on its weekdays: Thursday off, so Wednesday's evening start holds into Thursday
        s.entries[0].weekdays = [1, 2, 3, 4, 6, 7].into_iter().collect();
        assert_eq!(s.slot(at(12, 0), &cal).unwrap().entry.id, s.entries[1].id);
        assert_eq!(cal.describe(at(20, 0), at(12, 0)), "20:00");
        assert_eq!(cal.describe(at(20, 0) + 86_400.0, at(12, 0)), "Tomorrow, 20:00");
    }

    #[test]
    fn switches_once_per_slot_and_notices_hand_changes() {
        let cal = FixedOffset(0.0);
        let s = rotating(2, false);
        let mut state = ScheduleState::default();
        let c = WallpaperConfig::default();
        let e = evaluate(&s, 3601.0, &c, &[], &mut state, true, &cal);
        let sw = e.switch.unwrap();
        assert_eq!((sw.config.scene, sw.seconds, sw.style), (s.entries[1].target_scene(), 8.0, TransitionStyle::Dissolve));
        assert_eq!(e.next, Some(7200.2));
        // the same slot again: nothing, even after a change by hand
        let mut by_hand = sw.config.clone();
        assert!(evaluate(&s, 3700.0, &by_hand, &[], &mut state, true, &cal).switch.is_none());
        assert!(status(&s, &by_hand, &[], &state, false, 3700.0, &cal).starts_with("Now: "));
        by_hand.disk_speed = 2.0;
        by_hand.set_scene(SceneKind::Comet);
        assert!(status(&s, &by_hand, &[], &state, false, 3700.0, &cal).starts_with("You changed the look"));
        // a deleted preset leaves the look alone
        let mut p = rotating(1, false);
        p.entries[0].target = ScheduleTarget::Preset { id: "gone".into() };
        let mut state = ScheduleState::default();
        assert!(evaluate(&p, 10.0, &c, &[], &mut state, true, &cal).switch.is_none());
        assert!(status(&p, &c, &[], &state, false, 10.0, &cal).starts_with("You deleted the scheduled preset"));
    }

    #[test]
    fn a_focus_filter_holds_the_status_line() {
        let cal = FixedOffset(0.0);
        let focus = "A Focus filter selects the wallpaper now. The schedule starts again when the Focus filter stops.";
        let s = rotating(2, false);
        let c = WallpaperConfig::default();
        let state = ScheduleState::default();
        assert_eq!(status(&s, &c, &[], &state, true, 3601.0, &cal), focus);
        // but a schedule that's off, or has nothing to show, says so first
        let off = WallpaperSchedule { enabled: false, ..s.clone() };
        assert!(status(&off, &c, &[], &state, true, 3601.0, &cal).starts_with("Off."));
        let empty = WallpaperSchedule { entries: vec![], ..s };
        assert_eq!(status(&empty, &c, &[], &state, true, 3601.0, &cal), "There is nothing to show yet.");
    }

    impl ScheduleEntry {
        fn target_scene(&self) -> SceneKind {
            match self.target {
                ScheduleTarget::Scene { kind } => kind,
                _ => panic!(),
            }
        }
    }

    /// The rotation half of the Mac's ScheduleCheck.swift, case for case.
    #[test]
    fn schedule_check_rotation() {
        let cal = FixedOffset(-5.0 * 3600.0);
        let date = |y, m, d, h: i64, min: i64| cal.start(days_from_civil(y, m, d), h * 60 + min).unwrap();
        let entry = |k| ScheduleEntry::new(ScheduleTarget::Scene { kind: k });
        let (a, b, c) = (entry(SceneKind::Galaxy), entry(SceneKind::Comet), entry(SceneKind::Pulsar));
        let mut failures: Vec<String> = Vec::new();
        let mut expect = |ok: bool, what: &str| {
            if !ok {
                failures.push(what.to_string());
            }
        };

        let mut r = WallpaperSchedule { entries: vec![a.clone(), b.clone(), c.clone()], interval_minutes: 30.0, ..Default::default() };
        r.anchor = date(2026, 11, 16, 9, 0);
        let slot = |s: &WallpaperSchedule, t: f64| s.slot(t, &cal);
        let picks: Vec<String> = (0..6).map(|i| slot(&r, r.anchor + i as f64 * 1800.0 + 60.0).unwrap().entry.id).collect();
        expect(picks == [&a.id, &b.id, &c.id, &a.id, &b.id, &c.id].map(|s| s.clone()), "rotation order");
        let (s0, s1) = (slot(&r, r.anchor + 60.0).unwrap(), slot(&r, r.anchor + 1700.0).unwrap());
        expect(s0.key == s1.key, "rotation key changed within a step");
        expect(s0.next == Some(r.anchor + 1800.0), "rotation next switch");

        // saved rotations of three or more depend on these orders, so they can't change
        for (round, order) in [(-1i64, vec![2usize, 0, 1]), (2, vec![2, 1, 0]), (-7, vec![1, 3, 2, 4, 0]),
                               (800_000_000, vec![3, 0, 1, 4, 2]), (817_000_000, vec![9, 1, 4, 6, 2, 8, 11, 10, 3, 7, 0, 5])] {
            expect(WallpaperSchedule::shuffled(order.len(), round) == order, &format!("shuffle of {}, round {round} changed", order.len()));
        }
        for n in 1..=12 {
            for round in (-60..=60).chain([-800_000_000i64, 800_000_000, 1_000_000_000_000].into_iter().flat_map(|b| b..=b + 60)) {
                let o = WallpaperSchedule::shuffled(n, round);
                let mut s = o.clone();
                s.sort();
                expect(s == (0..n).collect::<Vec<_>>(), "shuffle isn't a permutation");
                expect(n == 1 || o.first() != WallpaperSchedule::shuffled(n, round - 1).last(), "shuffle repeats");
            }
        }

        // editing a running rotation keeps the current slot and goes on from it
        r.enabled = true;
        let now = r.anchor + 4.0 * 1800.0 + 1201.3;
        let before = slot(&r, now).unwrap();
        let edited = |s: &WallpaperSchedule, f: &dyn Fn(&mut WallpaperSchedule)| {
            let mut new = s.clone();
            f(&mut new);
            new.continued(s, now)
        };
        let upcoming = |s: &WallpaperSchedule, count: usize| -> Vec<String> {
            let first = slot(s, now).unwrap().next.unwrap();
            (0..count).map(|i| slot(s, first + (i as f64 + 0.5) * s.interval_minutes * 60.0).unwrap().entry.id).collect()
        };
        let ids = |v: &[&ScheduleEntry]| v.iter().map(|e| e.id.clone()).collect::<Vec<_>>();
        let set = |v: Vec<String>| v.into_iter().collect::<BTreeSet<_>>();
        let d = entry(SceneKind::Eclipse);
        let added = edited(&r, &|s| s.entries.insert(0, d.clone()));
        expect(slot(&added, now) == Some(before.clone()), "adding an entry changed the slot");
        expect(upcoming(&added, 4) == ids(&[&c, &d, &a, &b]), "order after adding");
        let cut = edited(&r, &|s| { s.entries.remove(0); });
        expect(slot(&cut, now) == Some(before.clone()), "removing another entry changed the slot");
        expect(upcoming(&cut, 2) == ids(&[&c, &b]), "order after removing another entry");
        let moved = edited(&r, &|s| s.entries.swap(1, 0));
        expect(slot(&moved, now) == Some(before.clone()), "reordering changed the slot");
        expect(upcoming(&moved, 3) == ids(&[&a, &c, &b]), "order after reordering");

        let mut held = edited(&r, &|s| { s.entries.remove(1); });
        expect(slot(&held, now) == Some(before.clone()), "removing the current entry changed the slot");
        expect(upcoming(&held, 3) == ids(&[&c, &a, &c]), "order after removing the current entry");
        held = edited(&held, &|s| s.entries = vec![d.clone(), c.clone(), a.clone()]);
        expect(slot(&held, now) == Some(before.clone()), "reordering after removing the current entry changed the slot");
        expect(upcoming(&held, 3) == ids(&[&c, &a, &d]), "order after removing the current entry and reordering");
        for i in 0..held.entries.len() {
            let e = edited(&held, &|s| s.entries[i].target = ScheduleTarget::Scene { kind: SceneKind::BlackHole });
            expect(slot(&e, now) == Some(before.clone()), "changing another entry's target after removing the current one");
        }
        held = edited(&held, &|s| { s.entries.remove(1); });
        expect(slot(&held, now) == Some(before.clone()), "removing the next entry too changed the slot");
        expect(upcoming(&held, 2) == ids(&[&a, &d]), "order after removing the next entry too");
        let replaced = edited(&r, &|s| s.entries = vec![d.clone()]);
        expect(slot(&replaced, now) == Some(before.clone()) && upcoming(&replaced, 1) == ids(&[&d]), "replacing every entry");

        let target = slot(&edited(&r, &|s| s.entries[1].target = ScheduleTarget::Scene { kind: SceneKind::Eclipse }), now).unwrap();
        expect(target.key != before.key && target.entry.id == b.id && target.next == before.next, "changing the current target");

        for minutes in INTERVALS.into_iter().filter(|&m| m != 30.0) {
            let s = edited(&r, &|s| s.interval_minutes = minutes);
            let sl = slot(&s, now).unwrap();
            expect(sl.key == before.key && upcoming(&s, 2) == ids(&[&c, &a]), &format!("interval {minutes} changed the slot"));
            expect((sl.next.unwrap() - now - minutes * 60.0).abs() <= 1.0, &format!("interval {minutes} next switch"));
            let h = edited(&edited(&r, &|s| { s.entries.remove(1); }), &|s| s.interval_minutes = minutes);
            expect(slot(&h, now).map(|x| x.key) == Some(before.key.clone()) && upcoming(&h, 2) == ids(&[&c, &a]),
                   &format!("interval {minutes} after removing the current entry"));
        }

        let mixed = edited(&r, &|s| s.shuffle = true);
        expect(slot(&mixed, now) == Some(before.clone()), "turning shuffle on changed the slot");
        expect(set(upcoming(&mixed, 2)) == set(ids(&[&a, &c])), "round after turning shuffle on");
        let grown = edited(&mixed, &|s| s.entries.insert(0, d.clone()));
        expect(slot(&grown, now) == Some(before.clone()), "adding while shuffled changed the slot");
        expect(set(upcoming(&grown, 3)) == set(ids(&[&a, &c, &d])), "round after adding while shuffled");
        let reversed = edited(&grown, &|s| s.entries.reverse());
        expect(slot(&reversed, now) == Some(before.clone()), "reordering while shuffled changed the slot");
        let next = upcoming(&grown, 1);
        let shrunk = edited(&grown, &|s| s.entries.retain(|e| e.id != b.id));
        expect(slot(&shrunk, now) == Some(before.clone()) && upcoming(&shrunk, 1) == next, "removing the current entry while shuffled");
        expect(set(upcoming(&shrunk, 3)) == set(ids(&[&a, &c, &d])), "round after removing the current entry while shuffled");
        let pair = edited(&mixed, &|s| { s.entries.remove(0); });
        expect(slot(&pair, now) == Some(before.clone()) && upcoming(&pair, 1) == ids(&[&c]), "two entries left while shuffled");
        let sorted = edited(&grown, &|s| s.shuffle = false);
        expect(slot(&sorted, now) == Some(before.clone()) && upcoming(&sorted, 2) == ids(&[&c, &d]), "turning shuffle off");

        // two shuffled entries alternate from whichever is current, however they came to be two
        for (current, other) in [(&a, &b), (&b, &a)] {
            let alternates = |s: &WallpaperSchedule, what: &str, expect: &mut dyn FnMut(bool, &str)| {
                expect(slot(s, now).map(|x| x.entry.id) == Some(current.id.clone()), &format!("{what}: the current entry changed"));
                let want: Vec<String> = (0..40).map(|i| if i % 2 == 0 { other.id.clone() } else { current.id.clone() }).collect();
                expect(upcoming(s, 40) == want, &format!("{what}: doesn't alternate"));
            };
            let mut two = r.clone();
            two.entries = vec![a.clone(), b.clone()];
            two.shift = if current.id == a.id { 0 } else { 1 };
            let on = edited(&two, &|s| s.shuffle = true);
            alternates(&on, "shuffling two", &mut expect);
            alternates(&edited(&on, &|s| s.entries.reverse()), "reordering two shuffled", &mut expect);
            alternates(&edited(&on, &|s| s.interval_minutes = 5.0), "a new interval for two shuffled", &mut expect);
            alternates(&edited(&edited(&on, &|s| s.shuffle = false), &|s| s.shuffle = true), "shuffling two again", &mut expect);
            let three = edited(&on, &|s| s.entries.insert(1, c.clone()));
            alternates(&edited(&three, &|s| { s.entries.remove(1); }), "down to two shuffled", &mut expect);
            let one = edited(&on, &|s| s.entries = vec![current.clone()]);
            expect(slot(&one, now) == slot(&on, now) && upcoming(&one, 2) == ids(&[current, current]), "down to one shuffled");
            alternates(&edited(&one, &|s| s.entries = vec![a.clone(), b.clone()]), "back to two shuffled", &mut expect);
            let gone = edited(&three, &|s| s.entries = vec![c.clone(), other.clone()]);
            let after = upcoming(&gone, 40);
            expect(slot(&gone, now) == slot(&three, now) && after.first() == upcoming(&three, 1).first()
                   && after.windows(2).all(|w| w[0] != w[1]), "removing the current entry, down to two shuffled");
            let last = edited(&on, &|s| s.entries = vec![other.clone()]);
            expect(slot(&last, now) == slot(&on, now) && upcoming(&last, 2) == ids(&[other, other]),
                   "removing the current entry, down to one shuffled");
        }
        let mut started = BTreeSet::new();
        for second in 0..2 {
            let on = now + second as f64;
            let off = WallpaperSchedule { entries: vec![a.clone(), b.clone()], shuffle: true, ..Default::default() };
            let mut s = off.clone();
            s.enabled = true;
            s = s.continued(&off, on);
            let shown: Vec<String> = (0..40).map(|i| slot(&s, on + i as f64 * 3600.0).unwrap().entry.id).collect();
            started.insert(shown[0].clone());
            expect(shown.windows(2).all(|w| w[0] != w[1]), "turning on two shuffled: doesn't alternate");
        }
        expect(started == set(ids(&[&a, &b])), "turning on two shuffled always starts with the same one");

        let unrelated: [&dyn Fn(&mut WallpaperSchedule); 5] = [
            &|s| s.anchor -= 1200.0, &|s| s.fade_seconds = 2.0, &|s| { s.enabled = false; s.entries.remove(0); },
            &|s| { s.mode = Mode::Timed; s.entries.remove(0); }, &|s| s.entries.clear()];
        for edit in unrelated {
            let mut s = grown.clone();
            edit(&mut s);
            expect(s.continued(&grown, now) == s, "an unrelated edit moved the rotation");
        }
        let skipped = edited(&held, &|s| s.anchor -= before.next.unwrap() - now + 0.1);
        expect(slot(&skipped, now).map(|x| x.entry.id) == Some(a.id.clone()) && upcoming(&skipped, 1) == ids(&[&d]),
               "Next Now after removing the current entry");

        for s in [&r, &held, &grown, &shrunk] {
            expect(WallpaperSchedule::decode(&serde_json::to_string(s).unwrap()).as_ref() == Some(s), "saving and loading changed the schedule");
        }
        let older = WallpaperSchedule::decode(r#"{"enabled": true, "anchor": 0}"#).unwrap();
        expect(older.enabled && older.shift == 0 && older.removed.is_none() && older.anchor == 0.0, "an older save");

        let (mut off, mut times, mut empty) = (held.clone(), r.clone(), r.clone());
        off.enabled = false;
        off.removed = Some(Removed { entry: b.clone(), step: 0 });
        times.mode = Mode::Timed;
        empty.entries.clear();
        for (what, old) in [("turning on", &off), ("leaving set times", &times), ("the first entry", &empty)] {
            for shuffle in [false, true] {
                let s = edited(old, &|s| {
                    s.enabled = true;
                    s.mode = Mode::Rotate;
                    s.entries = vec![a.clone(), b.clone(), c.clone()];
                    s.shuffle = shuffle;
                });
                let sl = slot(&s, now).unwrap();
                expect((sl.next.unwrap() - now - 1800.0).abs() <= 1.0, &format!("{what}: not a full interval"));
                expect(shuffle || sl.entry.id == a.id, &format!("{what}: not the first entry"));
                let mut all = upcoming(&s, 2);
                all.push(sl.entry.id);
                expect(set(all) == set(ids(&[&a, &b, &c])), &format!("{what}: not a whole round"));
            }
        }
        assert!(failures.is_empty(), "{}", failures.join("\n"));
    }

    /// The timed rules of the Mac's ScheduleCheck.swift, on a fixed offset (the Mac's calendar
    /// adapter and daylight saving stay there).
    #[test]
    fn schedule_check_timed() {
        let cal = FixedOffset(-5.0 * 3600.0);
        let date = |y, m, d, h: i64, min: i64| cal.start(days_from_civil(y, m, d), h * 60 + min).unwrap();
        let entry = |k, minute, weekdays: &[i64]| ScheduleEntry {
            minute, weekdays: weekdays.iter().copied().collect(), ..ScheduleEntry::new(ScheduleTarget::Scene { kind: k })
        };
        let every: Vec<i64> = (1..=7).collect();
        let morning = entry(SceneKind::Galaxy, 7 * 60, &every);
        let evening = entry(SceneKind::Comet, 19 * 60 + 30, &every);
        let weekend = entry(SceneKind::Pulsar, 10 * 60, &[1, 7]);
        let t = WallpaperSchedule { mode: Mode::Timed, entries: vec![morning.clone(), evening.clone(), weekend.clone()], ..Default::default() };
        let id = |at: f64| t.slot(at, &cal).map(|s| s.entry.id);
        // 2026-11-16 is a Monday
        assert_eq!(id(date(2026, 11, 16, 6, 0)), Some(evening.id.clone()), "before 7 keeps last night's");
        assert_eq!(id(date(2026, 11, 16, 7, 0)), Some(morning.id.clone()), "7:00 switches to morning");
        assert_eq!(id(date(2026, 11, 16, 12, 0)), Some(morning.id.clone()), "noon is still morning");
        assert_eq!(id(date(2026, 11, 16, 20, 0)), Some(evening.id.clone()), "evening");
        assert_eq!(t.slot(date(2026, 11, 16, 12, 0), &cal).unwrap().next, Some(date(2026, 11, 16, 19, 30)), "timed next");
        // Saturday 2026-11-21: morning at 7, the weekend entry from 10
        assert_eq!(id(date(2026, 11, 21, 11, 0)), Some(weekend.id.clone()), "weekend entry");
        assert_eq!(id(date(2026, 11, 23, 8, 0)), Some(morning.id.clone()), "weekday after a weekend");
        // a key per start: the same entry on two days switches twice
        assert_ne!(t.slot(date(2026, 11, 16, 8, 0), &cal).unwrap().key, t.slot(date(2026, 11, 17, 8, 0), &cal).unwrap().key);

        // a single weekly entry holds all week, and an empty schedule picks nothing
        let only = WallpaperSchedule { mode: Mode::Timed, entries: vec![entry(SceneKind::Galaxy, 9 * 60, &[4])], ..Default::default() };
        assert_eq!(only.slot(date(2026, 11, 16, 12, 0), &cal).map(|s| s.entry.id), Some(only.entries[0].id.clone()));
        assert_eq!(WallpaperSchedule::default().slot(date(2026, 11, 16, 12, 0), &cal), None);
    }

    /// The status line rules of the Mac's ScheduleCheck.swift, case for case. The cases about the
    /// Mac's own config model (its encoding, tilts, old saves) stay there.
    #[test]
    fn schedule_check_status() {
        use crate::config::ImageSettings;
        use crate::palette::rgb;

        let cal = FixedOffset(0.0);
        let now = 1_000_000.0;
        let preset = UserPreset::new("Dusk", WallpaperConfig::default());
        let a = ScheduleEntry::new(ScheduleTarget::Scene { kind: SceneKind::Galaxy });
        let p = ScheduleEntry::new(ScheduleTarget::Preset { id: preset.id.clone() });
        let plan = WallpaperSchedule { enabled: true, entries: vec![a, p], interval_minutes: 1440.0, anchor: now, ..Default::default() };
        struct Case {
            schedule: WallpaperSchedule,
            config: WallpaperConfig,
            presets: Vec<UserPreset>,
            focus: bool,
            last_slot: Option<String>,
            last_look: Option<WallpaperConfig>,
        }
        let mut failures: Vec<String> = Vec::new();
        let mut check = |what: &str, begins: &str, next: bool, entry: i64, change: &dyn Fn(&mut Case)| {
            let at = now + entry as f64 * 86_400.0 + 60.0;
            let mut look = WallpaperConfig::default();
            look.scene_image.insert("comet".into(), ImageSettings::of(&look));
            look.set_scene(if entry == 0 { SceneKind::Galaxy } else { SceneKind::BlackHole });
            let mut c = Case {
                schedule: plan.clone(), config: look.clone(), presets: vec![preset.clone()], focus: false,
                last_slot: Some(plan.slot(at, &cal).unwrap().key), last_look: Some(look),
            };
            change(&mut c);
            let state = ScheduleState {
                last_look: c.last_look.clone().zip(c.last_slot.clone()).map(|(config, slot)| LastLook { slot, config }),
                last_slot: c.last_slot.clone(),
            };
            let text = status(&c.schedule, &c.config, &c.presets, &state, c.focus, at, &cal);
            if !(text.starts_with(begins) && text.contains("Next switch") == next) {
                failures.push(format!("status, {what}: {text}"));
            }
        };
        let by_hand = "You changed the look after the last switch. Next switch: ";
        check("scene", "Now: Galaxy. Next switch: ", true, 0, &|_| {});
        check("preset", "Now: Dusk. Next switch: ", true, 1, &|_| {});
        check("off", "Off.", false, 0, &|c| {
            c.schedule.enabled = false;
            c.focus = true;
        });
        check("empty", "There is nothing to show yet.", false, 0, &|c| c.schedule.entries.clear());
        check("Focus", "A Focus filter selects the wallpaper now. The schedule starts again when the Focus filter stops.", false, 0, &|c| {
            c.focus = true;
            c.config.set_scene(SceneKind::Comet);
        });
        check("another scene", by_hand, true, 0, &|c| c.config.set_scene(SceneKind::Comet));
        check("the scene's settings", by_hand, true, 0, &|c| c.config.galaxy_arms += 1);
        check("the sky", by_hand, true, 0, &|c| c.config.nebula += 0.1);
        check("a preset's settings", by_hand, true, 1, &|c| c.config.bloom += 0.1);
        check("a color", by_hand, true, 1, &|c| c.config.palette.ring = rgb(0.1, 0.2, 0.3));

        // what isn't a change by hand
        check("the Mac's settings and place", "Now: Galaxy.", true, 0, &|c| {
            c.config.fps = 60;
            c.config.lock_screen_still = true;
            c.config.lock_screen_smooth = true;
            c.config.reduce_motion = crate::config::ReduceMotion::Still;
            c.config.home_from_device = true;
            c.config.home_latitude = 12.34;
            c.config.home_longitude = 56.78;
        });
        check("another scene's settings", "Now: Galaxy.", true, 0, &|c| {
            c.config.set_scene(SceneKind::Comet);
            c.config.comet_tail_length = 2.0;
            c.config.bloom = 1.0; // comet has its own image settings, so galaxy's stay
            c.config.set_scene(SceneKind::Galaxy);
            c.config.disk_size = 20.0;
            c.config.palette.receding = rgb(0.1, 0.2, 0.3);
        });
        check("Star Meets Black Hole's photon ring", by_hand, true, 0, &|c| {
            c.config.set_scene(SceneKind::TidalDisruption);
            c.last_look = Some(c.config.clone());
            c.config.photon_ring += 0.5;
        });
        let sky: [&dyn Fn(&mut WallpaperConfig); 16] = [
            &|c| c.star_density += 0.1, &|c| c.nebula += 0.1, &|c| c.galaxies = !c.galaxies, &|c| c.milky_way = !c.milky_way,
            &|c| c.sky_seed += 1, &|c| c.twinkles = crate::config::Frequency::Off, &|c| c.twinkle_brightness += 0.1,
            &|c| c.twinkle_speed += 0.1, &|c| c.pulsars = !c.pulsars, &|c| c.supernovae = crate::config::Frequency::Off,
            &|c| c.comets = crate::config::Frequency::Off,
            &|c| c.palette.nebula_a = rgb(0.0, 0.0, 1.0), &|c| c.palette.nebula_b = rgb(0.0, 0.0, 1.0),
            &|c| c.palette.galaxy = rgb(0.0, 0.0, 1.0), &|c| c.palette.star_warm = rgb(0.0, 0.0, 1.0),
            &|c| c.palette.star_cool = rgb(0.0, 0.0, 1.0)];
        for (i, edit) in sky.iter().enumerate() {
            for (scene, begins) in [(SceneKind::LiveEarth, "Now: Galaxy."), (SceneKind::Galaxy, by_hand)] {
                check(&format!("sky setting {i} on {}", scene.raw()), begins, true, 0, &|c| {
                    c.config.set_scene(scene);
                    c.last_look = Some(c.config.clone());
                    edit(&mut c.config);
                });
            }
        }
        check("the preset edited later", "Now: Dusk.", true, 1, &|c| c.presets[0].config.bloom += 0.5);
        check("the preset saved over with the look", "Now: Dusk.", true, 1, &|c| {
            c.config.bloom += 0.5;
            c.presets[0].config = c.config.clone();
        });
        check("a switch by an older version", "Now: Galaxy.", true, 0, &|c| {
            c.last_look = None;
            c.config.set_scene(SceneKind::Comet);
        });
        check("a switch about to happen", "Now: Galaxy.", true, 0, &|c| {
            c.last_slot = Some("another".into());
            c.config.set_scene(SceneKind::Comet);
        });

        // presets renamed or deleted, and entries removed
        let deleted = "You deleted the scheduled preset, so the wallpaper does not change. Next switch: ";
        check("renamed", "Now: Dawn. Next switch: ", true, 1, &|c| c.presets[0].name = "Dawn".into());
        check("deleted", deleted, true, 1, &|c| c.presets.clear());
        check("deleted before its switch", deleted, true, 1, &|c| {
            c.presets.clear();
            c.config.set_scene(SceneKind::Comet);
            c.last_look = Some(c.config.clone());
        });
        check("deleted, then changed", by_hand, true, 1, &|c| {
            c.presets.clear();
            c.config.set_scene(SceneKind::Comet);
        });
        let remove = |c: &mut Case| {
            let old = c.schedule.clone();
            c.schedule.entries.remove(0);
            c.schedule = c.schedule.continued(&old, now + 60.0);
        };
        check("removed", "Now: Galaxy (not in the schedule now). Next switch: ", true, 0, &remove);
        check("removed, then changed", by_hand, true, 0, &|c| {
            remove(c);
            c.config.set_scene(SceneKind::Comet);
        });
        check("removed before it showed", "You removed the scheduled look before it showed. Next switch: ", true, 0, &|c| {
            remove(c);
            c.last_slot = Some("another".into());
        });
        assert!(failures.is_empty(), "{}", failures.join("\n"));
    }

    /// Scheduler.evaluate's rules beyond the core's own tests above: an entry removed before it
    /// could show isn't switched to, a schedule that's off does nothing, and the next look is at
    /// the next switch plus a moment.
    #[test]
    fn evaluate_skips_a_removed_entry_and_a_schedule_thats_off() {
        let cal = FixedOffset(0.0);
        let now = 1_000_000.0;
        let c = WallpaperConfig::default();
        let a = ScheduleEntry::new(ScheduleTarget::Scene { kind: SceneKind::Galaxy });
        let b = ScheduleEntry::new(ScheduleTarget::Scene { kind: SceneKind::Comet });
        let s = WallpaperSchedule { enabled: true, entries: vec![a, b], interval_minutes: 60.0, anchor: now, ..Default::default() };
        let mut cut = s.clone();
        cut.entries.remove(0);
        let cut = cut.continued(&s, now + 60.0);
        let mut state = ScheduleState::default();
        let e = evaluate(&cut, now + 60.0, &c, &[], &mut state, true, &cal);
        assert_eq!(e, Evaluation { switch: None, next: Some(now + 3600.2) });
        assert_eq!(state, ScheduleState::default(), "nothing recorded");

        let off = WallpaperSchedule { enabled: false, ..s.clone() };
        assert_eq!(evaluate(&off, now + 60.0, &c, &[], &mut state, true, &cal), Evaluation { switch: None, next: None });
        assert_eq!(state, ScheduleState::default());

        // the look already showing: recorded without a switch
        let mut galaxy = c.clone();
        galaxy.set_scene(SceneKind::Galaxy);
        let e = evaluate(&s, now + 60.0, &galaxy, &[], &mut state, true, &cal);
        assert!(e.switch.is_none());
        assert_eq!(state.last_slot, Some(s.slot(now + 60.0, &cal).unwrap().key));
        assert_eq!(state.look_for(state.last_slot.as_ref().unwrap()), Some(&galaxy));
    }

    #[test]
    fn turning_the_schedule_on_shows_the_current_entry_again() {
        let cal = FixedOffset(0.0);
        let now = 1_000_000.0;
        let mut galaxy = WallpaperConfig::default();
        galaxy.set_scene(SceneKind::Galaxy);
        let a = ScheduleEntry::new(ScheduleTarget::Scene { kind: SceneKind::Galaxy });
        let on = WallpaperSchedule { enabled: true, entries: vec![a], anchor: now, ..Default::default() };
        let off = WallpaperSchedule { enabled: false, ..on.clone() };
        let mut state = ScheduleState::default();
        evaluate(&on, now, &galaxy, &[], &mut state, true, &cal);
        let shown = state.clone();
        assert!(shown.last_slot.is_some());

        // any other edit, turning it off included, keeps the slot, so it doesn't switch again
        for (old, new) in [(&on, &on), (&on, &off), (&off, &off)] {
            state.schedule_changed(old, new);
            assert_eq!(state, shown);
        }
        // turning it on forgets the slot (the look stays, but is never compared without it)
        state.schedule_changed(&off, &on);
        assert_eq!(state, ScheduleState { last_slot: None, ..shown.clone() });
        let mut comet = galaxy.clone();
        comet.set_scene(SceneKind::Comet);
        let e = evaluate(&on, now + 60.0, &comet, &[], &mut state, true, &cal);
        assert_eq!(e.switch.map(|sw| sw.config.scene), Some(SceneKind::Galaxy));
        assert_eq!(state.last_slot, shown.last_slot);
    }

    #[test]
    fn state_decodes_leniently() {
        let mut c = WallpaperConfig::default();
        c.set_scene(SceneKind::Comet);
        let text = serde_json::to_string(&ScheduleState { last_slot: Some("k".into()), last_look: Some(LastLook { slot: "k".into(), config: c.clone() }) }).unwrap();
        assert_eq!(ScheduleState::decode(&text).unwrap().look_for("k"), Some(&c));
        assert_eq!(ScheduleState::decode("{}"), Some(ScheduleState::default()));
        // a look that doesn't read is left out alone
        let s = ScheduleState::decode(r#"{"lastSlot": "k", "lastLook": {"slot": "k"}}"#).unwrap();
        assert_eq!((s.last_slot.as_deref(), s.last_look), (Some("k"), None));
        assert_eq!(ScheduleState::decode("[]"), None);
        assert_eq!(ScheduleState::decode("not json"), None);
    }
}
