//! The mirror over a made-up harbour at night, on the card.
use super::super::harbour::*;
use super::*;
use crate::rrraw::energy::tests::{Fixture, READ, Readback, bytes_u16, bytes_u32, packed};
use windows::Win32::Graphics::Direct3D12::D3D12_RESOURCE_STATE_UNORDERED_ACCESS as UAV;

const NEAR: f32 = 0.1;

fn half(x: f32) -> u16 {
    let bits = x.abs().to_bits();
    let sign = if x < 0.0 { 0x8000 } else { 0 };
    if bits < 0x3880_0000 { sign } else { sign | ((bits - 0x3800_0000) >> 13).min(0x7bff) as u16 }
}

fn halves<const N: usize>(texels: impl Iterator<Item = [f32; N]>) -> Vec<u8> {
    bytes_u16(texels.flatten().map(half))
}

/// A slope as the title packs normals: x in the low twelve bits, y in the next.
fn normal_word(slope: [f32; 2]) -> u32 {
    let n = [-slope[0], -slope[1], 1.0];
    let whole = n.iter().map(|x| x.abs()).sum::<f32>();
    let [x, y] = [0, 1].map(|i| ((n[i] / whole + 1.0) * 2047.5).round() as u32);
    x | (y << 12)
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

fn passes_of(f: &Fixture) -> [ComputePass; 5] {
    std::array::from_fn(|i| {
        let (root, helpers, source) = &programs()[i];
        f.pass(root, helpers, source)
    })
}

/// Records the passes of one frame; what is read back has the packed light of every pixel.
fn record(
    f: &mut Fixture, passes: &[ComputePass; 5], kept: &Kept, present: u64, size: [usize; 2], seen: &Seen, texels: &[Texel],
) -> (Readback, ID3D12Resource) {
    let size = size.map(|n| n as u32);
    let bytes = |of: &dyn Fn(&Texel) -> u32| bytes_u32(texels.iter().map(of));
    let samples = bytes_u32(texels.iter().flat_map(|p| [p.color[0], p.color[1], p.color[2], 1.0]).map(f32::to_bits));
    let samples = f.texture(size, DXGI_FORMAT_R32G32B32A32_FLOAT, 16, &samples, READ, false);
    let owners = f.texture(size, DXGI_FORMAT_R32_UINT, 4,
        &bytes(&|p| if p.water { 0x8000_0000 | normal_word(p.facet) } else { u32::MAX }), READ, false);
    let surface = f.texture(size, DXGI_FORMAT_R8G8B8A8_UNORM, 4,
        &bytes(&|p| if p.water { normal_word(p.slope) | ((p.rough * 63.0).round() as u32) << 24 } else { 0 }), READ, false);
    let depth = f.texture(size, DXGI_FORMAT_R32_FLOAT, 4,
        &bytes(&|p| if p.water { (NEAR / p.depth).to_bits() } else { 0 }), READ, false);
    let hit = f.texture(size, DXGI_FORMAT_R16G16_FLOAT, 4, &halves(texels.iter().map(|p| [p.hit, 0.0])), READ, false);
    let targets: [ID3D12Resource; 2] = std::array::from_fn(|_| {
        f.texture(size, DXGI_FORMAT_R32_UINT, 4, &bytes_u32(vec![0; texels.len()]), UAV, true)
    });
    let inputs = layers::Inputs {
        samples: &samples, sample_format: DXGI_FORMAT_R32G32B32A32_FLOAT, sample_srv: None, owners: &owners, owner_srv: None,
    };
    let water = Water { surface: &surface, depth: &depth, hit: &hit, bias: Bias::Cpu([0.0; 2]) };
    let steps = steps(kept, present, inputs, water, seen, targets.each_ref().map(packed), size, 0x444, 1.0).unwrap();
    macro_rules! dispatch {
        ($($i:literal $step:ident),*) => {$(
            let step = &steps.$step;
            f.dispatch(&passes[$i], &step.reads, &step.writes, &step.words, step.groups, step.state);
        )*};
    }
    dispatch!(0 eye, 1 add, 2 keep, 3 shrink, 4 show);
    drop(steps);
    let [first, _second] = targets;
    (f.read(&first, 4, UAV), first)
}

fn light(readback: &Readback) -> Vec<V3> {
    readback.u32_words().into_iter().map(|word| {
        let scale = 2f32.powi((word >> 27) as i32 - 24);
        [0, 9, 18].map(|shift| ((word >> shift) & 511) as f32 * scale)
    }).collect()
}

/// As a screen shows it.
fn tone(c: V3) -> V3 {
    c.map(|c| { let c = c * 1.6; c / (1.0 + c) })
}

fn apart(a: &[V3], b: &[V3]) -> f32 {
    let sum: f32 = a.iter().zip(b).map(|(a, b)| {
        let (a, b) = (tone(*a), tone(*b));
        (0..3).map(|k| (a[k] - b[k]).powi(2)).sum::<f32>()
    }).sum();
    (sum / (3 * a.len()) as f32).sqrt()
}

fn seen_by(view: &View) -> Seen {
    Seen { stamp: None, told: Some(camera(view)) }
}

#[test]
fn rrraw_the_mirror_steadies_small_lamps_and_keeps_their_light_as_the_eye_moves() {
    const WIDE: usize = 400;
    const HIGH: usize = 280;
    let world = world();
    for speed in [0.0, 6.0] {
        let mut f = Fixture::new();
        let passes = passes_of(&f);
        let mut view = View { size: [WIDE, HIGH], focal: 772.0, place: [0.0, 0.0, 3.6], pitch: 0.2, yaw: 0.0, jitter: [0.0; 2] };
        let size = view.size.map(|n| n as u32);
        let kept = Kept::new(&f.device, size).unwrap();
        let (mut told, mut frames, mut time) = (Vec::new(), Vec::new(), 0.0);
        let mut random = Random::new(3);
        for n in 0..8u64 {
            time = 5.0 + n as f32 / 36.0;
            view.place[0] = speed * n as f32 / 36.0;
            view.jitter = [random.next() - 0.5, random.next() - 0.5];
            told = texels(&world, &view, time, n + 1);
            frames.push(record(&mut f, &passes, &kept, 100 + n, view.size, &seen_by(&view), &told).0);
        }
        f.run();
        // Away from the edges, whose rays lie off this small picture's mirror.
        let inner: Vec<usize> = (0..WIDE * HIGH).filter(|i| (60..WIDE - 60).contains(&(i % WIDE)) && (40..HIGH - 40).contains(&(i / WIDE)) && told[*i].water).collect();
        let shown = |frame: usize| -> Vec<V3> {
            let light = light(&frames[frame]);
            inner.iter().map(|&i| light[i].map(|c| c * told[i].fresnel)).collect()
        };
        let own: Vec<V3> = inner.iter().map(|&i| told[i].color.map(|c| c * told[i].fresnel)).collect();
        let axes = view.axes();
        let steady = View { jitter: [0.0; 2], ..view };
        let truth = across(inner.len(), |n, random| world.truth(&steady, &axes, inner[n] % WIDE, inner[n] / WIDE, 1.0, 25, time, random), 77);
        let (last, before) = (shown(7), shown(6));
        let sum = |of: &[V3]| of.iter().flatten().sum::<f32>();
        println!("speed {speed}: light own {} mirror {} | off the truth own {} mirror {} | frame to frame {}",
            sum(&own), sum(&last), apart(&own, &truth), apart(&last, &truth), apart(&last, &before));
        assert!((0.8..1.25).contains(&(sum(&last) / sum(&own))), "the light stays");
        assert!(apart(&last, &truth) < 0.85 * apart(&own, &truth));
        assert!(apart(&last, &before) < 0.6 * apart(&own, &truth));
    }
}

#[test]
fn rrraw_the_mirror_leaves_still_water_and_what_it_has_no_view_of_as_the_rays_were() {
    let mut f = Fixture::new();
    let passes = passes_of(&f);
    let view = View { size: [64, 48], focal: 772.0, place: [0.0, 0.0, 3.6], pitch: 0.2, yaw: 0.0, jitter: [0.0; 2] };
    let kept = Kept::new(&f.device, [64, 48]).unwrap();
    let still = World { waves: Waves::new(9.0, 0.15, 0.0, 7), shore: Shore::new(11) };
    let calm = texels(&still, &view, 5.0, 1);
    let rough = texels(&world(), &view, 5.0, 1);
    let blind = Seen::default();
    let reads = [
        record(&mut f, &passes, &kept, 1, view.size, &seen_by(&view), &calm).0,
        record(&mut f, &passes, &kept, 2, view.size, &seen_by(&view), &calm).0,
        record(&mut f, &passes, &kept, 3, view.size, &blind, &rough).0,
        // And from there on again.
        record(&mut f, &passes, &kept, 4, view.size, &seen_by(&view), &rough).0,
    ];
    f.run();
    let off = |frame: usize, of: &[Texel]| {
        light(&reads[frame]).iter().zip(of).filter(|(_, p)| p.water)
            .map(|(a, p)| (0..3).map(|k| (a[k] - p.color[k]).abs() / (p.color[k] + 0.01)).fold(0.0, f32::max)).fold(0.0, f32::max)
    };
    assert!(off(1, &calm) < 0.01, "still water {}", off(1, &calm));
    assert!(off(2, &rough) < 0.01, "no view {}", off(2, &rough));
    assert!(off(3, &rough) > 0.1, "the mirror is back");
}

#[test]
fn rrraw_the_mirror_takes_the_view_the_trace_left_on_the_card_over_none() {
    use windows::core::Interface;
    let mut f = Fixture::new();
    let passes = passes_of(&f);
    let view = View { size: [64, 48], focal: 772.0, place: [40.0, 7.0, 3.6], pitch: 0.2, yaw: 0.1, jitter: [0.25, -0.125] };
    let rough = texels(&world(), &view, 5.0, 1);
    let (stamp, clock) = (hit::boot_stamp(&f.device).unwrap(), hit::buffer(&f.device).unwrap());
    let native: ID3D12GraphicsCommandList2 = f.list.cast().unwrap();
    let drawn = hit::View { frame: 9, depth_serial: 1, render: [64, 48] };
    hit::present_on(&native, &clock, 9);
    hit::mark_boot_on(&native, &stamp, &clock, camera(&view), drawn, false);
    let stamped = Seen { stamp: Some([stamp, clock.clone()]), told: None };
    let kept = [Kept::new(&f.device, [64, 48]).unwrap(), Kept::new(&f.device, [64, 48]).unwrap()];
    let by_stamp = record(&mut f, &passes, &kept[0], 1, view.size, &stamped, &rough).0;
    let by_word = record(&mut f, &passes, &kept[1], 1, view.size, &seen_by(&view), &rough).0;
    hit::present_on(&native, &clock, 10);
    let stale = record(&mut f, &passes, &kept[0], 2, view.size, &stamped, &rough).0;
    f.run();
    assert_eq!(by_stamp.u32_words(), by_word.u32_words());
    assert_ne!(by_stamp.u32_words(), stale.u32_words(), "a stamp of the frame before is none");
}

/// The time of all five passes, over a picture of nothing but water.
#[test]
#[ignore = "a measurement"]
fn rrraw_time_of_the_water_mirror() {
    let mut f = Fixture::new();
    let passes = passes_of(&f);
    let view = View { size: [1280, 720], focal: 772.0, place: [0.0, 0.0, 3.6], pitch: 0.5, yaw: 0.0, jitter: [0.0; 2] };
    let kept = Kept::new(&f.device, [1280, 720]).unwrap();
    let rough = texels(&world(), &view, 5.0, 1);
    let desc = D3D12_QUERY_HEAP_DESC { Type: D3D12_QUERY_HEAP_TYPE_TIMESTAMP, Count: 2, NodeMask: 0 };
    let mut heap: Option<ID3D12QueryHeap> = None;
    unsafe { f.device.CreateQueryHeap(&desc, &mut heap).unwrap() };
    let heap = heap.unwrap();
    const TIMES: u64 = 12;
    let mut reads = vec![record(&mut f, &passes, &kept, 1, view.size, &seen_by(&view), &rough)];
    // (The uploads and the copy back of each frame are in it too: the least of what it can say is the most it costs.)
    unsafe { f.list.EndQuery(&heap, D3D12_QUERY_TYPE_TIMESTAMP, 0) };
    for n in 0..TIMES {
        reads.push(record(&mut f, &passes, &kept, 2 + n, view.size, &seen_by(&view), &rough));
    }
    unsafe { f.list.EndQuery(&heap, D3D12_QUERY_TYPE_TIMESTAMP, 1) };
    let back = f.readback_buffer(16);
    unsafe { f.list.ResolveQueryData(&heap, D3D12_QUERY_TYPE_TIMESTAMP, 0, 2, &back, 0) };
    f.run();
    let ticks = unsafe {
        let mut ptr = std::ptr::null_mut();
        back.Map(0, None, Some(&mut ptr)).unwrap();
        ptr.cast::<[u64; 2]>().read()
    };
    println!("water mirror 1280x720, with its uploads: {:.3} ms a frame", (ticks[1] - ticks[0]) as f64 / f.ticks_a_second() as f64 * 1000.0 / TIMES as f64);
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

/// The harbour through the real denoiser, with the pixels' own rays and out of the mirror: how far
/// each is from what a perfect picture would show, and how much it changes from frame to frame.
#[test]
#[ignore = "needs LARP_DLSS_PATH; run in a process of its own"]
fn rrraw_the_harbour_through_ray_reconstruction() {
    use crate::dlss::offline::{Frame, Offline};
    use windows::core::Interface;
    let host = crate::host::host().unwrap();
    let world = world();
    let (size, out) = ([640usize, 360usize], [960usize, 540usize]);
    let (render, output) = (size.map(|n| n as u32), out.map(|n| n as u32));
    let first = View { size, focal: 772.0, place: [0.0, 0.0, 3.6], pitch: 0.24, yaw: 0.0, jitter: [0.0; 2] };
    let mut random = Random::new(5);
    let shakes: Vec<[f32; 2]> = (0..32).map(|_| [random.next() - 0.5, random.next() - 0.5]).collect();
    let mut results = Vec::new();
    let at = |n: usize| 5.0 + n as f32 / 36.0;
    // Along the shore, as someone who walks fast.
    let step = 3.0 / 36.0;
    let eye = |n: usize| View { place: [step * n as f32, 0.0, 3.6], ..first };
    const FRAMES: usize = 40;
    for (mirrored, told_far) in [(false, true), (false, false), (true, false)] {
        let mut cleaner = Offline::new(render, output);
        let mut f = Fixture::on_device(host.device.clone());
        let kept = Kept::new(&host.device, render).unwrap();
        let blank = vec![0u8; out[0] * out[1] * 8];
        let picture = f.texture(output, DXGI_FORMAT_R16G16B16A16_FLOAT, 8, &blank, UAV, true);
        f.run();
        let mut last = Vec::new();
        for n in 0..FRAMES {
            let view = View { jitter: shakes[n % 32], ..eye(n) };
            let told = texels(&world, &view, at(n), n as u64 + 1);
            let shown: Vec<V3> = if mirrored {
                let mut f = Fixture::on_device(host.device.clone());
                let passes = passes_of(&f);
                let (read, _) = record(&mut f, &passes, &kept, n as u64 + 1, size, &seen_by(&view), &told);
                f.run();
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
                &halves(told.iter().map(|p| [if p.water && p.hit >= 0.0 && !told_far { p.hit } else { 65504.0 }])), GUIDES_READ, false);
            let depth = f.texture(render, DXGI_FORMAT_R32_FLOAT, 4,
                &bytes_u32(told.iter().map(|p| (NEAR / if p.water { p.depth } else { SHORE }).to_bits())), GUIDES_READ, false);
            let vectors = f.texture(render, DXGI_FORMAT_R16G16_FLOAT, 4,
                &halves(told.iter().map(|p| [step * first.focal / if p.water { p.depth } else { SHORE }, 0.0])), GUIDES_READ, false);
            cleaner.clean(f.list.as_raw(), &Frame {
                color: &color, output: &picture, depth: &depth, vectors: &vectors, albedo: &albedo, specular: &specular,
                normals: &normals, hit: &hit, camera: camera(&view),
            });
            let read = f.read(&picture, 8, UAV);
            f.run();
            if n + 6 >= FRAMES {
                last.push(read.u16_words().chunks_exact(4).map(|c| [c[0], c[1], c[2]].map(|h| {
                    let (e, m) = (i32::from(h >> 10 & 31), f32::from(h & 1023));
                    if e == 0 { m * 2f32.powi(-24) } else { (1.0 + m / 1024.0) * 2f32.powi(e - 15) }
                })).collect::<Vec<V3>>());
            }
        }
        results.push(last);
    }
    let axes = first.axes();
    let truth: Vec<Vec<V3>> = (FRAMES - 2..FRAMES).map(|n| {
        across(out[0] * out[1], |i, random| world.truth(&eye(n), &axes, i % out[0], i / out[0], 1.5, 64, at(n), random), n as u64 + 900)
    }).collect();
    println!("truth: frame to frame {}", apart(&truth[0], &truth[1]));
    for (name, frames) in ["own rays, all told as far", "own rays", "mirror"].iter().zip(&results) {
        let steps: f32 = frames.windows(2).map(|w| apart(&w[0], &w[1])).sum::<f32>() / 5.0;
        // What is there for one frame only.
        let flash: f32 = frames.windows(3).map(|w| {
            let between: Vec<V3> = w[0].iter().zip(&w[2]).map(|(a, b)| std::array::from_fn(|k| 0.5 * (a[k] + b[k]))).collect();
            apart(&w[1], &between)
        }).sum::<f32>() / 4.0;
        println!("{name}: off the truth {} frame to frame {steps} flash {flash}", apart(&frames[5], &truth[1]));
    }
    for (n, name) in [(4usize, "before"), (5, "last")] {
        save(name, out, &[&truth[n - 4], &results[0][n], &results[1][n], &results[2][n]]);
    }
}
