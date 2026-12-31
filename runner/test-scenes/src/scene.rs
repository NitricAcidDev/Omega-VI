//! A scene file, and where its props go. No game in here: all of it has tests.

use std::fmt;

/// One prop or vehicle, placed from the camera's start: metres to the right, ahead and up.
#[derive(Clone, Debug, PartialEq)]
pub struct Prop {
    /// Model names, the first one this game has.
    pub models: Vec<String>,
    pub vehicle: bool,
    /// Where the middle of its box goes.
    pub at: [f32; 3],
    /// Degrees, left positive. Zero shows a prop's wide side, and a vehicle's back.
    pub turn: f32,
    /// Degrees a second.
    pub spin: f32,
    /// Metres to each side, and the seconds there and back.
    pub swing: Option<(f32, f32)>,
    /// Stands on the ground below, once the game has loaded it; `at`'s height until then.
    pub ground: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Scene {
    /// The file's name without its extension.
    pub id: String,
    pub name: String,
    pub about: String,
    /// The camera's start: x east, y north, z up.
    pub camera: [f32; 3],
    /// Degrees: 0 looks north, 90 west.
    pub yaw: f32,
    pub pitch: f32,
    pub hour: u32,
    pub weather: String,
    /// m/s, the same in every run; the weather's own when the file has none.
    pub wind: Option<f32>,
    /// Seconds the camera holds still, then slides to the right, and its speed in m/s.
    pub still: f32,
    pub slide: f32,
    pub speed: f32,
    pub props: Vec<Prop>,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Problem {
    pub line: usize,
    pub what: String,
}

impl fmt::Display for Problem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "line {}: {}", self.line, self.what)
    }
}

fn number(text: &str) -> Result<f32, String> {
    let text = text.trim();
    text.parse().ok().filter(|v: &f32| v.is_finite()).ok_or_else(|| format!("\"{text}\" is not a number"))
}

fn three(text: &str) -> Result<[f32; 3], String> {
    let values = text.split(',').map(number).collect::<Result<Vec<_>, _>>()?;
    values.try_into().map_err(|_| format!("\"{}\" is not three numbers", text.trim()))
}

fn model_name(text: &str) -> Result<String, String> {
    let name = text.trim();
    let fine = !name.is_empty() && name.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_');
    if fine { Ok(name.to_owned()) } else { Err(format!("\"{name}\" is not a model name")) }
}

/// `model|another ; right, ahead, up ; option=value option`.
fn prop(text: &str, vehicle: bool) -> Result<Prop, String> {
    let mut parts = text.split(';');
    let models = parts.next().unwrap_or("").split('|').map(model_name).collect::<Result<Vec<_>, _>>()?;
    let at = three(parts.next().ok_or("no place: right, ahead, up")?)?;
    let mut prop = Prop { models, vehicle, at, turn: 0.0, spin: 0.0, swing: None, ground: false };
    for option in parts.next().unwrap_or("").split_whitespace() {
        match option.split_once('=') {
            Some(("turn", v)) => prop.turn = number(v)?,
            Some(("spin", v)) => prop.spin = number(v)?,
            Some(("swing", v)) => {
                let (metres, seconds) = v.split_once(',').ok_or("swing=metres,seconds")?;
                let (metres, seconds) = (number(metres)?, number(seconds)?);
                if seconds <= 0.0 {
                    return Err("a swing takes more than 0 seconds".into());
                }
                prop.swing = Some((metres, seconds));
            }
            None if option == "ground" => prop.ground = true,
            _ => return Err(format!("unknown option \"{option}\"")),
        }
    }
    if parts.next().is_some() {
        return Err("more than three parts".into());
    }
    Ok(prop)
}

impl Scene {
    pub fn parse(id: &str, text: &str) -> Result<Self, Problem> {
        let mut scene = Scene {
            id: id.to_owned(),
            name: id.to_owned(),
            about: String::new(),
            camera: [0.0; 3],
            yaw: 0.0,
            pitch: 0.0,
            hour: 12,
            weather: "sunny".to_owned(),
            wind: None,
            still: 12.0,
            slide: 20.0,
            speed: 0.5,
            props: Vec::new(),
        };
        let mut placed = false;
        for (at, line) in text.trim_start_matches('\u{feff}').lines().enumerate() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let mut read = || -> Result<(), String> {
                let (key, value) = line.split_once('=').ok_or("not \"name = value\"")?;
                let value = value.trim();
                match key.trim() {
                    "name" => scene.name = value.to_owned(),
                    "about" => scene.about = value.to_owned(),
                    "camera" => {
                        scene.camera = three(value)?;
                        placed = true;
                    }
                    // A saved spot records the player for reference only.
                    "player" => {
                        three(value)?;
                    }
                    "yaw" => scene.yaw = number(value)?,
                    "pitch" => scene.pitch = number(value)?,
                    "hour" => {
                        scene.hour = value.parse::<u32>().ok().filter(|h| *h < 24).ok_or("the hour is 0 to 23")?;
                    }
                    "weather" => scene.weather = model_name(value)?,
                    "wind" => scene.wind = Some(number(value)?.max(0.0)),
                    "still" => scene.still = number(value)?.max(0.0),
                    "slide" => scene.slide = number(value)?.max(0.0),
                    "speed" => scene.speed = number(value)?,
                    "prop" => scene.props.push(prop(value, false)?),
                    "vehicle" => scene.props.push(prop(value, true)?),
                    key => return Err(format!("unknown name \"{key}\"")),
                }
                Ok(())
            };
            read().map_err(|what| Problem { line: at + 1, what })?;
        }
        if !placed {
            return Err(Problem { line: 0, what: "no camera".into() });
        }
        Ok(scene)
    }

    /// A point `right`, `ahead` and `up` of the camera's start, in the world.
    pub fn point(&self, [right, ahead, up]: [f32; 3]) -> [f32; 3] {
        let (sin, cos) = self.yaw.to_radians().sin_cos();
        [self.camera[0] + cos * right - sin * ahead, self.camera[1] + sin * right + cos * ahead, self.camera[2] + up]
    }

    /// The camera `t` seconds in: still, then to the right and back, again and again. The first
    /// `still + slide` seconds are the ones a benchmark flies.
    pub fn camera_at(&self, t: f32) -> [f32; 3] {
        let round = self.still + 2.0 * self.slide;
        let t = if round > 0.0 { t.max(0.0) % round } else { 0.0 };
        let slid = (t - self.still).max(0.0);
        let slid = if slid > self.slide { 2.0 * self.slide - slid } else { slid };
        self.point([slid * self.speed, 0.0, 0.0])
    }
}

/// Where a prop with this model box is `t` seconds in: its own origin, and its heading in radians.
/// `floor` is the ground's height below it, when it stands on it and that is known.
pub fn pose(scene: &Scene, prop: &Prop, bounds: ([f32; 3], [f32; 3]), t: f32, floor: Option<f32>) -> ([f32; 3], f32) {
    let (low, high) = bounds;
    let size = [high[0] - low[0], high[1] - low[1]];
    // A panel made along the other axis would show its edge.
    let wide = if !prop.vehicle && size[1] > size[0] { 90.0 } else { 0.0 };
    let heading = (scene.yaw + prop.turn + wide + (prop.spin * t) % 360.0).to_radians();
    let [mut right, ahead, up] = prop.at;
    if let Some((metres, seconds)) = prop.swing {
        right += metres * (t / seconds * std::f32::consts::TAU).sin();
    }
    let [x, y, z] = scene.point([right, ahead, up]);
    let middle = [(low[0] + high[0]) / 2.0, (low[1] + high[1]) / 2.0, (low[2] + high[2]) / 2.0];
    let (sin, cos) = heading.sin_cos();
    let z = floor.map_or(z - middle[2], |floor| floor - low[2]);
    ([x - (cos * middle[0] - sin * middle[1]), y - (sin * middle[0] + cos * middle[1]), z], heading)
}

/// The game's 32-bit name hash.
pub fn joaat(name: &str) -> u32 {
    let mut hash = 0u32;
    for byte in name.bytes() {
        hash = hash.wrapping_add(byte.to_ascii_lowercase().into());
        hash = hash.wrapping_add(hash << 10);
        hash ^= hash >> 6;
    }
    hash = hash.wrapping_add(hash << 3);
    hash ^= hash >> 11;
    hash.wrapping_add(hash << 15)
}

/// The game's 64-bit model key: the low half of MurmurHash3 x64 128 (Austin Appleby, public
/// domain), seed 0, of the lower-case name.
pub fn model_key(name: &str) -> u64 {
    const C1: u64 = 0x87C3_7B91_1142_53D5;
    const C2: u64 = 0x4CF5_AD43_2745_937F;
    fn mix(mut k: u64) -> u64 {
        k ^= k >> 33;
        k = k.wrapping_mul(0xFF51_AFD7_ED55_8CCD);
        k ^= k >> 33;
        k = k.wrapping_mul(0xC4CE_B9FE_1A85_EC53);
        k ^ (k >> 33)
    }
    fn word(bytes: &[u8]) -> u64 {
        bytes.iter().rev().fold(0, |word, byte| word << 8 | u64::from(*byte))
    }
    let first = |k: u64| k.wrapping_mul(C1).rotate_left(31).wrapping_mul(C2);
    let second = |k: u64| k.wrapping_mul(C2).rotate_left(33).wrapping_mul(C1);
    let name = name.to_ascii_lowercase();
    let bytes = name.as_bytes();
    let (mut h1, mut h2) = (0u64, 0u64);
    let (blocks, tail) = bytes.as_chunks::<16>();
    for block in blocks {
        h1 ^= first(word(&block[..8]));
        h1 = h1.rotate_left(27).wrapping_add(h2).wrapping_mul(5).wrapping_add(0x52DC_E729);
        h2 ^= second(word(&block[8..]));
        h2 = h2.rotate_left(31).wrapping_add(h1).wrapping_mul(5).wrapping_add(0x3849_5AB5);
    }
    if tail.len() > 8 {
        h2 ^= second(word(&tail[8..]));
    }
    if !tail.is_empty() {
        h1 ^= first(word(&tail[..tail.len().min(8)]));
    }
    h1 ^= bytes.len() as u64;
    h2 ^= bytes.len() as u64;
    h1 = h1.wrapping_add(h2);
    h2 = h2.wrapping_add(h1);
    mix(h1).wrapping_add(mix(h2))
}

#[cfg(test)]
mod tests {
    use super::*;

    const BOX: ([f32; 3], [f32; 3]) = ([-1.0, -0.1, 0.0], [1.0, 0.1, 2.0]);

    fn near(a: [f32; 3], b: [f32; 3]) -> bool {
        a.iter().zip(b).all(|(a, b)| (a - b).abs() < 0.01)
    }

    #[test]
    fn the_scenes_that_ship_are_right() {
        let source = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(file!());
        let folder = source.parent().unwrap().join("../scenes");
        let mut seen = 0;
        for file in std::fs::read_dir(folder).unwrap() {
            let file = file.unwrap().path();
            let id = file.file_stem().unwrap().to_str().unwrap();
            let scene = Scene::parse(id, &std::fs::read_to_string(&file).unwrap()).unwrap_or_else(|e| panic!("{id}: {e}"));
            assert!(!scene.props.is_empty() && !scene.about.is_empty(), "{id}");
            seen += 1;
        }
        assert!(seen >= 2);
    }

    #[test]
    fn a_scene_file_is_read() {
        let text = "# note\nname = Glass\ncamera = 1, 2, 3\nyaw = 90\nhour = 22\n\
            prop = door_a|door_b ; -1, 5, 0.5 ; turn=10 swing=2,4\nvehicle = banshee ; 0, 8, 0 ; spin=30 ground";
        let scene = Scene::parse("glass", text).unwrap();
        assert_eq!((scene.name.as_str(), scene.hour, scene.props.len()), ("Glass", 22, 2));
        assert_eq!(scene.props[0].models, ["door_a", "door_b"]);
        assert_eq!((scene.props[0].turn, scene.props[0].swing), (10.0, Some((2.0, 4.0))));
        assert!(scene.props[1].vehicle && scene.props[1].ground && scene.props[1].spin == 30.0);
    }

    #[test]
    fn a_mistake_names_its_line() {
        for (text, line) in [
            ("camera = 1, 2", 1),
            ("camera = 1, 2, 3\nhour = 24", 2),
            ("camera = 1, 2, 3\nprop = a ; 1, 2, 3 ; wobble", 2),
            ("camera = 1, 2, 3\nprop = a ; 1, 2, 3 ; swing=1,0", 2),
            ("camera = 1, 2, 3\nprop = Bad Name ; 1, 2, 3", 2),
            ("name = no camera", 0),
        ] {
            assert_eq!(Scene::parse("x", text).unwrap_err().line, line, "{text}");
        }
    }

    #[test]
    fn places_follow_the_camera() {
        // Looking west: ahead is -x, right is +y.
        let scene = Scene::parse("x", "camera = 10, 20, 5\nyaw = 90").unwrap();
        assert!(near(scene.point([0.0, 4.0, 1.0]), [6.0, 20.0, 6.0]));
        assert!(near(scene.point([3.0, 0.0, 0.0]), [10.0, 23.0, 5.0]));
    }

    #[test]
    fn the_camera_holds_slides_and_comes_back() {
        let scene = Scene::parse("x", "camera = 0, 0, 0\nstill = 2\nslide = 4\nspeed = 1").unwrap();
        for (t, x) in [(0.0, 0.0), (2.0, 0.0), (6.0, 4.0), (8.0, 2.0), (10.0, 0.0), (13.0, 1.0)] {
            assert!(near(scene.camera_at(t), [x, 0.0, 0.0]), "{t}");
        }
    }

    #[test]
    fn the_middle_of_a_prop_goes_where_the_file_says() {
        let scene = Scene::parse("x", "camera = 0, 0, 10\nprop = a ; 0, 5, 0").unwrap();
        // Its origin is at its foot: a metre lower.
        let (at, heading) = pose(&scene, &scene.props[0], BOX, 0.0, None);
        assert!(near(at, [0.0, 5.0, 9.0]) && heading.abs() < 0.001);
        assert!(near(pose(&scene, &scene.props[0], BOX, 0.0, Some(3.0)).0, [0.0, 5.0, 3.0]));
        // Made along y, hinged at its end: turned to show its wide side, still in the middle.
        let door = ([-0.1, 0.0, -1.0], [0.1, 2.0, 1.0]);
        let (at, heading) = pose(&scene, &scene.props[0], door, 0.0, None);
        assert!(near(at, [1.0, 5.0, 10.0]) && (heading.to_degrees() - 90.0).abs() < 0.01);
    }

    #[test]
    fn movers_are_the_same_every_time() {
        let scene = Scene::parse("x", "camera = 0, 0, 0\nprop = a ; 0, 5, 0 ; swing=2,4 spin=90").unwrap();
        let (at, heading) = pose(&scene, &scene.props[0], BOX, 1.0, None);
        assert!((at[0] - 2.0).abs() < 0.01 && (heading.to_degrees() - 90.0).abs() < 0.01);
    }

    #[test]
    fn names_hash_as_the_game_does() {
        // The player's model key, as Kerosene read it from the running game.
        assert_eq!(model_key("player_story000_00"), 0x6B13_B6B4_3F95_9856);
        assert_eq!(joaat("adder"), 0xB779_A091);
    }
}
