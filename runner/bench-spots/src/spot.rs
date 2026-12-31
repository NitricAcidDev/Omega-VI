//! The files shared by Kerosene, the launcher and bench/Run-AbTest.ps1.

use std::fmt::Write as _;
use std::fs;
use std::io::{self, Write};
use std::path::Path;

pub const WEATHER: [(&str, &str); 3] = [
    ("sunny", "am_clear"),
    ("overcast", "am_cloudy"),
    ("fog", "am_fog"),
];

pub struct Spot {
    pub camera: [f32; 3],
    pub player: [f32; 3],
    pub pitch: f32,
    pub yaw: f32,
    pub hour: u32,
    pub weather: usize,
}

pub struct Saved {
    pub name: String,
    pub text: String,
}

/// Kerosene accepts 40 characters. Leave room for a collision suffix in the A/B
/// launcher's 48-character id, and avoid Windows device names even with extensions.
pub fn slug(input: &str) -> String {
    let mut name = String::new();
    for word in input
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|s| !s.is_empty())
    {
        if !name.is_empty() {
            name.push('-');
        }
        name.push_str(&word.to_ascii_lowercase());
        if name.len() >= 40 {
            break;
        }
    }
    name.truncate(40);
    let name = name.trim_end_matches('-');
    if matches!(name, "con" | "prn" | "aux" | "nul")
        || matches!(
            name.as_bytes(),
            [b'c', b'o', b'm', b'1'..=b'9'] | [b'l', b'p', b't', b'1'..=b'9']
        )
    {
        format!("spot-{name}")
    } else {
        name.to_owned()
    }
}

fn coords([x, y, z]: [f32; 3]) -> String {
    format!("{x}, {y}, {z}")
}

// The command in spot.txt contains the shortest decimals that round-trip through
// the game's floats. PowerShell parses those decimals as doubles before sliding.
fn decimal(value: f32) -> f64 {
    value.to_string().parse().expect("a formatted float")
}

// Windows PowerShell's custom '0.###' format rounds the 15 significant
// decimal digits half away from zero. Direct binary rounding loses ties
// such as 0.5005, whose product with 1000 is just below 500.5.
fn number(value: f64) -> String {
    let scaled: f64 = format!("{:.14e}", value * 1000.0)
        .parse()
        .expect("a formatted float");
    let rounded = scaled.round() / 1000.0;
    if rounded == 0.0 {
        "0".to_owned()
    } else {
        rounded.to_string()
    }
}

// The header uses PowerShell's default double format, without sample rounding.
fn header_coord(value: f32) -> String {
    if value == 0.0 {
        return "0".to_owned();
    }
    if (0.0001..1e15).contains(&value.abs()) {
        return value.to_string();
    }
    let s = format!("{value:e}");
    let (digits, exponent) = s.split_once('e').unwrap();
    let exponent: i32 = exponent.parse().unwrap();
    format!("{digits}E{exponent:+03}")
}

impl Spot {
    pub fn camera_line(&self) -> String {
        coords(self.camera)
    }

    fn text(&self, name: &str) -> String {
        let camera = self.camera_line();
        let at = camera.replace(' ', "");
        let player = coords(self.player);
        let (weather, scene_weather) = WEATHER[self.weather];
        let (yaw, pitch, hour) = (self.yaw, self.pitch, self.hour);
        format!(
            "name = {name}\ncamera = {camera}\nyaw = {yaw}\npitch = {pitch}\nhour = {hour}\n\
             weather = {scene_weather}\nplayer = {player}\n\
             # .\\bench\\New-AbTrack.ps1 -Kind Shot -Out {name}.toml -At {at} -Yaw {yaw} -Pitch {pitch} -Hour {hour} -Weather {weather}\n"
        )
    }

    fn track(&self, name: &str) -> String {
        let (weather, _) = WEATHER[self.weather];
        let at = self.camera.map(header_coord).join(", ");
        let hour = self.hour;
        let [x, y, z] = self.camera.map(decimal);
        let yaw = decimal(self.yaw);
        let radians = yaw * std::f64::consts::PI / 180.0;
        let (z, pitch, yaw) = (number(z), number(decimal(self.pitch)), number(yaw));
        let mut track = format!(
            r#"# {name} (bench/New-AbTrack.ps1): still for 12 s at {at}, then 20 s sideways at 5 m/s.
[route]
motion = "camera"

[[passes]]
name = "{name}"
# The title cuts to its idle camera after about 80 s without input.
camera_nudge_s = 25
hour = {hour}
weather = "{weather}"

[path]
# seconds, x, y, z, pitch_deg, yaw_deg
samples = [
"#
        );
        for t in std::iter::once(0).chain(12..=32) {
            let distance = f64::from((t - 12).max(0)) * 5.0;
            let x = number(x + radians.cos() * distance);
            let y = number(y + radians.sin() * distance);
            writeln!(track, "    [{t}, {x}, {y}, {z}, {pitch}, {yaw}],").unwrap();
        }
        track.push(']');
        track
    }

    pub fn save(&self, root: &Path, base: &str) -> io::Result<Saved> {
        fs::create_dir_all(root)?;
        // Reserve the whole directory first, including across simultaneous saves.
        for suffix in 1..=9_999_999 {
            let name = if suffix == 1 {
                base.to_owned()
            } else {
                format!("{base}-{suffix}")
            };
            let dir = root.join(&name);
            match fs::create_dir(&dir) {
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
                result => result?,
            }
            let text = self.text(&name);
            // Write the launcher's index entry last so it only sees complete tracks.
            let mut created = Vec::new();
            let files = [
                (format!("{name}.toml"), self.track(&name)),
                (format!("{name}.json"), test_file(&name)),
                ("spot.txt".to_owned(), text.clone()),
            ];
            let result = files.into_iter().try_for_each(|(file, body)| {
                let path = dir.join(file);
                let mut output = fs::File::create_new(&path)?;
                created.push(path);
                output.write_all(body.as_bytes())
            });
            if let Err(error) = result {
                for path in created {
                    let _ = fs::remove_file(path);
                }
                let _ = fs::remove_dir(dir);
                return Err(error);
            }
            return Ok(Saved { name, text });
        }
        Err(io::ErrorKind::AlreadyExists.into())
    }
}

fn test_file(name: &str) -> String {
    format!(
        r#"{{
  "name": "{name}",
  "track": "{name}.toml",
  "routeSeconds": 32,
  "runs": 2,
  "warmUp": true,
  "settings": {{ "frame_generation": "off" }},
  "variants": [
    {{ "name": "raw-off", "settings": {{ "raw_reflections": "off" }} }},
    {{ "name": "raw-on", "settings": {{ "raw_reflections": "on" }} }}
  ],
  "shots": [ {{ "name": "still", "at": 6, "count": 16 }} ]
}}
"#
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Spot {
        Spot {
            camera: [-3916., 2404., 22.],
            player: [2.1234567, 1., 0.],
            yaw: 146.,
            pitch: -10.,
            hour: 23,
            weather: 0,
        }
    }

    #[test]
    fn matches_new_ab_track_shot() {
        // A checked-in Shot from the PowerShell generator, including all 20 oblique steps.
        let expected = include_str!("../../../bench/tests/trees-night.toml").replace("\r\n", "\n");
        let actual = sample().track("trees-night");
        assert_eq!(actual, expected.trim_end_matches('\n'));
        assert_eq!(number(0.5005), "0.501");
        assert_eq!(number(-4.0005), "-4.001");
        assert_eq!(header_coord(0.00001), "1E-05");
        let mut spot = sample();
        spot.camera = [0., 0., 0.0625];
        for (yaw, end) in [(0., "100, 0"), (90., "0, 100"), (-90., "0, -100")] {
            spot.yaw = yaw;
            let track = spot.track("axis");
            assert!(track.ends_with(&format!("    [32, {end}, 0.063, -10, {yaw}],\n]")));
        }
    }

    #[test]
    fn names_are_single_safe_components() {
        assert_eq!(slug("../My ARCH: 2\\?"), "my-arch-2");
        assert_eq!(slug("✨..."), "");
        assert_eq!(slug("NUL"), "spot-nul");
        assert_eq!(slug("Com1"), "spot-com1");
        assert_eq!(slug(&"z".repeat(80)).len(), 40);
    }

    #[test]
    fn collision_keeps_first_and_all_references_agree() {
        let root = std::env::temp_dir().join(format!(
            "omega-spots-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let mut spot = sample();
        spot.save(&root, "view").unwrap();
        spot.weather = 1;
        let saved = spot.save(&root, "view").unwrap();
        assert_eq!(saved.name, "view-2");
        assert!(
            fs::read_to_string(root.join("view/spot.txt"))
                .unwrap()
                .contains("weather = am_clear")
        );
        let dir = root.join("view-2");
        assert_eq!(
            fs::read_to_string(dir.join("spot.txt")).unwrap(),
            saved.text
        );
        assert!(saved.text.contains("player = 2.1234567, 1, 0"));
        let scene = crate::scene::Scene::parse(&saved.name, &saved.text).unwrap();
        assert_eq!(scene.weather, "am_cloudy");
        assert_eq!(scene.camera, spot.camera);
        assert!(
            fs::read_to_string(dir.join("view-2.toml"))
                .unwrap()
                .contains("weather = \"overcast\"")
        );
        assert!(
            fs::read_to_string(dir.join("view-2.json"))
                .unwrap()
                .contains("\"track\": \"view-2.toml\"")
        );
        fs::remove_dir_all(root).unwrap();
    }
}
