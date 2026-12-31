//! Take RR guides while the reflection resolve still owns the hit texture.
//! Never reuse a previous frame's data or infer a guide from dimensions alone.
use super::abi::Texture;
use crate::{
    barriers,
    host::{HostList, transition},
    reflection,
    resource::HostTexture,
};
use std::sync::{Arc, Mutex, OnceLock, Weak};
use windows::Win32::Graphics::{Direct3D12::*, Dxgi::Common::*};

struct Scene {
    frame: u64,
    depth: Weak<HostTexture>,
    colors: [Weak<HostTexture>; 3],
}
static SCENE: Mutex<Option<Scene>> = Mutex::new(None);

fn matches_scene(formats: [i32; 6]) -> bool {
    matches!(formats, [29, 28, 28, 28, 28 | 34, 28])
}

pub(crate) fn targets(views: &[crate::descriptor::RtvRecord], depth: usize) {
    let Ok(views): Result<&[_; 6], _> = views.try_into() else {
        return;
    };
    let formats = std::array::from_fn(|i| views[i].desc().map_or(0, |v| v.Format.0));
    if depth == 0 || !matches_scene(formats) {
        return;
    }
    let weak = |ptr| {
        crate::resource::host_copy_made(ptr)
            .map(|t| Arc::downgrade(&t))
            .unwrap_or_default()
    };
    *SCENE.lock().unwrap_or_else(|e| e.into_inner()) = Some(Scene {
        frame: crate::queue::presented(),
        depth: weak(depth as crate::object::This),
        colors: std::array::from_fn(|i| weak(views[i].resource)),
    });
}

const SOURCE: &str = include_str!("guides.hlsl");
const READ: D3D12_RESOURCE_STATES = D3D12_RESOURCE_STATE_ALL_SHADER_RESOURCE;
const WRITE: D3D12_RESOURCE_STATES = D3D12_RESOURCE_STATE_UNORDERED_ACCESS;
const VIEWS: [DXGI_FORMAT; 4] = [
    DXGI_FORMAT_R8G8B8A8_UNORM_SRGB,
    DXGI_FORMAT_R8G8B8A8_UNORM,
    DXGI_FORMAT_R8G8B8A8_UNORM,
    DXGI_FORMAT_R16G16B16A16_FLOAT,
];

pub(crate) struct Guides {
    heap: ID3D12DescriptorHeap,
    output: [ID3D12Resource; 4],
    size: [u32; 2],
}

impl Guides {
    pub(crate) fn textures(&self) -> [Texture; 4] {
        self.output
            .each_ref()
            .map(|t| Texture::new(t, READ.0 as u32))
    }
    pub(super) fn new(device: &ID3D12Device, size: [u32; 2]) -> windows::core::Result<Self> {
        let rgba =
            || reflection::convert::create_texture(device, size, DXGI_FORMAT_R16G16B16A16_FLOAT);
        let output = [
            rgba()?,
            rgba()?,
            rgba()?,
            reflection::convert::create_texture(device, size, DXGI_FORMAT_R32_FLOAT)?,
        ];
        // SAFETY: exactly four SRVs followed by four UAVs per in-flight slot.
        let heap = unsafe {
            device.CreateDescriptorHeap(&D3D12_DESCRIPTOR_HEAP_DESC {
                Type: D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV,
                NumDescriptors: 8,
                Flags: D3D12_DESCRIPTOR_HEAP_FLAG_SHADER_VISIBLE,
                NodeMask: 0,
            })?
        };
        Ok(Self { heap, output, size })
    }

    fn record(
        &self,
        device: &ID3D12Device,
        list: &HostList,
        pass: &reflection::Pass,
        input: [&ID3D12Resource; 4],
    ) {
        let barriers = |before, after| self.output.each_ref().map(|r| transition(r, before, after));
        // SAFETY: validated single-slice input views. No list still uses the
        // old descriptors. The caller retains the slot through GPU completion.
        unsafe {
            let stride = device
                .GetDescriptorHandleIncrementSize(D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV)
                as usize;
            let mut handle = self.heap.GetCPUDescriptorHandleForHeapStart();
            for (resource, format) in input.into_iter().zip(VIEWS) {
                let desc = D3D12_SHADER_RESOURCE_VIEW_DESC {
                    Format: format,
                    ViewDimension: D3D12_SRV_DIMENSION_TEXTURE2D,
                    Shader4ComponentMapping: D3D12_DEFAULT_SHADER_4_COMPONENT_MAPPING,
                    Anonymous: D3D12_SHADER_RESOURCE_VIEW_DESC_0 {
                        Texture2D: D3D12_TEX2D_SRV {
                            MipLevels: 1,
                            ..Default::default()
                        },
                    },
                };
                device.CreateShaderResourceView(resource, Some(&desc), handle);
                handle.ptr += stride;
            }
            for output in &self.output {
                device.CreateUnorderedAccessView(output, None, None, handle);
                handle.ptr += stride;
            }
            let cmd = &list.list;
            cmd.ResourceBarrier(&barriers(READ, WRITE));
            cmd.SetDescriptorHeaps(&[Some(self.heap.clone())]);
            cmd.SetComputeRootSignature(&pass.root);
            cmd.SetPipelineState(&pass.pso);
            cmd.SetComputeRootDescriptorTable(0, self.heap.GetGPUDescriptorHandleForHeapStart());
            cmd.Dispatch(self.size[0].div_ceil(8), self.size[1].div_ceil(8), 1);
            cmd.ResourceBarrier(&barriers(WRITE, READ));
        }
    }
}

struct Capture {
    frame: u64,
    list: u64,
    submitted: bool,
    depth: Weak<HostTexture>,
    guides: Arc<Guides>,
}
static READY: Mutex<Option<Capture>> = Mutex::new(None);

pub(crate) fn submitted(id: u64) {
    if let Some(c) = READY
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .as_mut()
        .filter(|c| c.list == id)
    {
        c.submitted = true;
    }
}

pub(crate) fn take(list: &HostList, depth: &ID3D12Resource, size: [u32; 2]) -> Option<Arc<Guides>> {
    let c = READY.lock().unwrap_or_else(|e| e.into_inner()).take()?;
    (list.kind == crate::allocators::DIRECT
        && c.frame == crate::queue::presented()
        && (c.list == list.id() || c.submitted)
        && c.guides.size == size
        && c.depth.upgrade()?.texture == *depth)
        .then_some(c.guides)
}

pub(crate) fn capture(
    list: &HostList,
    scene: u64,
    table: u64,
    used: &[jaxe_shader::UsedResource],
) -> Option<()> {
    use jaxe_shader::{ResourceType, RootType};
    if !super::available() {
        return None;
    }
    if !used.iter().any(|u| {
        u.kind == ResourceType::Srv
            && u.root == RootType::Table
            && (u.slot, u.table_offset_dwords) == (1, 16)
    }) {
        return None;
    }
    let depth = reflection::scene_depth(scene, used)?;
    let hit = reflection::table_texture(table, 16, false)?;
    let frame = crate::queue::presented();
    let [diffuse, normal, specular] = {
        let scene = SCENE.lock().unwrap_or_else(|e| e.into_inner());
        let s = scene.as_ref()?;
        if s.frame != frame || !Arc::ptr_eq(&depth, &s.depth.upgrade()?) {
            return None;
        }
        s.colors.each_ref().map(Weak::upgrade)
    };
    let inputs = [diffuse?, normal?, specular?, hit];
    // SAFETY: retained host textures own the native resources.
    let d = unsafe { depth.texture.GetDesc() };
    let size = [u32::try_from(d.Width).ok()?, d.Height];
    for (i, t) in inputs.iter().enumerate() {
        let desc = unsafe { t.texture.GetDesc() };
        let layout = list.layout_of_now(t, 0)?;
        if desc.Dimension != D3D12_RESOURCE_DIMENSION_TEXTURE2D
            || desc.Width != d.Width
            || desc.Height != d.Height
            || desc.DepthOrArraySize != 1
            || desc.SampleDesc.Count != 1
            || desc
                .Flags
                .contains(D3D12_RESOURCE_FLAG_DENY_SHADER_RESOURCE)
            || !(desc.Format == VIEWS[i] || (i < 3 && desc.Format == DXGI_FORMAT_R8G8B8A8_TYPELESS))
            || layout == barriers::LAYOUT_COMMON
            || !barriers::holds(layout, barriers::ACCESS_SHADER_RESOURCE)
        {
            return None;
        }
    }
    let device = &crate::host::host()?.device;
    static PASS: OnceLock<Option<reflection::Pass>> = OnceLock::new();
    let pass = PASS
        .get_or_init(|| {
            reflection::build(device, SOURCE)
                .map_err(|why| tracing::warn!(%why,"ANR guides unavailable"))
                .ok()
        })
        .as_ref()?;
    static POOL: Mutex<Vec<Arc<Guides>>> = Mutex::new(Vec::new());
    let guides = {
        let mut pool = POOL.lock().unwrap_or_else(|e| e.into_inner());
        pool.retain(|g| g.size == size || Arc::strong_count(g) > 1);
        if let Some(g) = pool.iter().find(|g| Arc::strong_count(g) == 1) {
            g.clone()
        } else {
            if pool.len() >= 3 {
                return None;
            }
            let new = Arc::new(Guides::new(device, size).ok()?);
            pool.push(new.clone());
            new
        }
    };
    guides.record(device, list, pass, inputs.each_ref().map(|t| &t.texture));
    list.hold(Box::new((inputs, guides.clone())));
    *READY.lock().unwrap_or_else(|e| e.into_inner()) = Some(Capture {
        frame,
        list: list.id(),
        submitted: false,
        depth: Arc::downgrade(&depth),
        guides,
    });
    Some(())
}

#[test]
fn scene_signature_rejects_unrelated_targets() {
    assert!(matches_scene([29, 28, 28, 28, 34, 28]));
    assert!(!matches_scene([28; 6]));
}

#[test]
fn guide_shader_compiles() {
    crate::host::compile(
        SOURCE,
        windows::core::s!("main"),
        windows::core::s!("cs_5_1"),
    )
    .unwrap();
}

#[test]
#[ignore = "requires a D3D12 adapter with enhanced barriers"]
fn guide_pass_records_and_executes_on_device() {
    let host = crate::host::host().unwrap();
    let device = &host.device;
    let size = [17, 15];
    let inputs = VIEWS.map(|format| {
        let format = if format == DXGI_FORMAT_R8G8B8A8_UNORM_SRGB {
            DXGI_FORMAT_R8G8B8A8_TYPELESS
        } else {
            format
        };
        reflection::convert::create_texture(device, size, format).unwrap()
    });
    let pass = reflection::build(device, SOURCE).unwrap();
    let guides = Guides::new(device, size).unwrap();
    let list = host.new_list().unwrap();
    guides.record(device, &list, &pass, inputs.each_ref());
    list.close();
    host.execute(&[&list]);
    assert_eq!(host.log_messages(), None);
    // SAFETY: query the live D3D12 device after submission.
    unsafe { device.GetDeviceRemovedReason() }.unwrap();
}
