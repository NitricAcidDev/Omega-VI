//! The numbers behind the module, measured on this PC's card: whether a copy runs beside other
//! work, how fast the processor writes the card's memory, and whether shaders read it as fast.
//! Run it alone, with nothing else on the card:
//! `cargo test --release -p larp-gpu --lib directwrites -- --ignored --nocapture`.

use std::cell::Cell;
use std::time::Instant;

use windows::Win32::Foundation::HANDLE;
use windows::Win32::Graphics::Direct3D::Fxc::D3DCompile;
use windows::Win32::Graphics::Direct3D12::*;
use windows::core::{PCSTR, s};

use crate::hostmem::Pool;

const BYTES: usize = 64 << 20;
const TRIES: usize = 9;

const LOAD: &str = "
cbuffer C : register(b0) { uint loops; uint mask; };
ByteAddressBuffer i : register(t0);
RWByteAddressBuffer o : register(u0);
[numthreads(64, 1, 1)] void main(uint3 id : SV_DispatchThreadID) {
    uint x = id.x * 2654435761u;
    [loop] for (uint n = 0; n < loops; ++n) x = x * 1664525u + 1013904223u + i.Load(x & mask);
    o.Store((id.x & 0xffff) * 4, x);
}";

struct Queue {
    kind: D3D12_COMMAND_LIST_TYPE,
    queue: ID3D12CommandQueue,
    fence: ID3D12Fence,
    sent: Cell<u64>,
}

type Recorded = (ID3D12CommandAllocator, ID3D12GraphicsCommandList);

impl Queue {
    fn new(device: &ID3D12Device, kind: D3D12_COMMAND_LIST_TYPE) -> Queue {
        let desc = D3D12_COMMAND_QUEUE_DESC { Type: kind, ..Default::default() };
        // SAFETY: plain creations.
        unsafe {
            Queue {
                kind,
                queue: device.CreateCommandQueue(&desc).unwrap(),
                fence: device.CreateFence(0, D3D12_FENCE_FLAG_NONE).unwrap(),
                sent: Cell::new(0),
            }
        }
    }

    fn record(&self, device: &ID3D12Device, what: impl FnOnce(&ID3D12GraphicsCommandList)) -> Recorded {
        // SAFETY: plain creations; the list is closed before it is used.
        unsafe {
            let allocator: ID3D12CommandAllocator = device.CreateCommandAllocator(self.kind).unwrap();
            let list: ID3D12GraphicsCommandList = device.CreateCommandList(0, self.kind, &allocator, None).unwrap();
            what(&list);
            list.Close().unwrap();
            (allocator, list)
        }
    }

    fn send(&self, list: &Recorded) {
        use windows::core::Interface;
        self.sent.set(self.sent.get() + 1);
        // SAFETY: a closed list whose last run has finished, on a queue of its kind.
        unsafe {
            self.queue.ExecuteCommandLists(&[Some(list.1.cast().unwrap())]);
            self.queue.Signal(&self.fence, self.sent.get()).unwrap();
        }
    }

    /// Whether everything sent has run.
    fn done(&self) -> bool {
        // SAFETY: a plain query.
        unsafe { self.fence.GetCompletedValue() >= self.sent.get() }
    }

    /// Returns when everything sent has run.
    fn finish(&self) {
        // SAFETY: no event: the call itself waits.
        unsafe { self.fence.SetEventOnCompletion(self.sent.get(), HANDLE::default()).unwrap() };
    }
}

fn median(mut times: Vec<f64>) -> f64 {
    times.sort_by(f64::total_cmp);
    times[times.len() / 2]
}

/// The median milliseconds of `run`.
fn ms(mut run: impl FnMut()) -> f64 {
    median(
        (0..TRIES)
            .map(|_| {
                let start = Instant::now();
                run();
                start.elapsed().as_secs_f64() * 1e3
            })
            .collect(),
    )
}

/// `threads` write all of `from` to `to` together, as an announcement's bytes are written.
fn write(from: &[u8], to: *mut u8, threads: usize) {
    let each = from.len() / threads;
    let to = to as usize;
    std::thread::scope(|scope| {
        for (n, part) in from.chunks_exact(each).enumerate() {
            scope.spawn(move || {
                // 48 KB at a time: what one announcement holds on average.
                for (k, piece) in part.chunks(48 << 10).enumerate() {
                    let at = (to + n * each + k * (48 << 10)) as *mut u8;
                    assert!(crate::safecopy::copy_known(piece.as_ptr(), at, piece.len()));
                }
                // SAFETY: orders this thread's stores.
                unsafe { std::arch::x86_64::_mm_sfence() };
            });
        }
    });
}

#[test]
#[ignore = "a measurement: needs an idle card and a processor that maps its memory"]
fn copies_against_direct_writes() {
    let host = crate::host::host().expect("a D3D12 host");
    let device = &host.device;
    let size = BYTES as u64;
    let (upload, upload_at) = host.upload_buffer(Pool::Copies, size).unwrap();
    let card = host.uav_buffer(Pool::Copies, size).unwrap();
    let (mapped, mapped_at) = host.card_mapped_buffer_as(Pool::Copies, size, true).expect("card memory the CPU maps");
    let out = host.uav_buffer(Pool::Copies, 1 << 20).unwrap();
    let title: Vec<u8> = (0..BYTES).map(|n| (n * 7) as u8).collect();
    write(&title, upload_at, 4);
    write(&title, mapped_at, 4);

    let root = crate::host::root_signature_from_params(
        device,
        &[
            crate::host::root_param_constants(0, 2),
            crate::host::root_param_descriptor(D3D12_ROOT_PARAMETER_TYPE_SRV, 0),
            crate::host::root_param_descriptor(D3D12_ROOT_PARAMETER_TYPE_UAV, 0),
        ],
    )
    .unwrap();
    // SAFETY: the source lives through the call; the pipeline keeps nothing of the blob.
    let pso: ID3D12PipelineState = unsafe {
        let mut code = None;
        D3DCompile(LOAD.as_ptr().cast(), LOAD.len(), PCSTR::null(), None, None, s!("main"), s!("cs_5_1"), 0, 0, &mut code, None)
            .unwrap();
        let code = code.unwrap();
        device
            .CreateComputePipelineState(&D3D12_COMPUTE_PIPELINE_STATE_DESC {
                pRootSignature: std::mem::transmute_copy(&root),
                CS: D3D12_SHADER_BYTECODE { pShaderBytecode: code.GetBufferPointer(), BytecodeLength: code.GetBufferSize() },
                ..Default::default()
            })
            .unwrap()
    };
    let (draw, copy) =
        (Queue::new(device, D3D12_COMMAND_LIST_TYPE_DIRECT), Queue::new(device, D3D12_COMMAND_LIST_TYPE_COPY));
    let load = |loops: u32, mask: u32, from: &ID3D12Resource| {
        // SAFETY: live objects, and room for what the shader reads and writes.
        draw.record(device, |list| unsafe {
            list.SetPipelineState(&pso);
            list.SetComputeRootSignature(&root);
            list.SetComputeRoot32BitConstants(0, 2, [loops, mask].as_ptr().cast(), 0);
            list.SetComputeRootShaderResourceView(1, from.GetGPUVirtualAddress());
            list.SetComputeRootUnorderedAccessView(2, out.GetGPUVirtualAddress());
            list.Dispatch(4096, 1, 1);
        })
    };
    let alone = |list: &Recorded| {
        ms(|| {
            draw.send(list);
            draw.finish();
        })
    };
    // A load of about 10 ms that needs no memory.
    let mut loops = 2_000;
    let mut work = load(loops, 0, &card);
    for _ in 0..4 {
        loops = (f64::from(loops) * 10.0 / alone(&work)).clamp(16.0, 4e6) as u32;
        work = load(loops, 0, &card);
    }
    let up = copy.record(device, |list| unsafe { list.CopyBufferRegion(&card, 0, &upload, 0, size) });
    let up_drawing = draw.record(device, |list| unsafe { list.CopyBufferRegion(&card, 0, &upload, 0, size) });
    let gb = |ms: f64| BYTES as f64 / 1e6 / ms;

    let copy_alone = ms(|| {
        copy.send(&up);
        copy.finish();
    });
    let copy_drawing = alone(&up_drawing);
    let work_alone = alone(&work);
    // Which is done when, sent one right behind the other.
    let pair = |copy_first: bool| {
        let times: Vec<(f64, f64)> = (0..TRIES)
            .map(|_| {
                let start = Instant::now();
                if copy_first {
                    copy.send(&up);
                    draw.send(&work);
                } else {
                    draw.send(&work);
                    copy.send(&up);
                }
                let (mut worked, mut copied) = (None, None);
                while worked.is_none() || copied.is_none() {
                    let now = start.elapsed().as_secs_f64() * 1e3;
                    if worked.is_none() && draw.done() {
                        worked = Some(now);
                    }
                    if copied.is_none() && copy.done() {
                        copied = Some(now);
                    }
                    std::hint::spin_loop();
                }
                (worked.unwrap(), copied.unwrap())
            })
            .collect();
        (median(times.iter().map(|t| t.0).collect()), median(times.iter().map(|t| t.1).collect()))
    };
    println!("64 MB: copy queue alone {copy_alone:.2} ms ({:.1} GB/s), graphics queue alone {copy_drawing:.2} ms ({:.1} GB/s)",
        gb(copy_alone), gb(copy_drawing));
    println!("work alone {work_alone:.2} ms");
    let (w, c) = pair(false);
    println!("work, then the copy: work done after {w:.2} ms, copy after {c:.2} ms");
    let (w, c) = pair(true);
    println!("copy, then work: work done after {w:.2} ms, copy after {c:.2} ms");
    for threads in [1, 2, 4, 6] {
        let to_upload = ms(|| write(&title, upload_at, threads));
        let to_card = ms(|| write(&title, mapped_at, threads));
        println!("{threads} threads write: upload memory {:.1} GB/s, card memory {:.1} GB/s", gb(to_upload), gb(to_card));
    }
    let beside = ms(|| {
        draw.send(&work);
        write(&title, mapped_at, 4);
        draw.finish();
    });
    println!("work with 64 MB written to the card beside it {beside:.2} ms");
    for mask in [0x3ff_fffc_u32, 0xf_fffc] {
        let [own, map] = [&card, &mapped].map(|from| alone(&load(512, mask, from)));
        println!("reads spread over {} KB: the card's own memory {own:.2} ms, mapped {map:.2} ms", (mask + 4) >> 10);
    }
}
