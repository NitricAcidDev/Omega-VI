//! AMD FSR Ray Regeneration (`ffx_denoiser.h`, SDK 2.4.0 / 1.2.1) as the
//! AMD counterpart of DLSS Ray Reconstruction. Off unless `LARP_RAY_REGEN`
//! or `settings.ini` turns `ray_regeneration` on. Needs
//! `amd_fidelityfx_denoiser_dx12.dll` beside the FidelityFX loader, and a
//! card the runtime offers a denoiser version for (Radeon RX 9000).
//!
//! Ray Regeneration denoises a ray-traced signal; it does not upscale.
//! This run feeds it the upscaler's HDR colour as the indirect-specular
//! signal, with guides made from the title's G-buffer, then FSR upscales
//! as usual. A missing guide, a refused context or `LARP_RAY_REGEN=0`
//! leaves the title's colour as it was.

use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU64, Ordering::*};
use std::sync::{Mutex, OnceLock};

use windows::core::Interface;
use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::*;

use crate::ffx::{self, Header, Resource};
use crate::host::HostList;

const GROUP: u32 = 8;
const DEFAULT_HEAP: D3D12_HEAP_PROPERTIES = D3D12_HEAP_PROPERTIES {
    Type: D3D12_HEAP_TYPE_DEFAULT,
    CPUPageProperty: D3D12_CPU_PAGE_PROPERTY_UNKNOWN,
    MemoryPoolPreference: D3D12_MEMORY_POOL_UNKNOWN,
    CreationNodeMask: 0,
    VisibleNodeMask: 0,
};

/// Override from settings: 0 = unset (use env), 1 = off, 2 = on.
static ASKED_OVERRIDE: AtomicU8 = AtomicU8::new(0);
static USED: AtomicU64 = AtomicU64::new(0);
static SKIPPED: AtomicU64 = AtomicU64::new(0);
static RUNTIME: OnceLock<Result<String, String>> = OnceLock::new();

const SOURCE: &str = r#"
cbuffer Constants : register(b0) {
    uint width;
    uint height;
    uint inverted;
    uint oct24;
};
Texture2D<float4> albedo_in : register(t0);
Texture2D<float4> normals_in : register(t1);
Texture2D<float4> specular_in : register(t2);
Texture2D<float> depth_in : register(t3);
Texture2D<float4> motion_in : register(t4);
RWTexture2D<float> depth_out : register(u0);
RWTexture2D<float4> normals_out : register(u1);
RWTexture2D<float4> diffuse_out : register(u2);
RWTexture2D<float4> specular_out : register(u3);
RWTexture2D<float4> motion_out : register(u4);

float3 decode_oct24(float3 gba) {
    uint3 b = (uint3)round(saturate(gba) * 255.0);
    uint p = b.x | (b.y << 8) | (b.z << 16);
    float2 e = float2((float)(p & 0xfff), (float)((p >> 12) & 0xfff)) / 2047.5 - 1.0;
    float3 n = float3(e, 1.0 - abs(e.x) - abs(e.y));
    float t = saturate(-n.z);
    n.x -= n.x >= 0.0 ? t : -t;
    n.y -= n.y >= 0.0 ? t : -t;
    return normalize(n);
}

float2 encode_oct(float3 n) {
    n /= max(abs(n.x) + abs(n.y) + abs(n.z), 1e-6);
    float2 e = n.xy;
    if (n.z < 0.0) e = (1.0 - abs(e.yx)) * float2(e.x >= 0.0 ? 1.0 : -1.0, e.y >= 0.0 ? 1.0 : -1.0);
    return e;
}

[numthreads(8, 8, 1)]
void main(uint3 id : SV_DispatchThreadID) {
    if (id.x >= width || id.y >= height) return;
    float4 albedo = albedo_in[id.xy];
    float4 ntex = normals_in[id.xy];
    float3 n = oct24 != 0 ? decode_oct24(ntex.gba) : normalize(ntex.xyz * 2.0 - 1.0);
    float gloss = ntex.r;
    float rough = saturate(1.0 - gloss);
    float z = depth_in[id.xy];
    float linear = inverted != 0 ? (1.0 - z) : z;
    float4 mv = motion_in[id.xy];
    depth_out[id.xy] = linear;
    normals_out[id.xy] = float4(encode_oct(n), rough, 0.0);
    diffuse_out[id.xy] = float4(max(albedo.rgb, 0.0), 1.0);
    specular_out[id.xy] = float4(max(specular_in[id.xy].rgb, 0.0), 1.0);
    motion_out[id.xy] = float4(mv.xy, 0.0, 0.0);
}
"#;

#[repr(C)]
struct CreateDenoiser {
    header: Header,
    version: u32,
    max_render: [u32; 2],
    signal_flags: u32,
    checkerboard: u32,
    flags: u32,
}

#[repr(C)]
struct DispatchDenoiser {
    header: Header,
    command_list: *mut std::ffi::c_void,
    linear_depth: Resource,
    motion: Resource,
    normals: Resource,
    specular_albedo: Resource,
    diffuse_albedo: Resource,
    motion_scale: [f32; 3],
    jitter: [f32; 2],
    camera_delta: [f32; 3],
    view: [[f32; 4]; 4],
    projection: [[f32; 4]; 4],
    depth_bounds: [f32; 2],
    render: [u32; 2],
    frame_index: u32,
    flags: u32,
}

#[repr(C)]
struct Signal {
    input: Resource,
    output: Resource,
    checkerboard_origin: u32,
}

#[repr(C)]
struct DispatchIndirectSpecular {
    header: Header,
    signal: Signal,
}

const _: () = {
    assert!(std::mem::size_of::<Resource>() == 0x30);
    assert!(std::mem::offset_of!(DispatchDenoiser, command_list) == 0x10);
    assert!(std::mem::offset_of!(DispatchDenoiser, linear_depth) == 0x18);
};

fn env_flag(name: &str) -> Option<bool> {
    let v = std::env::var(name).ok()?;
    let t = v.trim();
    if t.eq_ignore_ascii_case("1") || t.eq_ignore_ascii_case("on") || t.eq_ignore_ascii_case("true") {
        Some(true)
    } else if t.eq_ignore_ascii_case("0") || t.eq_ignore_ascii_case("off") || t.eq_ignore_ascii_case("false") {
        Some(false)
    } else {
        None
    }
}

pub fn ask(on: Option<bool>) {
    ASKED_OVERRIDE.store(
        match on {
            None => 0,
            Some(false) => 1,
            Some(true) => 2,
        },
        Relaxed,
    );
}

/// Whether this run asks for Ray Regeneration. Default off: NVIDIA keeps
/// Ray Reconstruction, and a card that cannot run the denoiser stays on
/// the title's filter.
pub fn asked() -> bool {
    match ASKED_OVERRIDE.load(Relaxed) {
        1 => false,
        2 => true,
        _ => env_flag("LARP_RAY_REGEN").unwrap_or(false),
    }
}

pub fn tracking() -> bool {
    asked()
}

/// Called after the FidelityFX loader is ready, so the first FSR dispatch
/// already knows whether a denoiser version exists.
pub fn note_runtime() {
    let _ = RUNTIME.get_or_init(|| {
        if ffx::api().is_none() {
            return Err("no FidelityFX runtime".to_owned());
        }
        let versions = ffx::versions(ffx::CREATE_DENOISER);
        if versions.is_empty() {
            Err("the FidelityFX runtime offers no Ray Regeneration on this device".to_owned())
        } else {
            Ok(versions.into_iter().map(|(_, name)| name).collect::<Vec<_>>().join(", "))
        }
    });
}

fn runtime() -> Result<&'static str, &'static str> {
    match RUNTIME.get() {
        Some(Ok(name)) => Ok(name.as_str()),
        Some(Err(why)) => Err(why.as_str()),
        None => Err("FidelityFX runtime not prepared"),
    }
}

pub fn ready() -> bool {
    asked() && runtime().is_ok() && !GIVEN_UP.load(Relaxed)
}

static GIVEN_UP: AtomicBool = AtomicBool::new(false);

pub fn status() -> String {
    if !asked() {
        return "Off (the title's reflection filter stays).".to_owned();
    }
    match runtime() {
        Err(why) => format!("Unavailable ({why})."),
        Ok(name) if GIVEN_UP.load(Relaxed) => format!("Fell back after Ray Regeneration refusals ({name})."),
        Ok(name) => {
            let used = USED.load(Relaxed);
            let skipped = SKIPPED.load(Relaxed);
            if used > 0 {
                format!("Ray Regeneration {name} ({used} frames, {skipped} skipped).")
            } else {
                format!("Ray Regeneration {name} requested (waiting for G-buffer).")
            }
        }
    }
}

struct Guides {
    size: [u32; 2],
    depth: ID3D12Resource,
    normals: ID3D12Resource,
    diffuse: ID3D12Resource,
    specular: ID3D12Resource,
    motion: ID3D12Resource,
    color: ID3D12Resource,
}

struct Pass {
    root: ID3D12RootSignature,
    pso: ID3D12PipelineState,
    heap: ID3D12DescriptorHeap,
    increment: u32,
}

unsafe impl Send for Pass {}
unsafe impl Sync for Pass {}

static PASS: Mutex<Option<Pass>> = Mutex::new(None);
static GUIDES: Mutex<Option<Guides>> = Mutex::new(None);
/// The runtime context pointer, stored as an address so the mutex is `Sync`.
static CONTEXT: Mutex<Option<(usize, [u32; 2])>> = Mutex::new(None);
static FRAME: AtomicU64 = AtomicU64::new(0);
static LAST_POS: Mutex<Option<[f32; 3]>> = Mutex::new(None);

fn texture(device: &ID3D12Device, size: [u32; 2], format: DXGI_FORMAT) -> windows::core::Result<ID3D12Resource> {
    let mut texture: Option<ID3D12Resource> = None;
    unsafe {
        device.CreateCommittedResource(
            &DEFAULT_HEAP,
            D3D12_HEAP_FLAG_NONE,
            &D3D12_RESOURCE_DESC {
                Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
                Width: u64::from(size[0]),
                Height: size[1],
                DepthOrArraySize: 1,
                MipLevels: 1,
                Format: format,
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                Flags: D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS,
                ..Default::default()
            },
            D3D12_RESOURCE_STATE_ALL_SHADER_RESOURCE,
            None,
            &mut texture,
        )?;
    }
    let texture = texture.ok_or_else(|| windows::core::Error::from(windows::Win32::Foundation::E_FAIL))?;
    crate::hostmem::committed(crate::hostmem::Pool::RayReconstruction, &DEFAULT_HEAP, &texture);
    Ok(texture)
}

fn make_pass(device: &ID3D12Device) -> Result<Pass, String> {
    let srv = D3D12_DESCRIPTOR_RANGE {
        RangeType: D3D12_DESCRIPTOR_RANGE_TYPE_SRV,
        NumDescriptors: 5,
        BaseShaderRegister: 0,
        RegisterSpace: 0,
        OffsetInDescriptorsFromTableStart: 0,
    };
    let uav = D3D12_DESCRIPTOR_RANGE {
        RangeType: D3D12_DESCRIPTOR_RANGE_TYPE_UAV,
        NumDescriptors: 5,
        BaseShaderRegister: 0,
        RegisterSpace: 0,
        OffsetInDescriptorsFromTableStart: 5,
    };
    let ranges = [srv, uav];
    let params = [
        crate::host::root_param_constants(0, 4),
        D3D12_ROOT_PARAMETER {
            ParameterType: D3D12_ROOT_PARAMETER_TYPE_DESCRIPTOR_TABLE,
            Anonymous: D3D12_ROOT_PARAMETER_0 {
                DescriptorTable: D3D12_ROOT_DESCRIPTOR_TABLE {
                    NumDescriptorRanges: ranges.len() as u32,
                    pDescriptorRanges: ranges.as_ptr(),
                },
            },
            ShaderVisibility: D3D12_SHADER_VISIBILITY_ALL,
        },
    ];
    let root = crate::host::root_signature_from_params(device, &params).map_err(|e| format!("root signature: {e}"))?;
    let code = crate::host::compile(SOURCE, windows::core::s!("main"), windows::core::s!("cs_5_1"))
        .map_err(|e| format!("HLSL compile: {e}"))?;
    let pso = unsafe {
        device.CreateComputePipelineState(&D3D12_COMPUTE_PIPELINE_STATE_DESC {
            pRootSignature: std::mem::transmute_copy(&root),
            CS: D3D12_SHADER_BYTECODE { pShaderBytecode: code.as_ptr().cast(), BytecodeLength: code.len() },
            ..Default::default()
        })
    }
    .map_err(|e| format!("CreateComputePipelineState: {e}"))?;
    let heap = unsafe {
        device.CreateDescriptorHeap::<ID3D12DescriptorHeap>(&D3D12_DESCRIPTOR_HEAP_DESC {
            Type: D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV,
            NumDescriptors: 10,
            Flags: D3D12_DESCRIPTOR_HEAP_FLAG_SHADER_VISIBLE,
            NodeMask: 0,
        })
    }
    .map_err(|e| format!("descriptor heap: {e}"))?;
    let increment = unsafe { device.GetDescriptorHandleIncrementSize(D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV) };
    Ok(Pass { root, pso, heap, increment })
}

fn cpu_handle(pass: &Pass, slot: u32) -> D3D12_CPU_DESCRIPTOR_HANDLE {
    let mut handle = unsafe { pass.heap.GetCPUDescriptorHandleForHeapStart() };
    handle.ptr += (slot * pass.increment) as usize;
    handle
}

fn bind_srv(device: &ID3D12Device, pass: &Pass, slot: u32, texture: &ID3D12Resource) {
    unsafe { device.CreateShaderResourceView(texture, None, cpu_handle(pass, slot)) };
}

fn bind_uav(device: &ID3D12Device, pass: &Pass, slot: u32, texture: &ID3D12Resource) {
    unsafe { device.CreateUnorderedAccessView(texture, None, None, cpu_handle(pass, slot)) };
}

fn guides_for(device: &ID3D12Device, size: [u32; 2]) -> Result<(), String> {
    let mut held = GUIDES.lock().unwrap_or_else(|e| e.into_inner());
    if held.as_ref().is_some_and(|g| g.size == size) {
        return Ok(());
    }
    let make = |format| texture(device, size, format).map_err(|e| format!("guide texture: {e}"));
    *held = Some(Guides {
        size,
        depth: make(DXGI_FORMAT_R32_FLOAT)?,
        normals: make(DXGI_FORMAT_R16G16B16A16_FLOAT)?,
        diffuse: make(DXGI_FORMAT_R16G16B16A16_FLOAT)?,
        specular: make(DXGI_FORMAT_R16G16B16A16_FLOAT)?,
        motion: make(DXGI_FORMAT_R16G16B16A16_FLOAT)?,
        color: make(DXGI_FORMAT_R16G16B16A16_FLOAT)?,
    });
    Ok(())
}

fn ensure_context(render: [u32; 2]) -> Result<(), String> {
    let mut held = CONTEXT.lock().unwrap_or_else(|e| e.into_inner());
    if held.as_ref().is_some_and(|(_, size)| *size == render) {
        return Ok(());
    }
    if let Some((address, _)) = held.take()
        && let Some(api) = ffx::api()
    {
        let mut context = address as ffx::Context;
        unsafe { (api.destroy)(&mut context, std::ptr::null()) };
    }
    let api = ffx::api().ok_or("no FidelityFX runtime")?;
    let mut backend = ffx::backend().ok_or("no host device")?;
    let mut create = CreateDenoiser {
        header: Header { kind: ffx::CREATE_DENOISER, next: &mut backend.header },
        version: ffx::DENOISER_VERSION,
        max_render: render,
        signal_flags: ffx::DENOISER_SIGNAL_INDIRECT_SPECULAR,
        checkerboard: 0,
        flags: 0,
    };
    let mut context: ffx::Context = std::ptr::null_mut();
    let result = unsafe { (api.create)(&mut context, &mut create.header, std::ptr::null()) };
    if result != ffx::OK || context.is_null() {
        return Err(format!("Ray Regeneration context refused ({result})"));
    }
    tracing::info!(
        render = format_args!("{}x{}", render[0], render[1]),
        runs = ffx::provider(&mut context).as_deref().unwrap_or("?"),
        "Ray Regeneration: context made"
    );
    *held = Some((context as usize, render));
    Ok(())
}

fn identity() -> [[f32; 4]; 4] {
    [[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [0.0, 0.0, 0.0, 1.0]]
}

fn skip(why: &str) {
    SKIPPED.fetch_add(1, Relaxed);
    static SAID: AtomicBool = AtomicBool::new(false);
    if !SAID.swap(true, Relaxed) {
        tracing::info!("Ray Regeneration: left the title's colour: {why} (said once)");
    }
}

/// Denoise `color` in place before FSR upscales it. Leaves `color` unchanged
/// when Ray Regeneration is off, unavailable, or a guide is missing.
pub fn before_upscale(
    list: &HostList,
    color: &ID3D12Resource,
    depth: &ID3D12Resource,
    motion: &ID3D12Resource,
    render: [u32; 2],
    jitter: [f32; 2],
    vectors_scale: [f32; 2],
    reset: bool,
    flags: u32,
) {
    if !ready() {
        return;
    }
    if flags & crate::dlss::FFX_HDR == 0 {
        skip("colour input is not HDR");
        return;
    }
    let Some(host) = crate::host::host() else {
        skip("no host device");
        return;
    };
    let Some(map) = crate::rr::gbuffer_map() else {
        skip("no G-buffer map");
        return;
    };
    let Some(bound) = crate::rr::gbuffer::latest_for(render) else {
        skip("G-buffer not yet seen");
        return;
    };
    let slot = |index: usize| -> Option<&ID3D12Resource> {
        let addr = *bound.slots.get(index)?;
        crate::dlss::input_resource(list, addr as *const crate::object::Object)
    };
    let (Some(albedo), Some(normals), Some(specular)) = (slot(map.albedo), slot(map.normals), slot(map.specular)) else {
        skip("G-buffer slot missing");
        return;
    };
    if let Err(why) = guides_for(&host.device, render) {
        skip(&why);
        return;
    }
    {
        let mut pass = PASS.lock().unwrap_or_else(|e| e.into_inner());
        if pass.is_none() {
            match make_pass(&host.device) {
                Ok(made) => *pass = Some(made),
                Err(why) => {
                    skip(&why);
                    return;
                }
            }
        }
    }
    if let Err(why) = ensure_context(render) {
        GIVEN_UP.store(true, Relaxed);
        skip(&why);
        return;
    }

    let guides = GUIDES.lock().unwrap_or_else(|e| e.into_inner());
    let Some(guides) = guides.as_ref() else { return };
    let pass = PASS.lock().unwrap_or_else(|e| e.into_inner());
    let Some(pass) = pass.as_ref() else { return };

    bind_srv(&host.device, pass, 0, albedo);
    bind_srv(&host.device, pass, 1, normals);
    bind_srv(&host.device, pass, 2, specular);
    bind_srv(&host.device, pass, 3, depth);
    bind_srv(&host.device, pass, 4, motion);
    bind_uav(&host.device, pass, 5, &guides.depth);
    bind_uav(&host.device, pass, 6, &guides.normals);
    bind_uav(&host.device, pass, 7, &guides.diffuse);
    bind_uav(&host.device, pass, 8, &guides.specular);
    bind_uav(&host.device, pass, 9, &guides.motion);

    let writes = [&guides.depth, &guides.normals, &guides.diffuse, &guides.specular, &guides.motion, &guides.color];
    for texture in writes {
        list.keep(texture);
    }
    list.keep(color);
    list.keep(&pass.heap);
    list.note_gpu_work();
    list.flush_pending_barriers();
    let to_uav: Vec<_> = writes.iter().map(|t| crate::barriers::srv_to_uav_around(t)[0]).collect();
    let to_srv: Vec<_> = writes.iter().map(|t| crate::barriers::srv_to_uav_around(t)[1]).collect();
    crate::barriers::record_textures(&list.list, &to_uav);
    let words = [
        render[0],
        render[1],
        u32::from(flags & crate::dlss::FFX_DEPTH_INVERTED != 0),
        u32::from(map.normals_kind == crate::rr::Normals::Oct24),
    ];
    unsafe {
        list.list.SetDescriptorHeaps(&[Some(pass.heap.clone())]);
        list.list.SetComputeRootSignature(&pass.root);
        crate::pipeline::host::set_pipeline(&list.list, &pass.pso);
        list.list.SetComputeRoot32BitConstants(0, words.len() as u32, words.as_ptr().cast(), 0);
        list.list.SetComputeRootDescriptorTable(1, pass.heap.GetGPUDescriptorHandleForHeapStart());
        list.list.Dispatch(render[0].div_ceil(GROUP), render[1].div_ceil(GROUP), 1);
    }
    crate::barriers::record_textures(&list.list, &to_srv);

    let camera = crate::dlssfg::title_camera();
    let (view, projection, delta) = if let Some(camera) = camera {
        let view = camera.matrix;
        let position = [view[3][0], view[3][1], view[3][2]];
        let mut last = LAST_POS.lock().unwrap_or_else(|e| e.into_inner());
        let delta = last
            .map(|prev| [prev[0] - position[0], prev[1] - position[1], prev[2] - position[2]])
            .unwrap_or([0.0; 3]);
        *last = Some(position);
        (view, identity(), delta)
    } else {
        (identity(), identity(), [0.0; 3])
    };

    let mut specular_desc = DispatchIndirectSpecular {
        header: Header::new(ffx::DISPATCH_DENOISER_INDIRECT_SPECULAR),
        signal: Signal {
            input: ffx::resource(color, ffx::STATE_COMPUTE_READ),
            output: ffx::resource(&guides.color, ffx::STATE_UNORDERED_ACCESS),
            checkerboard_origin: 0,
        },
    };
    let frame = FRAME.fetch_add(1, Relaxed) as u32 + 1;
    let dispatch = DispatchDenoiser {
        header: Header { kind: ffx::DISPATCH_DENOISER, next: &mut specular_desc.header },
        command_list: list.list.as_raw(),
        linear_depth: ffx::resource(&guides.depth, ffx::STATE_COMPUTE_READ),
        motion: ffx::resource(&guides.motion, ffx::STATE_COMPUTE_READ),
        normals: ffx::resource(&guides.normals, ffx::STATE_COMPUTE_READ),
        specular_albedo: ffx::resource(&guides.specular, ffx::STATE_COMPUTE_READ),
        diffuse_albedo: ffx::resource(&guides.diffuse, ffx::STATE_COMPUTE_READ),
        motion_scale: [vectors_scale[0], vectors_scale[1], 1.0],
        jitter,
        camera_delta: delta,
        view,
        projection,
        depth_bounds: [0.0, 1.0e6],
        render,
        frame_index: if reset { 0 } else { frame },
        flags: ffx::DENOISER_DISPATCH_NON_ENCODED_ALBEDO | if reset { ffx::DENOISER_DISPATCH_RESET } else { 0 },
    };
    let api = match ffx::api() {
        Some(api) => api,
        None => {
            skip("no FidelityFX runtime");
            return;
        }
    };
    let mut context = CONTEXT.lock().unwrap_or_else(|e| e.into_inner());
    let Some((address, _)) = context.as_mut() else { return };
    let mut handle = *address as ffx::Context;
    let color_uav = crate::barriers::srv_to_uav_around(&guides.color);
    crate::barriers::record_textures(&list.list, &[color_uav[0]]);
    let result = unsafe { (api.dispatch)(&mut handle, &dispatch.header) };
    crate::barriers::record_textures(&list.list, &[color_uav[1]]);
    if result != ffx::OK {
        skip(&format!("dispatch refused ({result})"));
        return;
    }
    unsafe {
        list.list.CopyResource(color, &guides.color);
    }
    USED.fetch_add(1, Relaxed);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn denoiser_dispatch_matches_the_sdk_layout() {
        assert_eq!(std::mem::size_of::<Resource>(), 0x30);
        assert_eq!(ffx::CREATE_DENOISER, 0x0005_0001);
        assert_eq!(ffx::DISPATCH_DENOISER, 0x0005_0041);
        assert_eq!(ffx::DENOISER_VERSION, (1 << 22) | (2 << 12) | 1);
    }

    #[test]
    fn default_is_off_until_asked() {
        ask(None);
        // The process env of a test run does not set LARP_RAY_REGEN.
        if std::env::var("LARP_RAY_REGEN").is_err() {
            assert!(!asked());
        }
        ask(Some(true));
        assert!(asked());
        ask(Some(false));
        assert!(!asked());
        ask(None);
    }
}
