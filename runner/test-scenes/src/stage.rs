//! Puts a scene up, keeps it going and takes it down again. All of it on the script's fiber.

use std::fmt::Write as _;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use crate::game::{self, Camera};
use crate::scene::{Prop, Scene, model_key, pose};
use crate::vicehook::{Entity, Vector3, key_down, notify, ray, wait};

/// Used while the game does not give a model's size.
const UNKNOWN: ([f32; 3], [f32; 3]) = ([-0.5; 3], [0.5; 3]);

fn vector([x, y, z]: [f32; 3]) -> Vector3 {
    Vector3 { x, y, z, w: 0.0 }
}

fn distance(a: Vector3, b: Vector3) -> f32 {
    ((a.x - b.x).powi(2) + (a.y - b.y).powi(2) + (a.z - b.z).powi(2)).sqrt()
}

struct Placed {
    prop: Prop,
    entity: Entity,
    bounds: ([f32; 3], [f32; 3]),
    floor: Option<f32>,
}

impl Placed {
    fn moves(&self) -> bool {
        self.prop.spin != 0.0 || self.prop.swing.is_some()
    }

    fn put(&self, scene: &Scene, t: f32) {
        let (at, heading) = pose(scene, &self.prop, self.bounds, t, self.floor);
        game::set_position(self.entity, vector(at));
        game::set_heading(self.entity, heading);
    }
}

/// What the player had before the first scene.
struct Before {
    camera: Camera,
    player: Entity,
}

struct Show {
    scene: Scene,
    placed: Vec<Placed>,
    missing: Vec<String>,
    began: Instant,
    /// The rendered camera was at the scene's start in the last frame.
    there: bool,
    looked_down: Instant,
}

impl Show {
    fn new(scene: Scene) -> Self {
        let now = Instant::now();
        Self { scene, placed: Vec::new(), missing: Vec::new(), began: now, there: false, looked_down: now }
    }

    /// One prop after the other; each takes a few frames. `each` runs before every one.
    fn place(&mut self, mut each: impl FnMut(&Scene)) {
        for prop in self.scene.props.clone() {
            each(&self.scene);
            let made = prop.models.iter().find_map(|name| {
                let model = model_key(name);
                let at = vector(self.scene.point(prop.at));
                game::create(model, prop.vehicle, at).map(|entity| (entity, game::model_box(model).unwrap_or(UNKNOWN)))
            });
            match made {
                Some((entity, bounds)) => {
                    let placed = Placed { prop, entity, bounds, floor: None };
                    placed.put(&self.scene, 0.0);
                    self.placed.push(placed);
                }
                None => self.missing.push(prop.models.join("|")),
            }
        }
        self.began = Instant::now();
    }

    fn seconds(&self) -> f32 {
        self.began.elapsed().as_secs_f32()
    }

    /// In a benchmark every run starts the movers again when VIrage's camera arrives, so a frame
    /// so many seconds into the route is the same frame in every run.
    fn follow_benchmark(&mut self) {
        let there = distance(game::camera_position(), vector(self.scene.camera)) < 0.3;
        if there && !self.there {
            self.began = Instant::now();
            // Again for every run: VIrage puts the weather back after each.
            game::set_wind(self.scene.wind);
        }
        self.there = there;
    }

    /// Whether something was set down on the ground, which is only there near the camera.
    fn find_ground(&mut self) -> bool {
        if self.looked_down.elapsed() < Duration::from_millis(500) || self.placed.iter().all(|p| !p.prop.ground || p.floor.is_some()) {
            return false;
        }
        self.looked_down = Instant::now();
        if distance(game::camera_position(), vector(self.scene.camera)) > 30.0 {
            return false;
        }
        let mut found = false;
        for placed in self.placed.iter_mut().filter(|p| p.prop.ground && p.floor.is_none()) {
            // From below the prop where it hangs now, so that it does not hit itself.
            let half = (placed.bounds.1[2] - placed.bounds.0[2]) / 2.0;
            let [right, ahead, up] = placed.prop.at;
            let from = self.scene.point([right, ahead, up - half - 0.05]);
            if let Some(hit) = ray(vector(from), vector([from[0], from[1], from[2] - 60.0])) {
                placed.floor = Some(hit.z);
                placed.put(&self.scene, 0.0);
                found = true;
            }
        }
        found
    }

    fn move_props(&self) {
        let t = self.seconds();
        for placed in self.placed.iter().filter(|p| p.moves()) {
            placed.put(&self.scene, t);
        }
    }

    fn take_down(&mut self) {
        for placed in self.placed.drain(..) {
            game::delete(placed.entity, placed.prop.vehicle);
        }
    }

    /// `state = ready` is what the launcher waits to see.
    fn report(&self, state: &str) {
        let mut text = format!(
            "state = {state}\nscene = {}\nplaced = {}\nmissing = {}\n",
            self.scene.id,
            self.placed.len(),
            self.missing.join(", ")
        );
        for placed in &self.placed {
            let (low, high) = placed.bounds;
            let _ = write!(
                text,
                "prop = {} ; {:.2} x {:.2} x {:.2} m",
                placed.prop.models.join("|"),
                high[0] - low[0],
                high[1] - low[1],
                high[2] - low[2]
            );
            if placed.prop.ground {
                let _ = match placed.floor {
                    Some(z) => write!(text, " ; ground {z:.2}"),
                    None => write!(text, " ; no ground yet"),
                };
            }
            text.push('\n');
        }
        write_status(&text);
    }
}

fn write_status(text: &str) {
    if let Some(file) = std::env::var_os("OMEGA_TEST_SCENE_STATUS") {
        // Nobody to tell when it fails; the launcher then says the scene was not placed.
        let _ = std::fs::write(file, text);
    }
}

/// Every scene file, by name, and what is wrong with the others.
fn read_scenes() -> (Vec<Scene>, Vec<String>) {
    let (mut scenes, mut wrong) = (Vec::new(), Vec::new());
    let folder = std::env::var_os("OMEGA_TEST_SCENES").map(PathBuf::from).unwrap_or_default();
    let mut files: Vec<_> = std::fs::read_dir(folder).into_iter().flatten().flatten().map(|entry| entry.path()).collect();
    files.sort();
    for file in files.iter().filter(|file| file.extension().is_some_and(|e| e == "txt")) {
        let id = file.file_stem().unwrap_or_default().to_string_lossy();
        match std::fs::read_to_string(file).map_err(|e| e.to_string()).and_then(|text| Scene::parse(&id, &text).map_err(|e| e.to_string())) {
            Ok(scene) => scenes.push(scene),
            Err(error) => wrong.push(format!("{id}: {error}")),
        }
    }
    (scenes, wrong)
}

fn stop(reason: &str) -> ! {
    write_status(&format!("state = failed\nreason = {reason}\n"));
    notify(reason);
    // A script never returns.
    loop {
        wait(1000);
    }
}

pub fn run() -> ! {
    let (scenes, wrong) = read_scenes();
    let wanted = std::env::var("OMEGA_TEST_SCENE").unwrap_or_default();
    let Some(first) = scenes.iter().position(|scene| scene.id == wanted) else {
        stop(&format!("No test scene \"{wanted}\". {}", wrong.join("; ")));
    };
    while game::player().is_none() {
        wait(250);
    }
    if std::env::var("OMEGA_TEST_SCENE_BENCH").is_ok_and(|v| v == "1") {
        benchmark(scenes[first].clone())
    } else {
        by_hand(&scenes, first)
    }
}

/// VIrage has the camera, the hour and the weather.
fn benchmark(scene: Scene) -> ! {
    let mut show = Show::new(scene);
    show.report("placing");
    show.place(|_| {});
    show.report("ready");
    loop {
        show.follow_benchmark();
        if show.find_ground() {
            show.report("ready");
        }
        show.move_props();
        wait(0);
    }
}

/// Whether this build's camera angles are degrees: the one under which the game's own camera looks
/// at the player. Entity angles are radians, so that is the answer when it cannot be told.
fn camera_in_degrees(player: Entity) -> bool {
    let mut lead = 0.0;
    for _ in 0..60 {
        let (at, angles) = game::gameplay_camera();
        if angles.x.abs() > 1.6 || angles.z.abs() > 6.4 {
            return true;
        }
        let target = game::position(player);
        let to = [target.x - at.x, target.y - at.y, target.z + 0.4 - at.z];
        let looks = |pitch: f32, yaw: f32| {
            -yaw.sin() * pitch.cos() * to[0] + yaw.cos() * pitch.cos() * to[1] + pitch.sin() * to[2]
        };
        lead += looks(angles.x.to_radians(), angles.z.to_radians()) - looks(angles.x, angles.z);
        wait(0);
    }
    lead > 30.0
}

struct Keys {
    down: [bool; 4],
}

impl Keys {
    /// Page Up, Page Down, End and Home.
    const KEYS: [i32; 4] = [0x21, 0x22, 0x23, 0x24];

    /// Which of them went down with Ctrl and Shift held.
    fn pressed(&mut self) -> Option<i32> {
        let held = key_down(0x11) && key_down(0x10);
        let mut pressed = None;
        for (was, key) in self.down.iter_mut().zip(Self::KEYS) {
            let is = held && key_down(key);
            if is && !*was {
                pressed = Some(key);
            }
            *was = is;
        }
        pressed
    }
}

/// The plugin has everything. The player stands still, wherever the save left them.
fn by_hand(scenes: &[Scene], first: usize) -> ! {
    // The first seconds after loading belong to the game's own scripts and its fade.
    wait(5000);
    let mut keys = Keys { down: [false; 4] };
    let mut at = first;
    let mut before: Option<Before> = None;
    let mut show: Option<Show> = None;
    let mut next = Some(first);
    loop {
        if let Some(index) = next.take() {
            if let Some(mut old) = show.take() {
                old.take_down();
            }
            at = index;
            if before.is_none() {
                let Some(player) = game::player() else {
                    wait(250);
                    next = Some(index);
                    continue;
                };
                let degrees = camera_in_degrees(player);
                game::freeze(player, true);
                let Some(camera) = Camera::new(degrees) else {
                    game::freeze(player, false);
                    stop("The game gave no camera for the test scene.");
                };
                before = Some(Before { camera, player });
            }
            let scene = scenes[index].clone();
            notify(&format!("Test scene {} of {}: {}", index + 1, scenes.len(), scene.name));
            game::hold_clock(scene.hour);
            game::hold_weather(&scene.weather);
            game::set_wind(scene.wind);
            let mut new = Show::new(scene);
            new.report("placing");
            new.place(|scene| {
                if let Some(before) = &before {
                    before.camera.look(vector(scene.camera), scene.pitch, scene.yaw);
                }
            });
            new.report("ready");
            if !new.missing.is_empty() {
                notify(&format!("Not in this game: {}", new.missing.join(", ")));
            }
            show = Some(new);
        }
        if let (Some(show), Some(before)) = (&mut show, &before) {
            before.camera.look(vector(show.scene.camera_at(show.seconds())), show.scene.pitch, show.scene.yaw);
            if show.find_ground() {
                show.report("ready");
            }
            show.move_props();
        }
        match keys.pressed() {
            Some(0x21) => next = Some((at + scenes.len() - 1) % scenes.len()),
            Some(0x22) => next = Some((at + 1) % scenes.len()),
            // Home: this one again, from its start.
            Some(0x24) => match &mut show {
                Some(show) => show.began = Instant::now(),
                None => next = Some(at),
            },
            // End: back to the player.
            Some(_) => {
                if let Some(mut old) = show.take() {
                    old.take_down();
                    old.report("off");
                }
                if let Some(before) = before.take() {
                    before.camera.close();
                    game::freeze(before.player, false);
                    game::release_clock();
                    game::release_weather();
                }
            }
            None => {}
        }
        wait(0);
    }
}
