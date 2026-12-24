//! GTA's own car as his other form: made with him, hidden until he is a car, driven by the player with all of GTA's driving.
use crate::config::Config;
use crate::natives::{Natives, b, f, hash as h, i};
use glam::{Quat, Vec3};
use tf_host::engine::Carried;

pub struct Car {
    pub id: i32,
    /// Its middle above the ground when it stands.
    rest: f32,
    /// How far its middle is ahead of his own car's, so that both stand on the same wheels.
    ahead: f32,
    /// It is a plane or a helicopter.
    flies: bool,
    /// It is a helicopter; and whether its wheels are out.
    hovers: bool,
    wheels: bool,
    /// The room the robot needs above the ground.
    tall: f32,
}
/// Slower than this GTA's plane would drop out of the sky before the player has the stick in his hand (m/s) **[guessed]**.
const FLIES: f32 = 55.;
/// GTA's numbers for a landing gear: going in, coming out, in.
const GEAR_CLOSES: u64 = 1;
const GEAR_OPENS: u64 = 2;
const GEAR_IN: u64 = 3;
/// A helicopter's wheels come out below the first height above the ground, and go in above the second.
const WHEELS: [f32; 2] = [9., 14.];
/// GTA's flag for a person who can be thrown through the windscreen.
const THROUGH_WINDSCREEN: u64 = 32;
/// GTA's number for the wheels' own colour.
const PLAIN_ALLOY: u64 = 156;
const MATTE: [u64; 2] = [12, 12];

impl Car {
    /// Hidden and out of the way. None when GTA has no room for one more, or does not have the model ready.
    pub fn new(n: &Natives, model: u64, config: &Config, at: Vec3, heading: f32) -> Option<Self> {
        if !n.is(h::HAS_MODEL_LOADED, &[model]) { return None }
        let id = n.call(h::CREATE_VEHICLE, &[model, f(at.x), f(at.y), f(at.z), f(heading), 0, 0, 0]);
        if id == 0 { return None }
        let (car, c) = (Self { id, rest: if config.body.flies { config.up } else { 0.6 }, ahead: config.ahead, flies: config.body.flies, hovers: config.body.hovers, wheels: false, tall: config.body.tall }, i(id));
        car.park(n);
        // GTA, and other mods, leave it alone.
        n.call(h::SET_ENTITY_AS_MISSION_ENTITY, &[c, 1, 1]);
        n.call(h::SET_ENTITY_INVINCIBLE, &[c, b(!config.fight), 0]);
        // Only bullets get through to him; what an explosion does to him is seen on the player.
        n.call(h::SET_ENTITY_PROOFS, &[c, 0, 1, 1, 1, 1, 1, 0, 1]);
        n.call(h::SET_VEHICLE_TYRES_CAN_BURST, &[c, 0]);
        n.call(h::SET_VEHICLE_NEEDS_TO_BE_HOTWIRED, &[c, 0]);
        car.dress(n, config);
        n.call(h::SET_VEHICLE_DIRT_LEVEL, &[c, f(0.)]);
        Some(car)
    }
    /// GTA gives a new car its colours, wheels, extras and plate by chance. His pieces were made from one look: this one.
    fn dress(&self, n: &Natives, config: &Config) {
        let c = i(self.id);
        // The finish comes with the numbered colours (metallic yellow and black; a matte black for a plane), the colour itself with the custom ones.
        let finish = if self.flies { MATTE } else { [89, 0] };
        n.call(h::SET_VEHICLE_COLOURS, &[c, finish[0], finish[1]]);
        n.call(h::SET_VEHICLE_EXTRA_COLOURS, &[c, finish[0], PLAIN_ALLOY]);
        for (what, colour) in [(h::SET_VEHICLE_CUSTOM_PRIMARY_COLOUR, config.paint), (h::SET_VEHICLE_CUSTOM_SECONDARY_COLOUR, config.stripes)] {
            let [r, g, b] = colour.map(u64::from);
            n.call(what, &[c, r, g, b]);
        }
        // Black windows: nobody sits in him.
        n.call(h::SET_VEHICLE_MOD_KIT, &[c, 0]);
        n.call(h::SET_VEHICLE_WINDOW_TINT, &[c, 1]);
        // The last argument means "off". Above 9 are choices for the inside.
        for extra in 1..=9 { if n.is(h::DOES_EXTRA_EXIST, &[c, extra]) { n.call(h::SET_VEHICLE_EXTRA, &[c, extra, 0]); } }
        if self.flies {
            // It does not come apart in the air, and GTA's weather does not shake it.
            n.call(h::SET_VEHICLE_CAN_BREAK, &[c, 0]);
            if self.hovers {
                n.call(h::SET_HELI_TURBULENCE_SCALAR, &[c, f(0.)]);
                n.call(h::SET_HELI_TAIL_BOOM_CAN_BREAK_OFF, &[c, 0]);
            } else { n.call(h::SET_PLANE_TURBULENCE_MULTIPLIER, &[c, f(0.)]); }
            return;
        }
        n.call(h::SET_VEHICLE_NUMBER_PLATE_TEXT_INDEX, &[c, 0]);
        n.call(h::SET_VEHICLE_NUMBER_PLATE_TEXT, &[c, c"BMBL BEE".as_ptr() as u64]);
    }
    pub fn park(&self, n: &Natives) {
        let c = i(self.id);
        n.visible(self.id, false);
        n.call(h::SET_ENTITY_COLLISION, &[c, 0, 0]);
        n.call(h::FREEZE_ENTITY_POSITION, &[c, 1]);
        n.call(h::SET_VEHICLE_ENGINE_ON, &[c, 0, 1, 1]);
    }
    /// At `ground`, on the road or in the air, with the player at the wheel, as fast as he was.
    pub fn take_over(&mut self, n: &Natives, ped: i32, ground: Vec3, rotation: Quat, velocity: Vec3) {
        let c = i(self.id);
        let ground = ground + rotation * Vec3::Y * self.ahead;
        n.call(h::SET_VEHICLE_FIXED, &[c]);
        n.call(h::SET_VEHICLE_DIRT_LEVEL, &[c, f(0.)]);
        n.call(h::SET_ENTITY_COLLISION, &[c, 1, 1]);
        n.call(h::FREEZE_ENTITY_POSITION, &[c, 0]);
        n.leap(self.id, ground + rotation * Vec3::Z * self.rest);
        n.turn(self.id, rotation);
        let road = if self.flies { None } else { n.ground(ground + Vec3::Z * 1.5) };
        let stands = road.is_some_and(|z| (z - ground.z).abs() < 0.35);
        if stands {
            n.call(h::SET_VEHICLE_ON_GROUND_PROPERLY, &[c, f(5.)]);
            let middle = n.vector(h::GET_ENTITY_COORDS, &[c, 1]).z - road.unwrap_or(ground.z);
            if middle.is_finite() { self.rest = middle.clamp(0.2, 1.2) }
        }
        let p = i(ped);
        n.call(h::CLEAR_PED_TASKS_IMMEDIATELY, &[p]);
        n.call(h::FREEZE_ENTITY_POSITION, &[p, 0]);
        n.call(h::SET_PED_CONFIG_FLAG, &[p, THROUGH_WINDSCREEN, 0]);
        n.call(h::SET_PED_CAN_BE_DRAGGED_OUT, &[p, 0]);
        n.call(h::SET_PED_INTO_VEHICLE, &[p, c, i(-1)]);
        n.call(h::SET_VEHICLE_ENGINE_ON, &[c, 1, 1, 0]);
        let ahead = rotation * Vec3::Y;
        let velocity = if self.flies && !self.hovers { velocity + ahead * (FLIES - velocity.dot(ahead)).max(0.) } else { velocity };
        if self.flies {
            n.call(h::CONTROL_LANDING_GEAR, &[c, GEAR_IN]);
            self.wheels = false;
            // A helicopter is held up by its blades at once; a plane's nozzles point straight back, not down: it may have hovered when he left it.
            if self.hovers { n.call(h::SET_HELI_BLADES_FULL_SPEED, &[c]); } else { n.call(h::SET_VEHICLE_FLIGHT_NOZZLE_POSITION_IMMEDIATE, &[c, f(0.)]); }
        }
        n.call(h::SET_ENTITY_VELOCITY, &[c, f(velocity.x), f(velocity.y), f(velocity.z)]);
        // This turns the wheels too, but takes away the rise or fall of a car in the air.
        if stands || (self.flies && !self.hovers) { n.call(h::SET_VEHICLE_FORWARD_SPEED, &[c, f(velocity.dot(rotation * Vec3::Y))]); }
        n.visible(self.id, true);
        Self::hide_driver(n, ped);
    }
    /// Nobody sits in him. GTA shows a hidden player again once he is in a car **[seen in the game]**, so this is said again whenever it has.
    /// Both ways of hiding him: which one GTA heeds for a driver is not known.
    pub fn hide_driver(n: &Natives, ped: i32) {
        n.visible(ped, false);
        n.call(h::SET_ENTITY_ALPHA, &[i(ped), 0, 0]);
    }
    /// He is in it, and it is whole.
    pub fn has(&self, n: &Natives, ped: i32) -> bool { !self.wreck(n) && n.is(h::IS_PED_IN_VEHICLE, &[i(ped), i(self.id), 0]) }
    /// Gone, or beyond repair.
    pub fn wreck(&self, n: &Natives) -> bool { !n.exists(self.id) || n.is(h::IS_ENTITY_DEAD, &[i(self.id), 0]) }
    /// Where it is now, for the library's car to follow.
    pub fn now(&self, n: &Natives) -> Carried {
        let rotation = n.rotation(self.id);
        let middle = n.vector(h::GET_ENTITY_COORDS, &[i(self.id), 1]);
        let mut ground = middle - rotation * Vec3::new(0., self.ahead, self.rest);
        // One that has landed is lower than his own ever is: he must not stand up out of the ground.
        if self.hovers && let Some(z) = n.ground(middle) && z < middle.z { ground.z = ground.z.max(z + 0.1) }
        Carried { ground, rotation, velocity: n.vector(h::GET_ENTITY_VELOCITY, &[i(self.id)]) }
    }
    /// A helicopter's wheels, near the ground and away from it. In between they are the player's.
    pub fn wheels(&mut self, n: &Natives) {
        if !self.hovers { return }
        let up = n.float(h::GET_ENTITY_HEIGHT_ABOVE_GROUND, &[i(self.id)]);
        let out = up < WHEELS[usize::from(self.wheels)];
        if up.is_finite() && out != self.wheels {
            self.wheels = out;
            n.call(h::CONTROL_LANDING_GEAR, &[i(self.id), if out { GEAR_OPENS } else { GEAR_CLOSES }]);
        }
    }
    /// Whether the robot can stand up where the car is.
    pub fn room(&self, n: &Natives) -> bool {
        let at = n.vector(h::GET_ENTITY_COORDS, &[i(self.id), 1]);
        n.blocked(at, at + Vec3::Z * (self.tall - self.rest), self.id).is_none()
    }
    pub fn remove(self, n: &Natives) {
        if n.exists(self.id) { n.delete_vehicle(self.id) }
    }
    /// GTA has begun a scene with the player at the wheel: it stays his, as an ordinary car.
    pub fn give_away(self, n: &Natives) {
        if !n.exists(self.id) { return }
        let c = i(self.id);
        n.visible(self.id, true);
        n.call(h::SET_ENTITY_COLLISION, &[c, 1, 1]);
        n.call(h::FREEZE_ENTITY_POSITION, &[c, 0]);
        n.call(h::SET_ENTITY_INVINCIBLE, &[c, b(false), 0]);
        n.call(h::SET_ENTITY_PROOFS, &[c, 0, 0, 0, 0, 0, 0, 0, 0]);
        n.call(h::SET_VEHICLE_TYRES_CAN_BURST, &[c, 1]);
        n.let_go(self.id);
    }
}
