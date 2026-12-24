//! `GtaTransformers/config.ini`.
use tf_host::body::Body;

/// GTA's vehicle for one of them, its paint and its second colour.
#[derive(Clone, Debug, PartialEq)]
pub struct Look { pub car: String, pub paint: [u8; 3], pub stripes: [u8; 3] }
#[derive(Clone, Debug, PartialEq)]
pub struct Config {
    pub character: String,
    pub toggle: u32,
    /// The key for the next character.
    pub next: u32,
    /// What the file says about each of them, by name in small letters. The four below are the ones of `character`.
    pub looks: Vec<(String, Look)>,
    pub body: Body,
    /// GTA's model for his vehicle form; empty: the original's car and driving.
    pub car: String,
    pub paint: [u8; 3],
    /// Its second colour.
    pub stripes: [u8; 3],
    /// Not in the file: the pack says how far GTA's vehicle is ahead of his own, and a plane above it.
    pub ahead: f32,
    pub up: f32,
    pub map: String,
    /// He fights: his blows and shots hurt, and so do theirs. Without it nobody notices him.
    pub fight: bool,
    /// The original's sounds, and how loud, 0 to 1.
    pub sound: bool,
    pub volume: f32,
    /// An app on GTA's own telephone to choose who he is.
    pub phone: bool,
    /// He speaks through the radio, with the user's voice pack, instead of the player; and how loud, 0 to 1.
    pub voice: bool,
    pub voice_volume: f32,
    pub mouse: f32,
    pub stick: f32,
    pub invert: bool,
    /// Time in the air runs this much faster than in the original.
    pub jump: f32,
    /// Writes how long things take to the log.
    pub timing: bool,
}
impl Default for Config {
    fn default() -> Self {
        let look = |name: &str, car: &str, paint, stripes| (name.to_string(), Look { car: car.into(), paint, stripes });
        let looks = vec![look("bumblebee", "phoenix", [255, 170, 8], [12, 12, 12]), look("starscream", "raiju", [66, 80, 92], [30, 34, 40]), look("blackout", "cargobob5", [68, 80, 88], [40, 48, 54])];
        let Look { car, paint, stripes } = looks[0].1.clone();
        Self { character: "BumbleBee".into(), toggle: 0x78, next: 0x79, looks, body: Body::default(), car, paint, stripes, ahead: 0., up: 0., map: String::new(), fight: true, sound: true, volume: 0.5, voice: true, voice_volume: 0.7, phone: true, mouse: 1., stick: 1., invert: false, jump: 1.25, timing: true }
    }
}
impl Config {
    /// From now on he is this one.
    pub fn become_(&mut self, name: &str) {
        self.character = name.into();
        self.body = Body::of(name);
        let Look { car, paint, stripes } = self.looks.iter().find(|(n, _)| n.eq_ignore_ascii_case(name)).map_or(Look { car: String::new(), paint: [128; 3], stripes: [40; 3] }, |(_, l)| l.clone());
        (self.car, self.paint, self.stripes, self.ahead, self.up) = (car, paint, stripes, 0., 0.);
    }
    /// Unknown names and bad values are reported and skipped; the rest still counts.
    pub fn read(text: &str) -> (Self, Vec<String>) {
        let mut c = Self::default();
        let mut wrong = vec![];
        for line in text.lines().map(|l| l.trim_start_matches('\u{feff}').trim()).filter(|l| !l.is_empty() && !l.starts_with([';', '#', '['])) {
            let Some((name, value)) = line.split_once('=').map(|(n, v)| (n.trim().to_ascii_lowercase(), v.trim())) else {
                wrong.push(line.to_string());
                continue;
            };
            let yes = || match value.to_ascii_lowercase().as_str() { "yes" | "true" | "1" | "on" => Some(true), "no" | "false" | "0" | "off" => Some(false), _ => None };
            let number = || value.parse::<f32>().ok().filter(|v| (0.05..=20.).contains(v));
            // `car`, `paint` and `stripes` are BumbleBee's, who was here first; the others' have their names before them.
            let (who, what) = match name.rsplit_once('_') { Some((who, what @ ("car" | "paint" | "stripes"))) => (who, what), _ => ("bumblebee", name.as_str()) };
            if matches!(what, "car" | "paint" | "stripes") {
                if !c.looks.iter().any(|(n, _)| n == who) { c.looks.push((who.into(), Look { car: String::new(), paint: [128; 3], stripes: [40; 3] })) }
                let look = c.looks.iter_mut().find(|(n, _)| n == who).map(|(_, l)| l).expect("just put there");
                let colour = <[u8; 3]>::try_from(value.split([' ', ',']).filter(|v| !v.is_empty()).map_while(|v| v.parse().ok()).collect::<Vec<u8>>()).ok();
                match (what, colour) {
                    ("car", _) => look.car = if value.eq_ignore_ascii_case("none") { String::new() } else { value.into() },
                    ("paint", Some(v)) => look.paint = v,
                    ("stripes", Some(v)) => look.stripes = v,
                    _ => wrong.push(line.to_string()),
                }
                continue;
            }
            let good = match name.as_str() {
                "character" => (!value.is_empty()).then(|| c.character = value.into()),
                "key" => key(value).map(|k| c.toggle = k),
                "next" => key(value).map(|k| c.next = k),
                "map" => Some(c.map = value.into()),
                "fight" => yes().map(|v| c.fight = v),
                // Once GTA's weapons for his; he has his own now.
                "shot" | "blast" => Some(()),
                "volume" => value.parse::<f32>().ok().filter(|v| (0. ..=1.).contains(v)).map(|v| c.volume = v),
                "phone" => yes().map(|v| c.phone = v),
                "voice" => yes().map(|v| c.voice = v),
                "voice_volume" => value.parse::<f32>().ok().filter(|v| (0. ..=1.).contains(v)).map(|v| c.voice_volume = v),
                "sound" => yes().map(|v| c.sound = v),
                "mouse" => number().map(|v| c.mouse = v),
                "stick" => number().map(|v| c.stick = v),
                "jump" => number().filter(|v| (0.5..=2.).contains(v)).map(|v| c.jump = v),
                "invert" => yes().map(|v| c.invert = v),
                "timing" => yes().map(|v| c.timing = v),
                _ => None,
            };
            if good.is_none() { wrong.push(line.to_string()) }
        }
        let name = c.character.clone();
        c.become_(&name);
        (c, wrong)
    }
}
/// F1 to F12, or one letter or digit.
fn key(name: &str) -> Option<u32> {
    let name = name.to_ascii_uppercase();
    if let Some(n) = name.strip_prefix('F').and_then(|n| n.parse::<u32>().ok()) { return (1..=12).contains(&n).then_some(0x6f + n) }
    let c = name.bytes().next().filter(|c| name.len() == 1 && c.is_ascii_alphanumeric())?;
    Some(u32::from(c))
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_config_is_read_and_mistakes_are_named() {
        let (c, wrong) = Config::read("\u{feff}; hello\n[mod]\nCharacter = BumbleBee\nkey=f10\nmap = C:/a b/map\nsound=no\nvolume=0.25\ncar = none\npaint = 10, 20 30\nstripes = 1 2 3\nmouse = 99\nnonsense\n");
        assert_eq!((c.character.as_str(), c.toggle, c.map.as_str(), c.sound, c.mouse, c.volume), ("BumbleBee", 0x79, "C:/a b/map", false, 1., 0.25));
        assert_eq!((c.car.as_str(), c.paint, c.stripes), ("", [10, 20, 30], [1, 2, 3]));
        assert_eq!(wrong, ["mouse = 99", "nonsense"]);
        assert_eq!(Config::read("paint = 1 2 300").1.len(), 1);
        let (mut c, wrong) = Config::read("character = Starscream\nstarscream_paint = 1 2 3\njazz_car = futo\njazz_paint = red\nnext = n");
        assert_eq!((c.car.as_str(), c.paint, c.body.flies, c.next, wrong.len()), ("raiju", [1, 2, 3], true, 0x4e, 1));
        c.become_("BumbleBee");
        assert_eq!((c.car.as_str(), c.paint, c.body.flies), ("phoenix", [255, 170, 8], false));
        assert_eq!(key("F13"), None);
        assert_eq!(key("k"), Some(0x4b));
        assert_eq!(key("F"), Some(0x46));
        let (c, wrong) = Config::read(include_str!("../../../config/config.ini"));
        assert!(wrong.is_empty(), "{wrong:?}");
        assert_eq!(c.character, "BumbleBee");
    }
}
