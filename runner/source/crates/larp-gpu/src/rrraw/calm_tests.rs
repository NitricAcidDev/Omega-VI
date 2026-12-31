//! The title's evening-out of water, over made-up pictures and a made-up harbour at night, on the card.
use super::super::harbour::*;
use super::*;
use crate::rrraw::energy::{BufferSlice, GUIDES_READ};
use crate::rrraw::energy::tests::{Fixture, READ, Readback, bytes_u16, bytes_u32, packed};
use crate::rrraw::hit::Camera;
use windows::Win32::Graphics::Direct3D12::D3D12_RESOURCE_STATE_UNORDERED_ACCESS as UAV;

const NEAR: f32 = 0.1;
const EXPOSURE: f32 = 1.6;
const NO_RAY: u32 = u32::MAX;

fn half(x: f32) -> u16 {
    let bits = x.abs().to_bits();
    let sign = if x < 0.0 { 0x8000 } else { 0 };
    if bits < 0x3880_0000 { sign } else { sign | ((bits - 0x3800_0000) >> 13).min(0x7bff) as u16 }
}

fn halves<const N: usize>(texels: impl Iterator<Item = [f32; N]>) -> Vec<u8> {
    bytes_u16(texels.flatten().map(half))
}

/// A frame's rays, as the title's textures have them.
struct Rays<'a> {
    size: [u32; 2],
    light: &'a [V3],
    owners: &'a [u32],
    hit: &'a [f32],
    depth: &'a [f32],
}

/// The two views a frame's water is reprojected with: numbers where the title's program has them.
#[derive(Clone, Copy)]
struct Views {
    eye: [f32; 11],
    back: [f32; 12],
}

impl Views {
    /// `now`'s own way through a pixel, and the way back into the picture of `then`.
    fn of(now: &View, then: &View) -> Self {
        let [right, up, ahead] = now.axes();
        let size = now.size.map(|n| n as f32);
        let across = [size[0] * 0.5 / now.focal, size[1] * 0.5 / now.focal];
        let shake = [2.0 * now.jitter[0] / size[0], -2.0 * now.jitter[1] / size[1]];
        // The depths of the test are `NEAR` over the way ahead.
        let mut eye = [-NEAR, -1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0];
        for i in 0..3 {
            let [x, y] = [right[i] * across[0], up[i] * across[1]];
            eye[2 + i * 3..5 + i * 3].copy_from_slice(&[x, y, ahead[i] + shake[0] * x + shake[1] * y]);
        }
        let [right, up, ahead] = then.axes();
        let moved: V3 = std::array::from_fn(|i| now.place[i] - then.place[i]);
        let row = |axis: V3, scale: f32| [axis[0] * scale, axis[1] * scale, axis[2] * scale, dot(axis, moved) * scale];
        let (x, y, w) = (row(right, 1.0 / across[0]), row(up, 1.0 / across[1]), row(ahead, 1.0));
        let shake = [2.0 * then.jitter[0] / size[0], -2.0 * then.jitter[1] / size[1]];
        let mut back = [0.0; 12];
        for i in 0..4 {
            (back[i], back[4 + i], back[8 + i]) = (x[i] - shake[0] * w[i], y[i] - shake[1] * w[i], w[i]);
        }
        Self { eye, back }
    }

    /// The title's own buffers with them.
    fn buffers(&self) -> [Vec<u8>; 2] {
        let place = |bytes: usize, at: &[usize], values: &[f32]| {
            let mut data = vec![0xffu8; bytes];
            for (&at, value) in at.iter().zip(values) {
                data[at..at + 4].copy_from_slice(&value.to_le_bytes());
            }
            data
        };
        [place(EYE_BYTES, &EYE_AT, &self.eye), place(BACK_BYTES, &BACK_AT, &self.back)]
    }
}

struct Bench {
    f: Fixture,
    pass: ComputePass,
}

impl Bench {
    fn new() -> Self {
        Self::on(Fixture::new())
    }

    fn on(f: Fixture) -> Self {
        let pass = f.pass(&root(), PACKING, SOURCE);
        Self { f, pass }
    }

    /// Records the pass over a frame: what is read back has the packed light of every pixel, which
    /// was `there` before.
    fn even(&mut self, kept: &Kept, present: u64, rays: &Rays<'_>, views: &Views, on_card: bool, how: How, there: u32) -> Readback {
        let (f, size) = (&mut self.f, rays.size);
        let samples = bytes_u32(rays.light.iter().flat_map(|c| [c[0], c[1], c[2], 1.0]).map(f32::to_bits));
        let samples = f.texture(size, DXGI_FORMAT_R32G32B32A32_FLOAT, 16, &samples, READ, false);
        let owners = f.texture(size, DXGI_FORMAT_R32_UINT, 4, &bytes_u32(rays.owners.iter().copied()), READ, false);
        let hit = f.texture(size, DXGI_FORMAT_R16G16_FLOAT, 4, &halves(rays.hit.iter().map(|&h| [h, 0.0])), READ, false);
        let depth = f.texture(size, DXGI_FORMAT_R32_FLOAT, 4, &bytes_u32(rays.depth.iter().map(|d| d.to_bits())), READ, false);
        let exposure = f.texture([1, 1], DXGI_FORMAT_R32_FLOAT, 4, &EXPOSURE.to_le_bytes(), READ, false);
        let targets: [ID3D12Resource; 2] = std::array::from_fn(|_| {
            f.texture(size, DXGI_FORMAT_R32_UINT, 4, &bytes_u32(vec![there; rays.light.len()]), UAV, true)
        });
        let scales = [2.0f32, 0.5];
        let mut buffers = Vec::new();
        if on_card {
            let words = scales.iter().flat_map(|x| x.to_le_bytes()).collect::<Vec<_>>();
            buffers.push(f.upload(&words));
            buffers.extend(views.buffers().iter().map(|data| f.upload(data)));
        }
        let slice = |which: usize, size: usize| BufferSlice { resource: &buffers[which], offset: 0, size: size as u32 };
        let inputs = Inputs {
            layer: layers::Inputs {
                samples: &samples, sample_format: DXGI_FORMAT_R32G32B32A32_FLOAT, sample_srv: None, owners: &owners, owner_srv: None,
            },
            hit: &hit,
            depth: &depth,
            exposure: &exposure,
            exposure_srv: None,
            scales: if on_card { Constants::Gpu(slice(0, 8)) } else { Constants::Cpu(scales) },
            eye: if on_card { Constants::Gpu(slice(1, EYE_BYTES)) } else { Constants::Cpu(views.eye) },
            back: if on_card { Constants::Gpu(slice(2, BACK_BYTES)) } else { Constants::Cpu(views.back) },
        };
        let step = step(kept, present, inputs, targets.each_ref().map(packed), size, 0x444, 1.0, how).unwrap();
        // SAFETY: an open list, and a texture `kept` holds until it has run.
        unsafe { f.list.ResourceBarrier(&[turned(step.next, true)]) };
        f.dispatch(&self.pass, &step.reads, &step.writes, &step.words, groups(size, 8), OutputState::Uav);
        unsafe { f.list.ResourceBarrier(&[turned(step.next, false)]) };
        f.read(&targets[0], 4, UAV)
    }
}

fn unpacked(word: u32) -> V3 {
    let scale = 2f32.powi((word >> 27) as i32 - 24);
    [0, 9, 18].map(|shift| ((word >> shift) & 511) as f32 * scale)
}

fn light(readback: &Readback) -> Vec<V3> {
    readback.u32_words().into_iter().map(unpacked).collect()
}

const STILL: View = View { size: [24, 16], focal: 772.0, place: [0.0, 0.0, 3.6], pitch: 0.2, yaw: 0.0, jitter: [0.0; 2] };

/// Flat water in one light, seen by an eye that does not move.
struct Pond {
    light: Vec<V3>,
    owners: Vec<u32>,
    hit: Vec<f32>,
    depth: Vec<f32>,
}

impl Pond {
    fn new(light: f32) -> Self {
        let n = STILL.size[0] * STILL.size[1];
        Self { light: vec![[light; 3]; n], owners: vec![0x8000_0000; n], hit: vec![100.0; n], depth: vec![NEAR / 10.0; n] }
    }
    fn rays(&self) -> Rays<'_> {
        Rays { size: STILL.size.map(|n| n as u32), light: &self.light, owners: &self.owners, hit: &self.hit, depth: &self.depth }
    }
}

/// Within what the packed format keeps.
fn near(a: f32, b: f32) -> bool {
    (a - b).abs() <= 0.01 * b.abs() + 1e-4
}

#[test]
fn rrraw_calm_water_leaves_even_light_as_it_is_and_what_has_no_ray_to_the_title() {
    let mut b = Bench::new();
    let kept = Kept::new(&b.f.device, STILL.size.map(|n| n as u32)).unwrap();
    let mut pond = Pond::new(0.25);
    pond.owners[5] = NO_RAY;
    let views = Views::of(&STILL, &STILL);
    let there = 0x1234_5678;
    let frames: Vec<_> = (0..3).map(|n| b.even(&kept, 10 + n, &pond.rays(), &views, false, AS_TITLE, there)).collect();
    b.f.run();
    for frame in &frames {
        for (i, &word) in frame.u32_words().iter().enumerate() {
            if i == 5 {
                assert_eq!(word, there);
            } else {
                assert!(unpacked(word).iter().all(|&c| near(c, 0.25)), "{i}: {:?}", unpacked(word));
            }
        }
    }
}

#[test]
fn rrraw_calm_water_holds_a_lone_bright_ray_back_and_a_gap_or_a_turn_of_the_switch_forgets() {
    const AT: usize = 8 * 24 + 12;
    let mut b = Bench::new();
    let kept = Kept::new(&b.f.device, STILL.size.map(|n| n as u32)).unwrap();
    let dark = Pond::new(0.05);
    let mut lit = Pond::new(0.05);
    lit.light[AT] = [100.0; 3];
    let views = Views::of(&STILL, &STILL);
    let shown = [(&dark, 10), (&lit, 11), (&dark, 12), (&lit, 40), (&lit, 41), (&lit, 42), (&lit, 43)]
        .map(|(pond, present)| b.even(&kept, present, &pond.rays(), &views, false, AS_TITLE, 0));
    b.f.run();
    let at = shown.each_ref().map(|frame| light(frame)[AT][0]);
    // The scales let light in at twice its number: a hundred counts as two hundred.
    let tone = |x: f32| 2.0 * x / (1.0 + 0.05 * EXPOSURE * 2.0 * x);
    let whole = |x: f32| x / (1.0 - 0.05 * EXPOSURE * x) / 2.0;
    assert!(near(at[0], 0.05));
    // Half of the ray and half of the dark frame before, which is within a deviation of what is around it.
    let (bright, dim) = (tone(100.0), tone(0.05));
    let mean = (bright + 8.0 * dim) / 9.0;
    let deviation = ((bright * bright + 8.0 * dim * dim) / 9.0 - mean * mean).sqrt();
    let held = dim.clamp(mean - deviation, mean + deviation);
    assert!((at[1] / whole(0.5 * (bright + held)) - 1.0).abs() < 0.05, "{} for {}", at[1], whole(0.5 * (bright + held)));
    assert!(at[1] < 15.0, "a lone ray shows at a small part of its light: {}", at[1]);
    assert!(near(at[2], 0.05), "and is gone behind it, held to what is around: {}", at[2]);
    // Nothing is known of the frame before: the ray is shown.
    assert!(at[3] > 90.0, "{}", at[3]);
    // A lamp that stays is there again within a few frames, as far as what is around it lets it.
    assert!(at[6] > at[1], "{at:?}");
}

/// The same rays in each case, with a past of its own for each filter.
fn pond_frames<const N: usize>(ponds: &[Pond], ways: [How; N]) -> [Vec<Vec<V3>>; N] {
    let mut b = Bench::new();
    let size = STILL.size.map(|n| n as u32);
    let views = Views::of(&STILL, &STILL);
    let runs = ways.map(|how| {
        let kept = Kept::new(&b.f.device, size).unwrap();
        let shown: Vec<_> = ponds.iter().enumerate()
            .map(|(n, pond)| b.even(&kept, 10 + n as u64, &pond.rays(), &views, false, how, 0)).collect();
        (shown, kept)
    });
    b.f.run();
    runs.map(|(shown, _)| shown.iter().map(light).collect())
}

/// A small lamp is met by one ray in a few dozen, by others in every frame. Looking farther around
/// keeps what was seen of it.
#[test]
fn rrraw_steady_water_changes_less_where_few_rays_meet_a_lamp() {
    const FRAMES: usize = 14;
    let mut random = Random::new(21);
    let ponds: Vec<_> = (0..FRAMES).map(|_| {
        let mut pond = Pond::new(0.02);
        pond.light.iter_mut().for_each(|c| if random.next() < 0.04 { *c = [6.0; 3] });
        pond
    }).collect();
    let [title, steady, ripples] = pond_frames(&ponds, [AS_TITLE, STEADY, RIPPLES]).map(|shown| {
        let frames = &shown[FRAMES - 6..];
        let mean = frames.iter().flatten().map(|c| c[0]).sum::<f32>() / (6 * ponds[0].light.len()) as f32;
        (flash(frames), mean)
    });
    println!("flash and light: as the title {title:?} steady {steady:?} ripples {ripples:?}");
    for (name, result) in [("steady", steady), ("ripples", ripples)] {
        assert!(result.0 < 0.7 * title.0, "{name} {result:?} {title:?}");
        assert!(result.1 > 0.5 * title.1, "the lamp is still there: {name} {result:?} {title:?}");
    }
}

#[test]
fn rrraw_ripples_without_a_lamp_are_as_the_title_filters_them() {
    let wave = [0.02, 0.03, 0.04, 0.05, 0.04, 0.03];
    let ponds: Vec<_> = (0..6).map(|n| {
        let mut pond = Pond::new(0.02);
        for (i, c) in pond.light.iter_mut().enumerate() {
            let (x, y) = (i % STILL.size[0], i / STILL.size[0]);
            *c = std::array::from_fn(|k| wave[(x + 2 * y + n + k) % wave.len()]);
        }
        pond
    }).collect();
    let [title, ripples] = pond_frames(&ponds, [AS_TITLE, RIPPLES]);
    for (n, (title, ripples)) in title.iter().zip(&ripples).enumerate() {
        for (i, (a, b)) in title.iter().zip(ripples).enumerate() {
            assert!((0..3).all(|k| (a[k] - b[k]).abs() <= 1e-4), "frame {n} pixel {i}: {a:?} {b:?}");
        }
    }
}

#[test]
fn rrraw_calm_water_takes_its_numbers_from_the_card_or_as_told_alike() {
    let mut b = Bench::new();
    let size = STILL.size.map(|n| n as u32);
    let mut random = Random::new(9);
    let mut ponds = Vec::new();
    for _ in 0..3 {
        let mut pond = Pond::new(0.0);
        pond.light.iter_mut().for_each(|c| *c = std::array::from_fn(|_| random.next() * random.next() * 4.0));
        ponds.push(pond);
    }
    let eye = |n: usize| View { place: [0.02 * n as f32, 0.0, 3.6], jitter: [random_step(n), -random_step(n + 7)], ..STILL };
    let [told, card] = [false, true].map(|on_card| {
        let kept = Kept::new(&b.f.device, size).unwrap();
        let shown: Vec<_> = (0..3).map(|n| {
            let views = Views::of(&eye(n + 1), &eye(n));
            b.even(&kept, 10 + n as u64, &ponds[n].rays(), &views, on_card, AS_TITLE, 0)
        }).collect();
        (shown, kept)
    });
    b.f.run();
    for (told, card) in told.0.iter().zip(&card.0) {
        assert_eq!(told.u32_words(), card.u32_words());
    }
}

fn random_step(n: usize) -> f32 {
    Random::new(n as u64 + 1).next() - 0.5
}

fn camera(view: &View) -> Camera {
    let [right, up, forward] = view.axes();
    let row = |v: V3| [v[0], v[1], v[2], 0.0];
    let view_to_world = [row(right), row(up), row(forward.map(|x| -x)), [0.0, 0.0, 0.0, 1.0]];
    let size = view.size.map(|n| n as f32);
    Camera {
        // A turn: its transpose turns back.
        world_to_view: std::array::from_fn(|r| std::array::from_fn(|c| view_to_world[c][r])),
        view_to_world,
        position: view.place,
        projection: [
            [2.0 * view.focal / size[0], 0.0, 0.0, 0.0],
            [0.0, 2.0 * view.focal / size[1], 0.0, 0.0],
            [0.0, 0.0, 0.0, -1.0],
            [0.0, 0.0, NEAR, 0.0],
        ],
        jitter: [2.0 * view.jitter[0] / size[0], -2.0 * view.jitter[1] / size[1]],
    }
}

fn across<T: Send>(count: usize, make: impl Fn(usize, &mut Random) -> T + Sync, seed: u64) -> Vec<T> {
    let (threads, make) = (8, &make);
    let part = count.div_ceil(threads);
    std::thread::scope(|scope| {
        let parts: Vec<_> = (0..threads).map(|t| scope.spawn(move || {
            let mut random = Random::new(seed * 64 + t as u64 + 1);
            (t * part..((t + 1) * part).min(count)).map(|i| make(i, &mut random)).collect::<Vec<T>>()
        })).collect();
        parts.into_iter().flat_map(|part| part.join().unwrap()).collect()
    })
}

fn world() -> World {
    World { waves: Waves::new(9.0, 0.15, 0.10, 7), shore: Shore::new(11) }
}

fn texels(world: &World, view: &View, time: f32, seed: u64) -> Vec<Texel> {
    let axes = view.axes();
    let [wide, high] = view.size;
    across(wide * high, |i, random| world.texel(view, &axes, i % wide, i / wide, time, 0.6, random), seed)
}

/// The rays of the harbour's water, evened out.
fn evened(b: &mut Bench, kept: &Kept, present: u64, [now, then]: [&View; 2], told: &[Texel], how: How) -> Readback {
    let of = |f: &dyn Fn(&Texel) -> f32| told.iter().map(f).collect::<Vec<_>>();
    let owners: Vec<_> = told.iter().map(|p| if p.water { 0x8000_0000 } else { NO_RAY }).collect();
    let rays = Rays {
        size: now.size.map(|n| n as u32),
        light: &told.iter().map(|p| p.color).collect::<Vec<_>>(),
        owners: &owners,
        hit: &of(&|p| p.hit),
        depth: &of(&|p| if p.water { NEAR / p.depth } else { 0.0 }),
    };
    b.even(kept, present, &rays, &Views::of(now, then), false, how, 0)
}

/// As a screen shows it.
fn tone(c: V3) -> V3 {
    c.map(|c| { let c = c * EXPOSURE; c / (1.0 + c) })
}

fn apart(a: &[V3], b: &[V3]) -> f32 {
    let sum: f32 = a.iter().zip(b).map(|(a, b)| {
        let (a, b) = (tone(*a), tone(*b));
        (0..3).map(|k| (a[k] - b[k]).powi(2)).sum::<f32>()
    }).sum();
    (sum / (3 * a.len()) as f32).sqrt()
}

/// What is there for one frame only.
fn flash(frames: &[Vec<V3>]) -> f32 {
    frames.windows(3).map(|w| {
        let between: Vec<V3> = w[0].iter().zip(&w[2]).map(|(a, b)| std::array::from_fn(|k| 0.5 * (a[k] + b[k]))).collect();
        apart(&w[1], &between)
    }).sum::<f32>() / (frames.len() - 2) as f32
}

/// The frame before is found where the mirrored lamps were, however the eye moves: with it water
/// changes less than its rays do, and less than with a frame before looked for in the wrong place.
#[test]
fn rrraw_calm_water_follows_what_is_mirrored_as_the_eye_moves() {
    let world = world();
    let size = [400usize, 280];
    let mut b = Bench::new();
    let at = |n: usize, shake: bool| {
        let mut random = Random::new(n as u64 + 40);
        let jitter = if shake { [random.next() - 0.5, random.next() - 0.5] } else { [0.0; 2] };
        // Eight metres a second along the shore, turning.
        View { size, focal: 772.0, place: [8.0 * n as f32 / 36.0, 0.0, 3.6], pitch: 0.2, yaw: 0.004 * n as f32, jitter }
    };
    let told: Vec<_> = (0..6).map(|n| texels(&world, &at(n, true), 5.0 + n as f32 / 36.0, n as u64 + 1)).collect();
    let extent = size.map(|n| n as u32);
    let [right, wrong] = [true, false].map(|follows| {
        let kept = Kept::new(&b.f.device, extent).unwrap();
        let frames: Vec<_> = (0..6).map(|n| {
            let before = if follows { at(n.max(1) - 1, true) } else { at(n, true) };
            evened(&mut b, &kept, 10 + n as u64, [&at(n, true), &before], &told[n], AS_TITLE)
        }).collect();
        (frames, kept)
    });
    b.f.run();
    // The wheel's column, which every frame's rays find.
    let inner: Vec<usize> = (0..size[0] * size[1]).filter(|i| (40..360).contains(&(i % size[0])) && (40..240).contains(&(i / size[0])) && told[5][*i].water).collect();
    let pick = |frame: &[V3]| inner.iter().map(|&i| frame[i]).collect::<Vec<_>>();
    let axes = at(5, false).axes();
    let truth = across(inner.len(), |n, random| {
        world.truth(&at(5, false), &axes, inner[n] % size[0], inner[n] / size[0], 1.0, 25, 5.0 + 5.0 / 36.0, random)
    }, 77);
    let shown = |frame: &[V3]| pick(frame).iter().zip(&inner).map(|(c, &i)| c.map(|c| c * told[5][i].fresnel)).collect::<Vec<_>>();
    let own = shown(&told[5].iter().map(|p| p.color).collect::<Vec<_>>());
    let [right, wrong] = [right, wrong].map(|(frames, _)| shown(&light(&frames[5])));
    let [own, right, wrong] = [own, right, wrong].map(|of| apart(&of, &truth));
    println!("off the truth: own rays {own} evened out {right} by a wrong way back {wrong}");
    assert!(right < 0.85 * own && right < wrong);
}

/// The time of the pass, over a picture of nothing but water.
#[test]
#[ignore = "a measurement"]
fn rrraw_time_of_calm_water() {
    let mut b = Bench::new();
    let view = View { size: [1280, 720], pitch: 0.5, ..STILL };
    let kept = Kept::new(&b.f.device, [1280, 720]).unwrap();
    let rough = texels(&world(), &view, 5.0, 1);
    let desc = D3D12_QUERY_HEAP_DESC { Type: D3D12_QUERY_HEAP_TYPE_TIMESTAMP, Count: 2, NodeMask: 0 };
    let mut heap: Option<ID3D12QueryHeap> = None;
    unsafe { b.f.device.CreateQueryHeap(&desc, &mut heap).unwrap() };
    let heap = heap.unwrap();
    const TIMES: u64 = 12;
    let mut reads = vec![evened(&mut b, &kept, 1, [&view, &view], &rough, AS_TITLE)];
    // (The uploads and the copy back of each frame are in it too: the least of what it can say is the most it costs.)
    unsafe { b.f.list.EndQuery(&heap, D3D12_QUERY_TYPE_TIMESTAMP, 0) };
    for n in 0..TIMES {
        reads.push(evened(&mut b, &kept, 2 + n, [&view, &view], &rough, AS_TITLE));
    }
    unsafe { b.f.list.EndQuery(&heap, D3D12_QUERY_TYPE_TIMESTAMP, 1) };
    let back = b.f.readback_buffer(16);
    unsafe { b.f.list.ResolveQueryData(&heap, D3D12_QUERY_TYPE_TIMESTAMP, 0, 2, &back, 0) };
    b.f.run();
    let ticks = unsafe {
        let mut ptr = std::ptr::null_mut();
        back.Map(0, None, Some(&mut ptr)).unwrap();
        ptr.cast::<[u64; 2]>().read()
    };
    println!("calm water 1280x720, with its uploads: {:.3} ms a frame", (ticks[1] - ticks[0]) as f64 / b.f.ticks_a_second() as f64 * 1000.0 / TIMES as f64);
}

fn save(name: &str, [wide, high]: [usize; 2], parts: &[&[V3]]) {
    let Ok(folder) = std::env::var("OMEGA_TEST_PICTURES") else { return };
    let mut data = format!("P6\n{} {high}\n255\n", wide * parts.len()).into_bytes();
    for y in 0..high {
        for part in parts {
            data.extend(part[y * wide..(y + 1) * wide].iter().flat_map(|c| tone(*c)).map(|c| (c.max(0.0).powf(1.0 / 2.2) * 255.0) as u8));
        }
    }
    std::fs::write(format!("{folder}/{name}.ppm"), data).unwrap();
}

/// How a picture for the denoiser is made of the harbour's rays, and what it is told of them.
#[derive(Clone, Copy)]
struct Way {
    name: &'static str,
    /// The water evened out so; none: its own rays.
    how: Option<How>,
    /// The water has no depth of its own in what the denoiser is told, as in the title's depth.
    no_depth: bool,
    /// The denoiser is told how what is mirrored moves.
    motion: bool,
}

/// The harbour through the real denoiser: how far each way of showing the water is from what a
/// perfect picture would show, how much it changes from frame to frame, and how much of it is there
/// for one frame only.
#[test]
#[ignore = "needs LARP_DLSS_PATH; run in a process of its own"]
fn rrraw_the_harbour_through_ray_reconstruction() {
    use crate::dlss::offline::{Frame, Offline};
    use windows::core::Interface;
    const FRAMES: usize = 40;
    const LAST: usize = 6;
    let own = Way { name: "own rays", how: None, no_depth: false, motion: false };
    let ways = [
        own,
        Way { name: "own rays, no depth", no_depth: true, ..own },
        Way { name: "own rays, no depth, motion", no_depth: true, motion: true, ..own },
        Way { name: "as the title", how: Some(AS_TITLE), no_depth: true, ..own },
        Way { name: "as the title, motion", how: Some(AS_TITLE), no_depth: true, motion: true, ..own },
        Way { name: "more of before, motion", how: Some(How { before: 0.8, ..AS_TITLE }), no_depth: true, motion: true, ..own },
        Way { name: "steady", how: Some(STEADY), no_depth: true, ..own },
        Way { name: "ripples", how: Some(RIPPLES), no_depth: true, ..own },
    ];
    let host = crate::host::host().unwrap();
    let world = world();
    let (size, out) = ([640usize, 360usize], [960usize, 540usize]);
    let (render, output) = (size.map(|n| n as u32), out.map(|n| n as u32));
    let mut random = Random::new(5);
    let shakes: Vec<[f32; 2]> = (0..32).map(|_| [random.next() - 0.5, random.next() - 0.5]).collect();
    let at = |n: usize| 5.0 + n as f32 / 36.0;
    // Standing, and along the shore as someone who runs.
    for speed in [0.0f32, 5.0] {
        let step = speed / 36.0;
        let eye = |n: usize| View {
            size, focal: 772.0, place: [step * n as f32, 0.0, 3.6], pitch: 0.24, yaw: 0.0, jitter: shakes[n % 32],
        };
        let mut made: Vec<_> = ways.iter().map(|_| {
            let mut f = Fixture::on_device(host.device.clone());
            let picture = f.texture(output, DXGI_FORMAT_R16G16B16A16_FLOAT, 8, &vec![0u8; out[0] * out[1] * 8], UAV, true);
            f.run();
            (Offline::new(render, output), Kept::new(&host.device, render).unwrap(), picture, Vec::new())
        }).collect();
        for n in 0..FRAMES {
            let (now, then) = (eye(n), eye(n.max(1) - 1));
            let told = texels(&world, &now, at(n), n as u64 + 1);
            for (way, (cleaner, kept, picture, last)) in ways.iter().zip(&mut made) {
                let shown: Vec<V3> = if let Some(how) = way.how {
                    let mut b = Bench::on(Fixture::on_device(host.device.clone()));
                    let read = evened(&mut b, kept, n as u64 + 10, [&now, &then], &told, how);
                    b.f.run();
                    light(&read)
                } else {
                    told.iter().map(|p| p.color).collect()
                };
                let mut f = Fixture::on_device(host.device.clone());
                let mut full = |data: Vec<u8>| f.texture(render, DXGI_FORMAT_R16G16B16A16_FLOAT, 8, &data, GUIDES_READ, false);
                let color = full(halves(told.iter().zip(&shown).map(|(p, c)| {
                    let [r, g, b] = if p.water { c.map(|c| c * p.fresnel) } else { p.color };
                    [r, g, b, 1.0]
                })));
                let albedo = full(halves(told.iter().map(|p| if p.water { [0.0, 0.0, 0.0, 1.0] } else { [0.5, 0.5, 0.5, 1.0] })));
                let specular = full(halves(told.iter().map(|p| { let s = if p.water { p.fresnel } else { 0.0 }; [s, s, s, 1.0] })));
                let normals = full(halves(told.iter().map(|p| {
                    let [x, y, z] = if p.water { unit([-p.slope[0], -p.slope[1], 1.0]) } else { [0.0, -1.0, 0.0] };
                    [x, y, z, if p.water { p.rough } else { 1.0 }]
                })));
                let hit = f.texture(render, DXGI_FORMAT_R16_FLOAT, 2,
                    &halves(told.iter().map(|p| [if p.water && p.hit >= 0.0 { p.hit } else { 65504.0 }])), GUIDES_READ, false);
                let depth = f.texture(render, DXGI_FORMAT_R32_FLOAT, 4, &bytes_u32(told.iter().map(|p| match p.water {
                    true if way.no_depth => 0,
                    true => (NEAR / p.depth).to_bits(),
                    false => (NEAR / SHORE).to_bits(),
                })), GUIDES_READ, false);
                let moves = |far: &dyn Fn(&Texel) -> f32| halves(told.iter().map(|p| [step * now.focal / far(p), 0.0]));
                let vectors = f.texture(render, DXGI_FORMAT_R16G16_FLOAT, 4,
                    &moves(&|p| if p.water { p.depth } else { SHORE }), GUIDES_READ, false);
                let mirrored = f.texture(render, DXGI_FORMAT_R16G16_FLOAT, 4,
                    &moves(&|p| if p.water && p.hit >= 0.0 { p.depth + p.hit } else { SHORE * 2.0 }), GUIDES_READ, false);
                cleaner.clean(f.list.as_raw(), &Frame {
                    color: &color, output: picture, depth: &depth, vectors: &vectors, albedo: &albedo, specular: &specular,
                    normals: &normals, hit: &hit, mirrored: way.motion.then_some(&mirrored), camera: camera(&now),
                });
                let read = f.read(picture, 8, UAV);
                f.run();
                if n + LAST >= FRAMES {
                    last.push(read.u16_words().chunks_exact(4).map(|c| [c[0], c[1], c[2]].map(|h| {
                        let (e, m) = (i32::from(h >> 10 & 31), f32::from(h & 1023));
                        if e == 0 { m * 2f32.powi(-24) } else { (1.0 + m / 1024.0) * 2f32.powi(e - 15) }
                    })).collect::<Vec<V3>>());
                }
            }
        }
        let steady = |n: usize| View { jitter: [0.0; 2], ..eye(n) };
        let axes = steady(0).axes();
        let truth: Vec<Vec<V3>> = (FRAMES - LAST..FRAMES).map(|n| {
            across(out[0] * out[1], |i, random| world.truth(&steady(n), &axes, i % out[0], i / out[0], 1.5, 16, at(n), random), n as u64 + 900)
        }).collect();
        let light = |of: &[V3]| of.iter().flatten().sum::<f32>() / of.len() as f32;
        println!("{speed} m/s, truth: flash {:.4} light {:.4}", flash(&truth), light(&truth[LAST - 1]));
        for (way, (.., frames)) in ways.iter().zip(&made) {
            let steps = frames.windows(2).map(|w| apart(&w[0], &w[1])).sum::<f32>() / (LAST - 1) as f32;
            println!("{speed} m/s, {}: off the truth {:.4} frame to frame {steps:.4} flash {:.4} light {:.4}",
                way.name, apart(&frames[LAST - 1], &truth[LAST - 1]), flash(frames), light(&frames[LAST - 1]));
        }
        for n in LAST - 3..LAST {
            let mut parts: Vec<&[V3]> = vec![&truth[n]];
            parts.extend(made.iter().map(|(.., frames)| frames[n].as_slice()));
            save(&format!("harbour-{speed}-{n}"), out, &parts);
        }
    }
}
