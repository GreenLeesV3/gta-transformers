//! How big each of them is, and what follows from it. Metres.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Body {
    /// From his feet to the top of him.
    pub tall: f32,
    /// Half the room he needs to stand up in.
    pub wide: f32,
    /// How fast he runs (m/s). The port lets a jump gather speed without end (16 to 55 m/s in one leap; LIBRARY-ISSUES 4): in the air he gets no faster.
    pub run: f32,
    /// Closer to a car's side than this he touches it; people closer to his middle than `feet` are run over.
    pub touch: f32,
    pub feet: f32,
    /// What he strikes at has to be this tall for him: his fists, or the post he swings, pass that high above the ground.
    pub fists: f32,
    /// How fast his shots fly, first and second weapon (m/s).
    pub shots: [f32; 2],
    /// GTA's explosion for his second weapon, and how strong one of its shots is, 0 to 1.
    pub blast: (u64, f32),
    /// The camera looks at him this high, from so far away: as the robot, and as the vehicle.
    pub seen: [(f32, f32); 2],
    /// His other form flies.
    pub flies: bool,
    /// And it is a helicopter: it can stand still in the air, and land.
    pub hovers: bool,
}
/// GTA's numbers for a grenade's and a rocket's explosion.
const GRENADE: u64 = 0;
const ROCKET: u64 = 4;
/// Sizes and speeds **[measured in the library with `tf-fight` and `tf-poses`]**, the cameras and explosions **[chosen]**.
const BUMBLEBEE: Body = Body { tall: 5.6, wide: 2.1, run: 18., touch: 2.1, feet: 1.6, fists: 3.6, shots: [40., 200.], blast: (GRENADE, 0.27), seen: [(4.6, 11.), (1.7, 8.5)], flies: false, hovers: false };
const STARSCREAM: Body = Body { tall: 9., wide: 2.6, run: 29., touch: 2.45, feet: 2.1, fists: 7., shots: [250., 170.], blast: (ROCKET, 1.), seen: [(7., 16.5), (2.4, 19.)], flies: true, hovers: false };
const BLACKOUT: Body = Body { tall: 9.7, wide: 3., run: 28., touch: 2.5, feet: 2.1, fists: 6., shots: [150., 150.], blast: (ROCKET, 1.), seen: [(7.3, 18.), (3., 30.)], flies: true, hovers: true };
impl Body {
    /// Anybody not measured yet is taken for BumbleBee.
    pub fn of(character: &str) -> Self {
        match character.to_ascii_lowercase().as_str() { "starscream" => STARSCREAM, "blackout" => BLACKOUT, _ => BUMBLEBEE }
    }
}
impl Default for Body { fn default() -> Self { BUMBLEBEE } }
