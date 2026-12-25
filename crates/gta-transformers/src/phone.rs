//! An app on GTA's own telephone, to choose who he is. The phone stays GTA's: it opens it, moves over its home screen, starts the app and goes back
//! from it. Only the picture in the free ninth place and the list inside the app are ours.
//!
//! Where the phone's scripts keep their state was read from the scripts of version 1.0.1158.16 **[measured]**; it moves with every version.
//! So nothing is touched before the marks around it are found. Without them there is no app, and the keys do the same.
use crate::natives::{Natives, hash as h, i, joaat};
use std::ffi::{CStr, CString};

/// What the player chose.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Choice { Be(usize), Normal }

/// Whether an app is being loaded: this bit of these flags.
const FLAGS: i32 = 9502;
const LOADING: i32 = 1 << 23;
/// The list of all apps, in each: the name's label, its place, the script's name, its hash, the icon, the page, whether it is on.
const APPS: i32 = 9509;
/// All three lists have room for this many, also the two of which the home screen shows nine **[measured in the game]**.
const ROOM: i32 = 37;
const APP_SIZE: i32 = 15;
/// Which app is in each of the nine places, and whether there is one.
const PLACES: i32 = 10065;
const TAKEN: i32 = 10103;
const PAGE: i32 = 10141;
/// The place that is lit up, the phone's picture, the name of its sounds, its state, and the app that was started.
const LIT: i32 = 21646;
const MOVIE: i32 = 21647;
const SOUNDS: i32 = 21655;
const STATE: i32 = 21667;
const STARTED: i32 = 21669;

/// The phone's states: put away; from here on it is up; its home screen; in an app.
const AWAY: i32 = 3;
const RISES: i32 = 4;
const HOME: i32 = 6;
const IN_APP: i32 = 7;

/// In Story Mode only one mission's tracker ever comes here.
const PLACE: i32 = 8;
/// A number no app of GTA's has, in Story Mode or Online.
const OURS: i32 = 22;
/// The script GTA is told to load for it. There is none: the plugin is the app.
const SCRIPT: &[u8; 15] = b"tf_transformers";
/// Two arrows after one another: the phone's own picture for playing again. For the list: a tick, and a person.
const ICON: i32 = 38;
const TICK: i32 = 48;
const PERSON: i32 = 25;
/// The phone's own views: the places, and a list with pictures.
const PLACES_VIEW: i32 = 1;
const LIST_VIEW: i32 = 13;

struct App {
    since: f64,
    /// Who was in the list, and who of them is on.
    rows: Vec<Choice>,
    on: Option<usize>,
    /// The phone was asked which line is lit up.
    asked: Option<(i32, f64)>,
}
#[derive(Default)]
pub struct Phone {
    app: Option<App>,
    /// It is in the player's hand: the buttons are the phone's.
    pub up: bool,
    /// What was last said about it, so that it is said once. When it came up, and whether it was drawn there since, or that said.
    told: String,
    rose: Option<f64>,
    drawn: bool,
    pub notes: Vec<String>,
}
impl Phone {
    /// Once a frame. `on`: who he is now. `names`: everybody.
    pub fn tick(&mut self, n: &Natives, now: f64, names: &[String], on: Option<usize>) -> Option<Choice> {
        self.up = n.call(h::GET_NUMBER_OF_THREADS_RUNNING_THE_SCRIPT_WITH_THIS_HASH, &[joaat("cellphone_flashhand")]) > 0;
        if !self.up || names.is_empty() || n.is(h::NETWORK_IS_SESSION_STARTED, &[]) { (self.app, self.rose, self.drawn) = (None, None, false); return None }
        let movie = n.global(MOVIE);
        if movie == 0 || !n.is(h::HAS_SCALEFORM_MOVIE_LOADED, &[i(movie)]) { self.app = None; return None }
        if !self.fits(n) { return None }
        match n.global(STATE) {
            RISES..=HOME => { self.app = None; self.place(n, movie); self.missing(n, now); None }
            IN_APP if n.global(STARTED) == OURS => self.run(n, movie, now, names, on),
            _ => { self.app = None; None }
        }
    }
    fn tell(&mut self, what: String) { if self.told != what { self.told.clone_from(&what); self.notes.push(what) } }
    /// Whether everything is where it was in the version this was made for. Asked again every time: the memory is the story's, which can be loaded anew.
    fn fits(&mut self, n: &Natives) -> bool {
        let mut wrong = vec![];
        let sizes = [APPS, PLACES, TAKEN].map(|at| n.global(at));
        if sizes != [ROOM; 3] { wrong.push(format!("lists {sizes:?}")) }
        for (id, label, script) in [(0, "CELL_0", "appContacts"), (1, "CELL_1", "appTextMessage")] {
            let (l, s, hash) = (text(n, entry(id)), text(n, entry(id) + 5), n.global(entry(id) + 9) as u32);
            if l != label || s != script || hash != joaat(script) as u32 { wrong.push(format!("app {id} {l:?} {s:?} {hash:08x}")) }
        }
        let (sounds, state) = (text(n, SOUNDS), n.global(STATE));
        if !sounds.starts_with("Phone_SoundSet") { wrong.push(format!("sounds {sounds:?}")) }
        if !(0..=10).contains(&state) { wrong.push(format!("state {state}")) }
        if !wrong.is_empty() { self.tell(format!("the phone of this version of GTA is another one: no app on it, the keys still work ({})", wrong.join(", "))) }
        wrong.is_empty()
    }
    /// It has been up for a while, and nothing was drawn: why, for the log.
    fn missing(&mut self, n: &Natives, now: f64) {
        let since = *self.rose.get_or_insert(now);
        if self.drawn || now - since < 2. { return }
        // Once each time it is taken out.
        self.drawn = true;
        self.tell(format!("the phone: the app has no place on it (state {}, page {}, lit {}, places taken {:?}, in the ninth {})", n.global(STATE), n.global(PAGE), n.global(LIT), (1..10).map(|k| n.global(TAKEN + k)).collect::<Vec<_>>(), n.global(PLACES + 1 + PLACE)));
    }
    /// Into the free place of the home screen, each time the phone has drawn it anew.
    fn place(&mut self, n: &Natives, movie: i32) {
        // GTA has not drawn its own yet, shows another page, or needs the place itself.
        if n.global(TAKEN + 1) == 0 || n.global(PAGE) != 1 || n.global(TAKEN + 1 + PLACE) != 0 || !(0..=PLACE).contains(&n.global(LIT)) { return }
        let at = entry(OURS);
        let mut name = [0u8; 16];
        name[..SCRIPT.len()].copy_from_slice(SCRIPT);
        for (k, half) in name.chunks_exact(8).enumerate() { n.set_slot(at + 5 + k as i32, u64::from_le_bytes(half.try_into().expect("eight"))) }
        let hash = joaat(std::str::from_utf8(SCRIPT).expect("plain letters")) as u32 as i32;
        // In no place of its own accord: GTA would draw it with a name it does not know.
        for (k, v) in [(4, -99), (9, hash), (10, ICON), (11, 1), (12, 1), (13, 0), (14, 0)] { n.set_global(at + k, v) }
        n.set_global(PLACES + 1 + PLACE, OURS);
        n.set_global(TAKEN + 1 + PLACE, 1);
        say(n, movie, c"SET_DATA_SLOT", &[Num(PLACES_VIEW), Num(PLACE), Num(ICON), Num(0), Text("Transformers"), Num(255)]);
        say(n, movie, c"DISPLAY_VIEW", &[Num(PLACES_VIEW), Num(n.global(LIT))]);
        self.drawn = true;
        self.tell("the phone: the app is on it".into());
    }
    fn run(&mut self, n: &Natives, movie: i32, now: f64, names: &[String], on: Option<usize>) -> Option<Choice> {
        if self.app.is_none() {
            // It waits for a script; this is it.
            n.set_global(FLAGS, n.global(FLAGS) & !LOADING);
            let rows: Vec<Choice> = (0..names.len()).map(Choice::Be).chain(on.map(|_| Choice::Normal)).collect();
            say(n, movie, c"SET_DATA_SLOT_EMPTY", &[Num(LIST_VIEW)]);
            for (k, row) in rows.iter().enumerate() {
                let (icon, name) = match row { Choice::Be(who) => (if on == Some(*who) { TICK } else { PERSON }, names[*who].as_str()), Choice::Normal => (PERSON, "Back to normal") };
                say(n, movie, c"SET_DATA_SLOT", &[Num(LIST_VIEW), Num(k as i32), Num(icon), Text(name)]);
            }
            say(n, movie, c"DISPLAY_VIEW", &[Num(LIST_VIEW), Num(on.unwrap_or(0) as i32)]);
            say(n, movie, c"SET_HEADER", &[Text("Transformers")]);
            // Choose, back, and nothing in the middle.
            for (key, seen, icon) in [(2, 1, 2), (3, 1, 4), (1, 0, 1)] { say(n, movie, c"SET_SOFT_KEYS", &[Num(key), Num(seen), Num(icon)]) }
            self.tell(format!("the phone: the app is open, {} lines", rows.len()));
            self.app = Some(App { since: now, rows, on, asked: None });
            return None;
        }
        let app = self.app.as_mut()?;
        // He became someone else meanwhile, by a key: the list is drawn anew.
        if app.on != on { self.app = None; return None }
        if let Some((answer, since)) = app.asked {
            if !n.is(h::IS_SCALEFORM_MOVIE_METHOD_RETURN_VALUE_READY, &[i(answer)]) {
                if now - since > 1. { app.asked = None }
                return None;
            }
            app.asked = None;
            let line = n.call(h::GET_SCALEFORM_MOVIE_METHOD_RETURN_VALUE_INT, &[i(answer)]);
            let choice = usize::try_from(line).ok().and_then(|k| app.rows.get(k)).copied()?;
            sound(n, c"Menu_Accept");
            // As when the player puts it away.
            n.set_global(STATE, AWAY);
            self.app = None;
            return Some(choice).filter(|c| on.map(Choice::Be) != Some(*c));
        }
        // The press that opened it.
        if now - app.since < 0.2 { return None }
        let pressed = |controls: [u64; 2]| controls.iter().any(|c| n.is(h::IS_CONTROL_JUST_PRESSED, &[2, *c]) || n.is(h::IS_DISABLED_CONTROL_JUST_PRESSED, &[2, *c]));
        // The arrows and the mouse wheel. The phone's own numbers for up and down.
        for (controls, way) in [([172, 181], 1), ([173, 180], 3)] {
            if pressed(controls) { say(n, movie, c"SET_INPUT_EVENT", &[Num(way)]); sound(n, c"Menu_Navigate"); return None }
        }
        if pressed([176, 176]) {
            n.call(h::BEGIN_SCALEFORM_MOVIE_METHOD, &[i(movie), c"GET_CURRENT_SELECTION".as_ptr() as u64]);
            app.asked = Some((n.call(h::END_SCALEFORM_MOVIE_METHOD_RETURN_VALUE, &[]), now));
        }
        None
    }
}
fn entry(app: i32) -> i32 { APPS + 1 + app * APP_SIZE }
/// A short text among the globals: at most 16 letters here.
fn text(n: &Natives, at: i32) -> String {
    let bytes: Vec<u8> = (0..4).flat_map(|k| n.slot(at + k).to_le_bytes()).take_while(|c| *c != 0).collect();
    String::from_utf8_lossy(&bytes).into_owned()
}
enum Word<'a> { Num(i32), Text(&'a str) }
use Word::{Num, Text};
/// Tells the phone's picture something.
fn say(n: &Natives, movie: i32, what: &CStr, words: &[Word]) {
    if !n.is(h::BEGIN_SCALEFORM_MOVIE_METHOD, &[i(movie), what.as_ptr() as u64]) { return }
    for w in words {
        match w {
            Num(v) => { n.call(h::SCALEFORM_MOVIE_METHOD_ADD_PARAM_INT, &[i(*v)]); }
            Text(t) => {
                // The label of the phone's own for a text of one's own.
                n.call(h::BEGIN_TEXT_COMMAND_SCALEFORM_STRING, &[c"CELL_2000".as_ptr() as u64]);
                let t = CString::new(*t).unwrap_or_default();
                n.call(h::ADD_TEXT_COMPONENT_SUBSTRING_PLAYER_NAME, &[t.as_ptr() as u64]);
                n.call(h::END_TEXT_COMMAND_SCALEFORM_STRING, &[]);
            }
        }
    }
    n.call(h::END_SCALEFORM_MOVIE_METHOD, &[]);
}
fn sound(n: &Natives, name: &CStr) {
    let Ok(set) = CString::new(text(n, SOUNDS)) else { return };
    n.call(h::PLAY_SOUND_FRONTEND, &[i(-1), name.as_ptr() as u64, set.as_ptr() as u64, 1]);
}
