//! The game's natives the scenes use. The ids and arguments are those of the GTA VI NativeDB
//! (CC BY 4.0) as ViceHook's SDK lists them; what the arguments do was learned from Kerosene (MIT).

use crate::scene::joaat;
use crate::vicehook::{Entity, Vector3, native, spawn_object, spawn_vehicle, wait};

fn float(value: f32) -> u64 {
    value.to_bits().into()
}

fn vector(v: Vector3) -> [u64; 2] {
    [float(v.x) | float(v.y) << 32, float(v.z)]
}

pub(crate) fn to_vector(cells: [u64; 2]) -> Vector3 {
    Vector3 {
        x: f32::from_bits(cells[0] as u32),
        y: f32::from_bits((cells[0] >> 32) as u32),
        z: f32::from_bits(cells[1] as u32),
        w: 0.0,
    }
}

fn yes(cells: [u64; 2]) -> bool {
    cells[0] & 0xFF != 0
}

pub fn player() -> Option<Entity> {
    let [a, b] = native(0x6471_F11F_F69D_8A77, &[]);
    let ped = Entity { a, b };
    (ped != Entity::default() && exists(ped)).then_some(ped)
}

pub fn exists(e: Entity) -> bool {
    yes(native(0xD1F0_E988_2BD4_2914, &[e.a, e.b]))
}

pub fn position(e: Entity) -> Vector3 {
    to_vector(native(0x6C66_0BB2_5792_A0F9, &[e.a, e.b, 1]))
}

pub fn freeze(e: Entity, on: bool) {
    native(0x294E_68AB_8261_0485, &[e.a, e.b, on.into()]);
}

pub fn set_position(e: Entity, at: Vector3) {
    let [xy, z] = vector(at);
    native(0x53E2_5C7A_DC65_CCAE, &[e.a, e.b, xy, z, 0, 0, 0, float(0.0)]);
}

/// Radians, as entity headings are in this game.
pub fn set_heading(e: Entity, heading: f32) {
    native(0xBA3B_9AE4_30D4_63F9, &[e.a, e.b, float(heading)]);
}

/// A model's box, its lowest and highest corner. None while the game does not say.
pub fn model_box(model: u64) -> Option<([f32; 3], [f32; 3])> {
    #[repr(align(16))]
    struct Corner([f32; 8]);
    let (mut low, mut high) = (Corner([0.0; 8]), Corner([0.0; 8]));
    native(
        0x2FAB_5818_2347_222A,
        &[model, std::ptr::from_mut(&mut low) as u64, std::ptr::from_mut(&mut high) as u64],
    );
    // The game wrote through the addresses, which the compiler cannot see.
    let (low, high) = (std::hint::black_box(low).0, std::hint::black_box(high).0);
    let sane = (0..3).all(|i| (0.001..300.0).contains(&(high[i] - low[i])));
    sane.then_some(([low[0], low[1], low[2]], [high[0], high[1], high[2]]))
}

/// Asks for a model and waits for it, a few seconds at most.
fn load(model: u64) -> bool {
    for _ in 0..120 {
        native(0x9DB9_03CF_05D7_01C5, &[model, 0]);
        if yes(native(0x622A_2E49_ED7C_4747, &[model])) {
            return true;
        }
        wait(50);
    }
    false
}

/// Makes a frozen prop or vehicle. Waits for the game, so it takes a few frames.
pub fn create(model: u64, vehicle: bool, at: Vector3) -> Option<Entity> {
    if !yes(native(0xF848_F103_C6D3_7271, &[model])) || !load(model) {
        return None;
    }
    let made = if vehicle { spawn_vehicle(model, at, 0.0) } else { spawn_object(model, at) };
    // Not kept loaded for us any longer: what was made holds it.
    native(0xD742_B065_B526_9106, &[model]);
    let made = made?;
    // Ours: the game does not take it away.
    native(0xF7D1_A791_23E6_3D77, &[made.a, made.b, 1, 1]);
    freeze(made, true);
    if vehicle {
        // A clean body: dirt differs from car to car.
        native(0x116E_A2F5_8A73_CB9F, &[made.a, made.b, float(0.0)]);
    }
    Some(made)
}

pub fn delete(e: Entity, vehicle: bool) {
    if !exists(e) {
        return;
    }
    // These take the address of a reference and clear it.
    let mut reference = e;
    let id = if vehicle { 0x73B5_8F07_1DF5_6F62 } else { 0x42E6_5B68_B32C_7387 };
    native(id, &[std::ptr::from_mut(&mut reference) as u64]);
}

pub fn camera_position() -> Vector3 {
    to_vector(native(0x13D4_BE90_ACAD_1FDA, &[]))
}

pub fn gameplay_camera() -> (Vector3, Vector3) {
    (to_vector(native(0xF467_A691_A6AC_DFDF, &[])), to_vector(native(0xA7D6_A859_FDAD_2D4A, &[2])))
}

/// Sample once per frame. Which unit makes the gameplay camera look at the player?
/// Entity angles are radians, so prefer those when the evidence is inconclusive.
#[derive(Default)]
pub struct CameraUnits {
    frames: u32,
    lead: f32,
    obvious: bool,
}

impl CameraUnits {
    pub fn ready(&self) -> bool {
        self.obvious || self.frames == 60
    }

    pub fn observe(&mut self, player: Entity) {
        let (at, angles) = gameplay_camera();
        if angles.x.abs() > 1.6 || angles.z.abs() > 6.4 {
            self.obvious = true;
            return;
        }
        let target = position(player);
        let to = [target.x - at.x, target.y - at.y, target.z + 0.4 - at.z];
        let looks = |pitch: f32, yaw: f32| {
            -yaw.sin() * pitch.cos() * to[0] + yaw.cos() * pitch.cos() * to[1] + pitch.sin() * to[2]
        };
        self.lead += looks(angles.x.to_radians(), angles.z.to_radians()) - looks(angles.x, angles.z);
        self.frames += 1;
    }

    pub fn degrees(&self) -> bool {
        self.obvious || self.lead > 30.0
    }
}

pub struct Camera {
    id: u64,
    degrees: bool,
}

impl Camera {
    /// A script camera, shown at once. `degrees`: whether this build's camera angles are degrees.
    pub fn new(degrees: bool) -> Option<Self> {
        let id = native(0x15B9_93B9_A832_0786, &[joaat("DEFAULT_SCRIPTED_CAMERA").into(), 0])[0] & 0xFFFF_FFFF;
        // The game's own answer for no camera is -1.
        if id == 0xFFFF_FFFF {
            return None;
        }
        native(0x9EC7_FF37_78D6_A435, &[id, 1]);
        native(0x1B6B_D1B0_CCD7_EE98, &[1, 0, 0, 1, 0, 0]);
        Some(Self { id, degrees })
    }

    /// Looks from `at`, and has the game load the world around it. Angles in degrees.
    pub fn look(&self, at: Vector3, pitch: f32, yaw: f32) {
        let unit = |angle: f32| if self.degrees { angle } else { angle.to_radians() };
        let [xy, z] = vector(at);
        native(0x611B_6219_0611_82BE, &[self.id, xy, z, 0]);
        let [rxy, rz] = vector(Vector3 { x: unit(pitch), y: 0.0, z: unit(yaw), w: 0.0 });
        native(0xF528_78E6_9C20_597E, &[self.id, rxy, rz, 2, 0]);
        native(0x7726_2BD6_D899_91A6, &[self.id, float(50.0)]);
        native(0x99BA_BF1D_DA09_1077, &[xy, z, 0, 0]);
    }

    /// Back to the player's own camera.
    pub fn close(self) {
        native(0x1B6B_D1B0_CCD7_EE98, &[0, 0, 0, 1, 0, 0]);
        native(0x9EC7_FF37_78D6_A435, &[self.id, 0]);
        native(0x2802_AEBA_B198_1F49, &[self.id, 0]);
        native(0x1B6C_1041_7933_5083, &[]);
    }
}

/// The hour as VIrage sets it for a track, and time standing still.
pub fn hold_clock(hour: u32) {
    native(0x04D2_1127_C5AD_3A60, &[hour.into(), 0, 0, 0]);
    native(0x6D40_C881_B2E5_A6F3, &[1, 0]);
}

pub fn release_clock() {
    native(0x6D40_C881_B2E5_A6F3, &[0, 0]);
}

/// Now, kept, clouds too.
pub fn hold_weather(name: &str) {
    native(0x01F6_A4A5_A6E8_B0E5, &[joaat(name).into(), 1, 1, 0, float(0.0), 2, 0]);
}

/// The wind's speed in m/s; none gives it back to the weather.
pub fn set_wind(speed: Option<f32>) {
    native(0x23FB_5660_2FF3_D27D, &[float(speed.unwrap_or(-1.0))]);
}

pub fn release_weather() {
    set_wind(None);
    native(0xECE1_B516_27A2_01A3, &[]);
}
