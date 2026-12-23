//! He speaks through the radio. The player's own remarks are silenced while he is a Transformer, and on the same occasions a line from the
//! user's voice pack is played instead. GTA does not tell a script what someone is about to say, so the occasions are found here.
use crate::natives::{Natives, World, f, hash as h, i, joaat};
use crate::radio::Speaker;
use glam::Vec3;
use std::collections::{HashMap, HashSet, VecDeque};
use std::path::{Component, Path, PathBuf};

/// An occasion: its name in the pack, how much it matters (more cuts off less), and for how long it is not worth another remark (s).
/// Which ones count, how often and how strong a knock has to be is chosen here **[guessed; GTA's own chances are not known]**.
const OCCASIONS: [(&str, u8, f64); 24] = [
    ("vehicle_on_fire", 6, 30.), ("vehicle_flipped", 5, 8.), ("arrested", 5, 20.), ("crash_generic_interrupt", 5, 12.),
    ("crash_car", 4, 6.), ("crash_generic", 4, 6.), ("car_hit_ped", 4, 6.), ("get_wanted_level", 4, 10.),
    ("vehicle_collide_bird_generic", 4, 8.), ("vehicle_collide_deer", 4, 8.), ("vehicle_collide_dog", 4, 8.), ("vehicle_collide_horse", 4, 8.),
    ("vehicle_collide_offroad_animal_generic", 4, 8.), ("vehicle_collide_onroad_animal_generic", 4, 8.),
    ("vehicle_jump", 3, 12.), ("near_miss_vehicle", 3, 15.), ("police_pursuit_false_alarm", 3, 10.), ("start_car_panic", 3, 45.),
    ("chased_by_police", 2, 20.), ("cant_lose_enemy", 2, 30.), ("spot_police", 2, 120.),
    ("generic_out_of_my_way", 2, 8.), ("hurry_up", 2, 8.), ("radio", 1, 20.),
];
/// One name in the table for all that is said about the radio.
const RADIO: [&str; 5] = ["listen_to_radio", "radio_dislike", "radio_like", "turn_radio_off", "turn_radio_on"];
const BIRDS: [&str; 6] = ["a_c_crow", "a_c_seagull", "a_c_pigeon", "a_c_cormorant", "a_c_chickenhawk", "a_c_hen"];
const DOGS: [&str; 8] = ["a_c_rottweiler", "a_c_husky", "a_c_retriever", "a_c_shepherd", "a_c_poodle", "a_c_pug", "a_c_westy", "a_c_chop"];
/// GTA's number for "the radio is off".
const OFF: i32 = 255;
/// Speed lost within a tenth of a second (m/s): a knock, and a crash. Full braking costs about 1.5.
const KNOCK: f32 = 5.;
const CRASH: f32 = 11.;

fn occasion(event: &str) -> Option<(usize, u8, f64)> {
    let name = if RADIO.contains(&event) { "radio" } else { event };
    OCCASIONS.iter().position(|o| o.0 == name).map(|k| (k, OCCASIONS[k].1, OCCASIONS[k].2))
}
#[derive(Clone, Debug)]
pub struct Line { pub event: String, pub angry: bool, pub file: PathBuf, pub seconds: f64 }
/// The pack's `manifest.json`. Lines for a passenger, a race or a drunk are left out: nothing here ever asks for them.
pub fn lines(folder: &Path, manifest: &str) -> Result<Vec<Line>, String> {
    let list: serde_json::Value = serde_json::from_str(manifest.trim_start_matches('\u{feff}')).map_err(|e| e.to_string())?;
    let lines: Vec<Line> = list.as_array().ok_or("not a list")?.iter().filter_map(|l| {
        let path = Path::new(l["path"].as_str()?);
        // Only what lies in the pack's own folder.
        if !path.components().all(|c| matches!(c, Component::Normal(_))) { return None }
        let (event, mood) = (l["event"].as_str()?, l["mood"].as_str()?);
        occasion(event)?;
        if mood != "normal" && mood != "angry" { return None }
        let seconds = l["duration_ms"].as_f64().filter(|v| (50. ..30_000.).contains(v))? / 1000.;
        Some(Line { event: event.into(), angry: mood == "angry", file: folder.join(path), seconds })
    }).collect();
    if lines.is_empty() { Err("no line in it can be used".into()) } else { Ok(lines) }
}

/// Someone or something beside the car.
struct Near { id: i32, car: bool, model: u64, human: bool, at: Vec3, away: f32, along: Option<f32> }
/// What the car has been through.
struct Drive {
    id: i32,
    since: f64,
    speeds: VecDeque<(f64, Vec3)>,
    /// Hit or crashed last.
    knocked: f64,
    air: Option<f64>,
    jumped: bool,
    over: Option<f64>,
    flipped: bool,
    /// Milliseconds since GTA last counted a person hit.
    person: i32,
    /// Someone went by very close: said only if it stays at that.
    close: Option<f64>,
    horn: Option<f64>,
    station: Option<(i32, f64)>,
    judged: bool,
}
pub struct Voice {
    lines: Vec<Line>,
    speaker: Box<dyn Speaker>,
    /// Whose own voice is off.
    ped: i32,
    /// The line being said: until when, and how much it matters.
    until: f64,
    weight: u8,
    said: [f64; OCCASIONS.len()],
    /// The lines used lately, so that none comes back soon.
    used: VecDeque<usize>,
    chance: u64,
    drive: Option<Drive>,
    near: Vec<Near>,
    looked: u32,
    struck: HashSet<i32>,
    crashes: VecDeque<f64>,
    stars: i32,
    wanted: f64,
    /// When the next remark about the chase is due.
    chase: f64,
    /// Police seen lately, and when.
    police: HashMap<i32, f64>,
    /// The newest occasion, said or not, and when GTA itself last made him speak.
    last: (&'static str, f64),
    own: f64,
    pub notes: Vec<String>,
}
impl Voice {
    pub fn new(lines: Vec<Line>, speaker: Box<dyn Speaker>) -> Self {
        Self {
            lines, speaker, ped: 0, until: 0., weight: 0, said: [f64::MIN; OCCASIONS.len()], used: VecDeque::new(), chance: 0x9e37_79b9_7f4a_7c15, drive: None, near: vec![], looked: 0,
            struck: HashSet::new(), crashes: VecDeque::new(), stars: 0, wanted: 0., chase: 0., police: HashMap::new(), last: ("", f64::MIN), own: f64::MIN, notes: vec![],
        }
    }
    pub fn begin(&mut self, n: &Natives, ped: i32, now: f64) {
        self.ped = ped;
        self.chance ^= now.to_bits();
        (self.stars, self.wanted, self.until) = (n.call(h::GET_PLAYER_WANTED_LEVEL, &[player(n)]), now, now);
        (self.drive, self.chase) = (None, now + 15.);
        self.near.clear();
        self.said = [f64::MIN; OCCASIONS.len()];
        if self.speaker.works() { n.call(h::DISABLE_PED_PAIN_AUDIO, &[i(ped), 1]); }
    }
    /// The player has his own voice again. Safe to call twice.
    pub fn end(&mut self, n: &Natives) {
        self.quiet(0.);
        if self.ped != 0 && n.exists(self.ped) { n.call(h::DISABLE_PED_PAIN_AUDIO, &[i(self.ped), 0]); }
        (self.ped, self.drive) = (0, None);
    }
    /// The game stands still.
    pub fn quiet(&mut self, now: f64) {
        if self.until > now { self.speaker.stop(); self.until = now }
    }
    /// 0 to 1.
    fn dice(&mut self) -> f32 {
        self.chance ^= self.chance << 13;
        self.chance ^= self.chance >> 7;
        self.chance ^= self.chance << 17;
        (self.chance >> 40) as f32 / (1u64 << 24) as f32
    }
    /// One frame. `car`: GTA's car, while he is one.
    pub fn watch(&mut self, n: &Natives, car: Option<i32>, at: Vec3, now: f64) {
        self.notes.extend(self.speaker.notes());
        if !self.speaker.works() {
            // Better his own voice than none.
            if self.ped != 0 { n.call(h::DISABLE_PED_PAIN_AUDIO, &[i(self.ped), 0]); self.ped = 0; }
            return;
        }
        let mut found = vec![];
        self.police(n, now, &mut found);
        match car.filter(|c| n.exists(*c)) {
            Some(id) => self.drives(n, id, now, &mut found),
            None => {
                self.drive = None;
                if self.looked % 30 == 0 { self.look(n, 0, at, now) }
            }
        }
        self.looked = self.looked.wrapping_add(1);
        // What matters most is said, the rest is forgotten: nothing waits its turn.
        found.sort_by_key(|e| std::cmp::Reverse(occasion(e).map_or(0, |o| o.1)));
        for event in &found { if self.say(n, event, now, false) { break } }
        if let Some(e) = found.first() { self.last = (e, now) }
        // What GTA would have him say. A few thousandths of a second of it may still be heard.
        if self.ped != 0 && n.is(h::IS_AMBIENT_SPEECH_PLAYING, &[i(self.ped)]) {
            n.call(h::STOP_CURRENT_PLAYING_AMBIENT_SPEECH, &[i(self.ped)]);
            if now - self.own > 1. {
                let (event, when) = self.last;
                let known = now - when < 1.5;
                // GTA finds it worth a remark: then it is.
                let spoken = known && self.until <= now && self.say(n, event, now, true);
                self.notes.push(format!("GTA's own remark is silenced ({}{})", if known { event } else { "occasion unknown" }, if spoken { ", answered" } else { "" }));
            }
            self.own = now;
        }
    }
    /// The police have tried to take him.
    pub fn arrest(&mut self, n: &Natives, now: f64) { if self.ped != 0 { self.say(n, "arrested", now, false); } }

    fn say(&mut self, n: &Natives, event: &str, now: f64, urged: bool) -> bool {
        let Some((k, weight, rest)) = occasion(event) else { return false };
        if !urged && now - self.said[k] < rest { return false }
        if now < self.until && weight <= self.weight { return false }
        // Small talk leaves a little air.
        if !urged && weight < 3 && now - self.until < 3. { return false }
        // Never over the story's people or the telephone.
        if n.is(h::IS_SCRIPTED_CONVERSATION_ONGOING, &[]) || n.is(h::IS_MOBILE_PHONE_CALL_ONGOING, &[]) { return false }
        let angry = self.stars >= 3 || self.crashes.iter().filter(|t| now - **t < 20.).count() >= 3;
        let all = |mood: bool| self.lines.iter().enumerate().filter(move |(_, l)| l.event == event && l.angry == mood).map(|(k, _)| k).collect::<Vec<_>>();
        let mut pool = if angry { all(true) } else { vec![] };
        if pool.is_empty() { pool = all(false) }
        if pool.is_empty() { return false }
        // The half of them that was heard last has a rest.
        let mut fresh = pool.clone();
        for old in self.used.iter().rev().filter(|u| pool.contains(u)).take(pool.len() / 2) { fresh.retain(|k| k != old) }
        let pick = fresh[(self.dice() * fresh.len() as f32) as usize % fresh.len()];
        self.used.retain(|u| *u != pick);
        self.used.push_back(pick);
        let line = &self.lines[pick];
        self.speaker.play(&line.file);
        self.notes.push(format!("he says {} ({event}{})", line.file.file_stem().unwrap_or_default().to_string_lossy(), if line.angry { ", angry" } else { "" }));
        (self.until, self.weight, self.said[k]) = (now + line.seconds, weight, now);
        true
    }
    fn police(&mut self, n: &Natives, now: f64, found: &mut Vec<&'static str>) {
        let stars = n.call(h::GET_PLAYER_WANTED_LEVEL, &[player(n)]);
        if stars > 0 && self.stars == 0 {
            found.push("get_wanted_level");
            (self.wanted, self.chase) = (now, now + 12.);
        }
        if stars == 0 && self.stars > 0 { found.push("police_pursuit_false_alarm") }
        self.stars = stars;
        if stars > 0 && now > self.chase && self.police.values().any(|t| now - t < 3.) {
            found.push(if now - self.wanted > 45. && self.dice() < 0.4 { "cant_lose_enemy" } else { "chased_by_police" });
            self.chase = now + 18. + 14. * f64::from(self.dice());
        }
    }
    /// Who is around: people and vehicles near `at`, and the police further off.
    fn look(&mut self, n: &Natives, own: i32, at: Vec3, now: f64) {
        let old: HashMap<i32, Option<f32>> = self.near.iter().map(|o| (o.id, o.along)).collect();
        self.near.clear();
        let mut police = vec![];
        for world in [World::People, World::Cars] {
            for id in n.all(world) {
                if id == own || id == self.ped || !n.exists(id) { continue }
                let p = n.vector(h::GET_ENTITY_COORDS, &[i(id), 1]);
                let away = p.distance(at);
                if !p.is_finite() || away > 45. { continue }
                let car = world == World::Cars;
                if !car && n.is(h::IS_PED_IN_ANY_VEHICLE, &[i(id), 0]) {
                    if n.is(h::IS_PED_IN_ANY_POLICE_VEHICLE, &[i(id)]) && !n.is(h::IS_ENTITY_DEAD, &[i(id), 0]) { police.push(id) }
                    continue;
                }
                // On foot nothing else is needed.
                if own == 0 { continue }
                let model = n.call(h::GET_ENTITY_MODEL, &[i(id)]) as u32 as u64;
                self.near.push(Near { id, car, model, human: car || n.is(h::IS_PED_HUMAN, &[i(id)]), at: p, away, along: old.get(&id).copied().flatten() });
            }
        }
        self.near.sort_by(|a, b| a.away.total_cmp(&b.away));
        self.near.truncate(40);
        // Seen for the first time in a while, and nobody is after him.
        let new = police.iter().any(|id| self.police.get(id).is_none_or(|t| now - t > 60.));
        for id in police { self.police.insert(id, now); }
        self.police.retain(|_, t| now - *t < 120.);
        if new && self.stars == 0 { self.say(n, "spot_police", now, false); }
        self.struck.retain(|id| n.exists(*id));
    }
    fn drives(&mut self, n: &Natives, id: i32, now: f64, found: &mut Vec<&'static str>) {
        let c = i(id);
        let at = n.vector(h::GET_ENTITY_COORDS, &[c, 1]);
        let v = n.vector(h::GET_ENTITY_VELOCITY, &[c]);
        if !at.is_finite() || !v.is_finite() { return }
        if self.drive.as_ref().is_none_or(|d| d.id != id) {
            if self.stars > 0 { found.push("start_car_panic") }
            self.drive = Some(Drive { id, since: now, speeds: VecDeque::new(), knocked: f64::MIN, air: None, jumped: false, over: None, flipped: false, person: 0, close: None, horn: None, station: None, judged: true });
            self.looked = 0;
        }
        let me = player(n);
        let hit = n.call(h::GET_TIME_SINCE_PLAYER_HIT_PED, &[me]);
        let fresh = self.drive.as_mut().is_some_and(|d| { let was = std::mem::replace(&mut d.person, hit); (0..300).contains(&hit) && (hit < was || was < 0) });
        // Whom he hit has to be known at once.
        if fresh || self.looked % 10 == 0 { self.look(n, id, at, now) }
        let toss = [self.dice(), self.dice()];
        let Some(d) = &mut self.drive else { return };
        // A knock: his speed over the ground has changed more than wheels can do.
        d.speeds.push_back((now, v.with_z(0.)));
        while d.speeds.len() > 2 && now - d.speeds[1].0 > 0.1 { d.speeds.pop_front(); }
        let (then, before) = d.speeds[0];
        let lost = v.with_z(0.).distance(before);
        // GTA sets him going when he becomes the car.
        if now - d.since > 0.5 && now - then < 0.4 && lost > KNOCK && now - d.knocked > 0.6 {
            d.knocked = now;
            self.crashes.push_back(now);
            while self.crashes.len() > 8 { self.crashes.pop_front(); }
            let vehicle = (0..500).contains(&n.call(h::GET_TIME_SINCE_PLAYER_HIT_VEHICLE, &[me]));
            // In the middle of something else he only gets a word out.
            if lost > CRASH && now < self.until && self.weight < 4 { found.push("crash_generic_interrupt") }
            found.push(if lost > CRASH || !vehicle { "crash_car" } else { "crash_generic" });
        }
        // Someone was hit: whom, is seen from who is nearest.
        // Where he is going, which is not always where he points.
        let ahead = if v.length() > 5. { v.normalize() } else { n.rotation(id) * Vec3::Y };
        let mut beast = None;
        let (mut person, mut animal) = (false, false);
        for o in self.near.iter_mut().filter(|o| o.away < 30.) {
            if !n.exists(o.id) { continue }
            o.at = n.vector(h::GET_ENTITY_COORDS, &[i(o.id), 1]);
            o.away = o.at.distance(at);
            let to = o.at - at;
            if !o.car {
                if o.away > 7. { continue }
                if o.human { person |= o.away < 5.; continue }
                animal = true;
                if (fresh && o.away < 5. || n.is(h::HAS_ENTITY_BEEN_DAMAGED_BY_ENTITY, &[i(o.id), c, 1])) && self.struck.insert(o.id) { beast = Some((o.model, o.at)) }
                continue;
            }
            // Side by side for a moment, a hand's breadth apart, at speed.
            let along = to.dot(ahead);
            let past = o.along.replace(along).is_some_and(|b| b * along <= 0.);
            let aside = (to - ahead * along).with_z(0.).length();
            let quick = (n.vector(h::GET_ENTITY_VELOCITY, &[i(o.id)]) - v).length();
            if past && v.length() > 12. && quick > 18. && (1.2..3.).contains(&aside) && to.z.abs() < 2. { d.close = Some(now) }
        }
        if let Some((model, p)) = beast {
            let is = |names: &[&str]| names.iter().any(|m| joaat(m) == model);
            found.push(if is(&BIRDS) { "vehicle_collide_bird_generic" } else if is(&DOGS) { "vehicle_collide_dog" } else if is(&["a_c_deer"]) { "vehicle_collide_deer" }
                else if is(&["a_c_horse"]) { "vehicle_collide_horse" } else if n.is(h::IS_POINT_ON_ROAD, &[f(p.x), f(p.y), f(p.z), 0]) { "vehicle_collide_onroad_animal_generic" } else { "vehicle_collide_offroad_animal_generic" });
        } else if fresh && (person || !animal) { found.push("car_hit_ped") }
        if let Some(t) = d.close && now - t > 0.35 {
            d.close = None;
            if t - d.knocked > 1. && d.knocked < t { found.push("near_miss_vehicle") }
        }
        // In the air, and on his roof.
        if n.is(h::IS_ENTITY_IN_AIR, &[c]) {
            let since = *d.air.get_or_insert(now);
            if now - since > 0.8 && !d.jumped && v.length() > 10. { d.jumped = true; found.push("vehicle_jump") }
        } else { (d.air, d.jumped) = (None, false) }
        if n.is(h::IS_ENTITY_UPSIDEDOWN, &[c]) {
            let since = *d.over.get_or_insert(now);
            if now - since > 0.5 && !d.flipped { d.flipped = true; found.push("vehicle_flipped") }
        } else { (d.over, d.flipped) = (None, false) }
        if n.is(h::IS_ENTITY_ON_FIRE, &[c]) { found.push("vehicle_on_fire") }
        // The horn means someone.
        if n.is(h::IS_PLAYER_PRESSING_HORN, &[me]) {
            let since = *d.horn.get_or_insert(now);
            if now - since > 0.25 && since > 0. {
                d.horn = Some(0.);
                let before_him = |o: &&Near| { let to = o.at - at; let along = to.dot(ahead); (0. ..18.).contains(&along) && (to - ahead * along).with_z(0.).length() < 4. };
                if let Some(o) = self.near.iter().find(before_him) {
                    if !o.car { found.push("generic_out_of_my_way") } else if n.vector(h::GET_ENTITY_VELOCITY, &[i(o.id)]).length() < 3. { found.push("hurry_up") }
                }
            }
        } else { d.horn = None }
        // The radio: only what the driver does with it. What is on when he gets in does not count.
        let tuned = n.call(h::GET_PLAYER_RADIO_STATION_INDEX, &[]);
        if now - d.since > 4. {
            match d.station {
                None => d.station = Some((tuned, now)),
                Some((was, since)) if was != tuned => {
                    (d.station, d.judged) = (Some((tuned, now)), tuned == OFF);
                    if was == OFF { found.push("turn_radio_on") } else if tuned == OFF { found.push("turn_radio_off") } else if now - since < 6. && toss[0] < 0.6 { found.push("radio_dislike"); }
                }
                Some((_, since)) if !d.judged && now - since > 6. => {
                    d.judged = true;
                    if toss[0] < 0.7 { found.push(if toss[1] < 0.6 { "radio_like" } else { "listen_to_radio" }) }
                }
                _ => {}
            }
        }
    }
}
fn player(n: &Natives) -> u64 { n.call(h::PLAYER_ID, &[]) as u32 as u64 }
