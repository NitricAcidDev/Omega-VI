use super::*;
use energy::tests::{EnergyTextures, Fixture, READ, Readback, bytes_u32, packed, r11g11b10_power, red};
use energy::{Constants, PACKING, Params};

const UAV: D3D12_RESOURCE_STATES = D3D12_RESOURCE_STATE_UNORDERED_ACCESS;

struct Floor {
    size: [u32; 2],
    depth: ID3D12Resource,
    distance: ID3D12Resource,
}

impl Floor {
    fn new(f: &mut Fixture, size: [u32; 2]) -> Self {
        let n = (size[0] * size[1]) as usize;
        Self {
            size,
            depth: f.texture(
                size,
                DXGI_FORMAT_R32_FLOAT,
                4,
                &bytes_u32(std::iter::repeat_n(0.1f32.to_bits(), n)),
                READ,
                false,
            ),
            distance: f.texture(
                size,
                DXGI_FORMAT_R16G16_FLOAT,
                4,
                &bytes_u32(std::iter::repeat_n(0x4000, n)),
                READ,
                false,
            ),
        }
    }

    fn view(&self) -> Inputs<'_> {
        let identity = std::array::from_fn(|i| std::array::from_fn(|j| if i == j { 1.0 } else { 0.0 }));
        let mut projection = identity;
        projection[2] = [0.0, 0.0, 0.0, -1.0];
        projection[3] = [0.0, 0.0, 0.1, 0.0];
        Inputs {
            depth: &self.depth,
            distance: &self.distance,
            camera: Camera {
                view_to_world: identity,
                world_to_view: identity,
                position: [0.0; 3],
                projection,
                jitter: [0.0; 2],
            },
        }
    }

    fn rays(&self, f: &mut Fixture, rough: f32, hit_x: Option<usize>) -> EnergyTextures {
        let w = self.size[0] as usize;
        let n = w * self.size[1] as usize;
        // One 32x highlight per ten-by-ten patch. The hitting ray changes between frames.
        let colors: Vec<_> = (0..n)
            .map(|i| {
                if hit_x.is_none() {
                    0
                } else if Some(i % w % 10) == hit_x && i / w % 10 == 5 {
                    r11g11b10_power(5)
                } else {
                    r11g11b10_power(0)
                }
            })
            .collect();
        EnergyTextures::grid(f, self.size, &colors, &vec![0; n], &vec![rough; n])
    }
}

fn bindings(t: &EnergyTextures, size: [u32; 2]) -> ([ReadView<'_>; 6], [WriteView<'_>; 2], [u32; 12]) {
    energy::bindings(
        t.inputs(),
        t.targets.each_ref().map(packed),
        size,
        Params {
            scales: Constants::Cpu([1.0, 1.0]),
            frame: Constants::Cpu([0.01, 0.01, 8.0]),
            keep_mask: 0x444,
            force_unit_factor: 0.0,
            tint: 1.0,
        },
    )
    .unwrap()
}

fn mean_red(image: &Readback) -> f32 {
    let pixels = image.u32_words();
    let count = pixels.len() as f32;
    pixels.into_iter().map(red).sum::<f32>() / count
}

#[test]
fn rrraw_glow_still_floor_mirror_cut_and_fade() {
    let mut f = Fixture::new();
    let size = [100, 100];
    let floor = Floor::new(&mut f, size);
    let gather = f.pass(energy::COUNTS_ROOT, gather_helpers(), energy::SOURCE);
    let resolve = f.pass(ROOT, PACKING, SOURCE);
    let own = f.pass(energy::ROOT, PACKING, energy::SOURCE);
    let mut kept = Kept::new(&f.device, size).unwrap();
    let bright = floor.rays(&mut f, 0.35, Some(5));
    let shifted = floor.rays(&mut f, 0.35, Some(4));
    let dark = floor.rays(&mut f, 0.35, None);
    let mirror = floor.rays(&mut f, 0.05, Some(5));
    let mut show = |f: &mut Fixture, rays: &EnergyTextures, frame, cut| {
        let (reads, writes, words) = bindings(rays, size);
        dispatch(
            f,
            [&gather, &resolve],
            &mut kept,
            frame,
            cut,
            floor.view(),
            reads,
            writes,
            words,
        );
    };
    for frame in 1..=16 {
        show(&mut f, if frame % 2 == 0 { &bright } else { &shifted }, frame, 0);
    }
    let settled = f.read(&bright.targets[0], 4, UAV);
    let dots = f.pass(energy::ROOT, &format!("{}{PACKING}", energy::DOTS), energy::SOURCE);
    let (reads, writes, words) = bindings(&bright, size);
    f.dispatch(&dots, &reads, &writes, &words, groups(size, 16), OutputState::Uav);
    let reference = f.read(&bright.targets[0], 4, UAV);
    show(&mut f, &dark, 17, 0);
    let first = f.read(&dark.targets[0], 4, UAV);
    for frame in 18..=64 {
        show(&mut f, &dark, frame, 0);
    }
    let faded = f.read(&dark.targets[0], 4, UAV);
    show(&mut f, &bright, 65, 1);
    show(&mut f, &dark, 66, 2);
    let cut = f.read(&dark.targets[0], 4, UAV);
    show(&mut f, &mirror, 67, 2);
    let polished = f.read(&mirror.targets[0], 4, UAV);
    let (reads, writes, words) = bindings(&mirror, size);
    f.dispatch(&own, &reads, &writes, &words, groups(size, 16), OutputState::Uav);
    let original = f.read(&mirror.targets[0], 4, UAV);
    f.run();
    assert_eq!(polished.u32_words(), original.u32_words());
    assert!(cut.u32_words().into_iter().all(|v| red(v) == 0.0));
    let light: Vec<_> = settled.u32_words().into_iter().map(red).collect();
    let mean = light.iter().sum::<f32>() / light.len() as f32;
    let expected = mean_red(&reference);
    assert!((mean / expected - 1.0).abs() < 0.05, "settled mean {mean}, dots {expected}");
    for (i, &c) in light.iter().enumerate() {
        let (x, y) = (i % 100, i / 100);
        let mut sum = 0.0;
        let mut n = 0.0;
        for yy in y.saturating_sub(1)..=(y + 1).min(99) {
            for xx in x.saturating_sub(1)..=(x + 1).min(99) {
                if (xx, yy) != (x, y) {
                    sum += light[yy * 100 + xx];
                    n += 1.0;
                }
            }
        }
        assert!(c <= 2.0 * sum / n, "spike at {x},{y}");
    }
    assert!(first.u32_words().into_iter().any(|v| red(v) > 0.5));
    assert!(faded.u32_words().into_iter().zip(light).all(|(v, c)| red(v) < c * 0.05));
}

#[test]
fn rrraw_glow_keeps_rare_window_hits_dim() {
    let mut f = Fixture::new();
    let size = [80, 80];
    let floor = Floor::new(&mut f, size);
    let gather = f.pass(energy::COUNTS_ROOT, gather_helpers(), energy::SOURCE);
    let resolve = f.pass(ROOT, PACKING, SOURCE);
    let dots = f.pass(energy::ROOT, &format!("{}{PACKING}", energy::DOTS), energy::SOURCE);
    let mut kept = Kept::new(&f.device, size).unwrap();
    // 200 = 2^7 * (1 + 36/64). Blue has one fewer mantissa bit.
    let window = r11g11b10_power(7) | 36 | (36 << 11) | (18 << 22);
    let rays = [1, 2].map(|hit| {
        let colors: Vec<_> = (0..80 * 80)
            .map(|i| if i % 5 == hit && i / 80 % 4 == 2 { window } else { r11g11b10_power(0) })
            .collect();
        EnergyTextures::grid(&mut f, size, &colors, &vec![0; colors.len()], &vec![0.35; colors.len()])
    });
    let mut reference = Vec::new();
    for frame in 1..=16 {
        let t = &rays[frame as usize % 2];
        let (reads, writes, words) = bindings(t, size);
        f.dispatch(&dots, &reads, &writes, &words, groups(size, 16), OutputState::Uav);
        reference.push(f.read(&t.targets[0], 4, UAV));
        dispatch(&mut f, [&gather, &resolve], &mut kept, frame, 0, floor.view(), reads, writes, words);
    }
    let settled = f.read(&rays[0].targets[0], 4, UAV);
    f.run();
    let expected = reference.iter().map(mean_red).sum::<f32>() / 16.0;
    let glow = mean_red(&settled);
    assert!(glow <= 1.15 * expected, "settled mean {glow}, dots {expected}");
}

#[test]
#[ignore = "a measurement"]
fn rrraw_time_of_glow() {
    let mut f = Fixture::new();
    let size = [1280, 720];
    let floor = Floor::new(&mut f, size);
    let bright = floor.rays(&mut f, 0.35, Some(5));
    let gather = f.pass(energy::COUNTS_ROOT, gather_helpers(), energy::SOURCE);
    let resolve = f.pass(ROOT, PACKING, SOURCE);
    let mut kept = Kept::new(&f.device, size).unwrap();
    let (reads, writes, words) = bindings(&bright, size);
    dispatch(
        &mut f,
        [&gather, &resolve],
        &mut kept,
        1,
        0,
        floor.view(),
        reads,
        writes,
        words,
    );
    const TIMES: u64 = 12;
    let desc = D3D12_QUERY_HEAP_DESC {
        Type: D3D12_QUERY_HEAP_TYPE_TIMESTAMP,
        Count: 2,
        NodeMask: 0,
    };
    let mut heap: Option<ID3D12QueryHeap> = None;
    unsafe { f.device.CreateQueryHeap(&desc, &mut heap).unwrap() };
    let heap = heap.unwrap();
    unsafe { f.list.EndQuery(&heap, D3D12_QUERY_TYPE_TIMESTAMP, 0) };
    for frame in 2..TIMES + 2 {
        let step = kept.step(frame, 0, floor.view(), reads, writes, words).unwrap();
        step.resolve(&mut f, &resolve, size);
        kept.advance(frame, 0, floor.view().camera);
    }
    let back = f.readback_buffer(16);
    unsafe {
        f.list.EndQuery(&heap, D3D12_QUERY_TYPE_TIMESTAMP, 1);
        f.list
            .ResolveQueryData(&heap, D3D12_QUERY_TYPE_TIMESTAMP, 0, 2, &back, 0);
    }
    f.run();
    let ticks = unsafe {
        let mut ptr = std::ptr::null_mut();
        back.Map(0, None, Some(&mut ptr)).unwrap();
        let ticks = ptr.cast::<[u64; 2]>().read();
        back.Unmap(0, None);
        ticks
    };
    println!(
        "glow resolve 1280x720: {:.3} ms a frame",
        (ticks[1] - ticks[0]) as f64 * 1000.0 / f.ticks_a_second() as f64 / TIMES as f64
    );
}
