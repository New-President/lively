use std::time::{Duration, Instant};
use windows::Win32::Graphics::{
    Direct3D::{Fxc::D3DCompile, *},
    Direct3D11::*,
    Dxgi::Common::*,
};
use windows::core::{PCSTR, s};

const SIZE: u32 = 512;
const SHADER: &[u8] = br"
float4 vertex(uint id : SV_VertexID) : SV_Position {
    float2 uv = float2((id << 1) & 2, id & 2);
    return float4(uv.x * 2 - 1, 1 - uv.y * 2, 0, 1);
}

float4 pixel(float4 position : SV_Position) : SV_Target {
    float value = position.x * 0.001 + position.y * 0.003;
    [loop]
    for (int i = 0; i < 64; ++i) {
        value = frac(value * (value + 1.618) + 0.13);
    }
    return float4(value, 0, 0, 1);
}
";

fn compile(entry: PCSTR, profile: PCSTR) -> ID3DBlob {
    let mut bytecode = None;
    let mut diagnostics = None;
    // SAFETY: the source is a static byte slice, strings are NUL terminated,
    // and both output options are writable for the duration of the call.
    let result = unsafe {
        D3DCompile(
            SHADER.as_ptr().cast(),
            SHADER.len(),
            s!("offscreen.hlsl"),
            None,
            None,
            entry,
            profile,
            0,
            0,
            &mut bytecode,
            Some(&mut diagnostics),
        )
    };
    if let Err(error) = result {
        let message = diagnostics
            .as_ref()
            .map(|blob| String::from_utf8_lossy(blob_bytes(blob)));
        panic!("offscreen shader compilation failed: {error}: {message:?}");
    }
    bytecode.unwrap()
}

fn blob_bytes(blob: &ID3DBlob) -> &[u8] {
    // SAFETY: the blob owns this buffer and its reported size.
    unsafe { std::slice::from_raw_parts(blob.GetBufferPointer().cast(), blob.GetBufferSize()) }
}

pub struct Offscreen {
    context: ID3D11DeviceContext,
    target: ID3D11Texture2D,
    readback: ID3D11Texture2D,
}

impl Offscreen {
    pub fn new() -> Self {
        let vertex = compile(s!("vertex"), s!("vs_5_0"));
        let pixel = compile(s!("pixel"), s!("ps_5_0"));
        // SAFETY: all descriptors and outputs are live, and the context retains
        // the bound COM resources. No window or swap chain is created.
        unsafe {
            let mut device = None;
            let mut context = None;
            D3D11CreateDevice(
                None,
                D3D_DRIVER_TYPE_HARDWARE,
                Default::default(),
                D3D11_CREATE_DEVICE_FLAG(0),
                Some(&[D3D_FEATURE_LEVEL_11_0]),
                D3D11_SDK_VERSION,
                Some(&mut device),
                None,
                Some(&mut context),
            )
            .expect("D3D11 hardware device required");
            let device = device.unwrap();
            let context = context.unwrap();

            let desc = D3D11_TEXTURE2D_DESC {
                Width: SIZE,
                Height: SIZE,
                MipLevels: 1,
                ArraySize: 1,
                Format: DXGI_FORMAT_R8G8B8A8_UNORM,
                SampleDesc: DXGI_SAMPLE_DESC {
                    Count: 1,
                    Quality: 0,
                },
                Usage: D3D11_USAGE_DEFAULT,
                BindFlags: D3D11_BIND_RENDER_TARGET.0 as u32,
                ..Default::default()
            };
            let mut target = None;
            device
                .CreateTexture2D(&desc, None, Some(&mut target))
                .unwrap();
            let target = target.unwrap();
            let mut readback = None;
            device
                .CreateTexture2D(
                    &D3D11_TEXTURE2D_DESC {
                        Usage: D3D11_USAGE_STAGING,
                        BindFlags: 0,
                        CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32,
                        ..desc
                    },
                    None,
                    Some(&mut readback),
                )
                .unwrap();
            let mut view = None;
            device
                .CreateRenderTargetView(&target, None, Some(&mut view))
                .unwrap();
            let mut vs = None;
            let mut ps = None;
            device
                .CreateVertexShader(blob_bytes(&vertex), None, Some(&mut vs))
                .unwrap();
            device
                .CreatePixelShader(blob_bytes(&pixel), None, Some(&mut ps))
                .unwrap();
            context.VSSetShader(vs.as_ref(), None);
            context.PSSetShader(ps.as_ref(), None);
            context.IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
            context.OMSetRenderTargets(Some(&[view]), None);
            context.RSSetViewports(Some(&[D3D11_VIEWPORT {
                Width: SIZE as f32,
                Height: SIZE as f32,
                MaxDepth: 1.0,
                ..Default::default()
            }]));
            Self {
                context,
                target,
                readback: readback.unwrap(),
            }
        }
    }

    pub fn draw_for(&self, duration: Duration) {
        let deadline = Instant::now() + duration;
        while Instant::now() < deadline {
            // SAFETY: the context and both resources belong to this device and
            // this thread. The staging texture is mapped only after its copy.
            unsafe {
                for _ in 0..8 {
                    self.context.Draw(3, 0);
                }
                self.context.CopyResource(&self.readback, &self.target);
                let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
                self.context
                    .Map(&self.readback, 0, D3D11_MAP_READ, 0, Some(&mut mapped))
                    .expect("offscreen GPU readback failed");
                self.context.Unmap(&self.readback, 0);
            }
            // Wait after every batch so even a fast CPU cannot saturate the
            // device or leave an unbounded queue when the test exits.
            std::thread::sleep(Duration::from_millis(25));
        }
    }
}
