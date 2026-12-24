//! Draws a decoded picture into the window, with changed colours, a high dynamic range, and mpv's
//! `deband` and `sharpen`. The compositor would need more of the PC to scale it and to convert it.

use super::colour::Colour;
use super::hdr::{self, Hdr, Mapping, Range, Scene};
use super::media::{Format, Pixels, Stream};
use super::scale::{Line, Plan};
use super::view::Placed;
use crate::picture::Bitmap;
use std::sync::Arc;
use windows::Win32::Foundation::E_POINTER;
use windows::Win32::Graphics::Direct3D::*;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::core::Result;

/// The lengths of all shaders but the last, and all of them.
const SHADERS: &[u8] = include_bytes!("filter.bin");
/// Values in the rows of the table texture: light in the file, light on the screen, and hues.
const STEPS: u32 = 1024;
const SHOWN_STEPS: usize = 256;
const HUES: usize = 129;

/// mpv's `deband` and `sharpen`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Detail {
    pub deband: bool,
    pub iterations: f64,
    pub threshold: f64,
    pub range: f64,
    pub grain: f64,
    pub sharpen: f64,
}

impl Default for Detail {
    fn default() -> Self {
        Self {
            deband: false,
            iterations: 1.0,
            threshold: 48.0,
            range: 16.0,
            grain: 32.0,
            sharpen: 0.0,
        }
    }
}

impl Detail {
    /// Change one property of mpv. Returns false for another name or a value mpv refuses.
    pub fn set(&mut self, name: &str, value: f64) -> bool {
        let (field, least, most) = match name {
            "deband" => {
                self.deband = value != 0.0;
                return true;
            }
            "deband-iterations" => (&mut self.iterations, 0.0, 16.0),
            "deband-threshold" => (&mut self.threshold, 0.0, 4096.0),
            "deband-range" => (&mut self.range, 1.0, 64.0),
            "deband-grain" => (&mut self.grain, 0.0, 4096.0),
            "sharpen" => (&mut self.sharpen, f64::MIN, f64::MAX),
            _ => return false,
        };
        let fits = (least..=most).contains(&value);
        if fits {
            *field = value;
        }
        fits
    }
}

/// What the screen takes.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Output {
    Normal,
    /// Up to this brightness in cd/m².
    High(f64),
}

impl Output {
    fn range(self) -> Range {
        match self {
            Self::Normal => Range::NORMAL,
            Self::High(peak) => Range::up_to(peak),
        }
    }
}

#[repr(C)]
#[derive(Default)]
struct Settings {
    colours: [[f32; 4]; 3],
    range: [f32; 4],
    film: [f32; 4],
    pixel: [f32; 2],
    exponent: f32,
    shift: f32,
    deband: [f32; 4],
    sharpen: f32,
    noise: f32,
    seed: f32,
    mode: u32,
    whole: u32,
    bright: f32,
    counts: [u32; 2],
    turned: u32,
    fine: u32,
    unused: [u32; 2],
    places: [f32; 4],
}

/// Rows give encoded red, green and blue from what the textures hold and one.
pub fn colours(stream: &Stream, colour: &Colour) -> [[f64; 4]; 3] {
    let matrix = colour.matrix(stream.luma);
    if stream.format == Format::Bgra {
        return matrix;
    }
    // A texture gives the 10 bits as a share of 16.
    let (step, scale) = match stream.format {
        Format::P010 => (1.0 / 1023.0, 65535.0 / 65472.0),
        _ => (1.0 / 255.0, 1.0),
    };
    let depth = if stream.format == Format::P010 {
        4.0
    } else {
        1.0
    };
    let (low, brightness, chroma) = if stream.full_range {
        (0.0, 1.0, 1.0)
    } else {
        let steps = |count: f64| 1.0 / (count * depth * step);
        (16.0 * depth * step, steps(219.0), steps(224.0))
    };
    let middle = 128.0 * depth * step;
    let (red, blue) = (stream.luma.red, stream.luma.blue);
    let green = 1.0 - red - blue;
    let (from_red, from_blue) = (2.0 * (1.0 - red), 2.0 * (1.0 - blue));
    // Red, green and blue from brightness, blue and red between -0.5 and 0.5.
    let plain = [
        [1.0, 0.0, from_red],
        [1.0, -from_blue * blue / green, -from_red * red / green],
        [1.0, from_blue, 0.0],
    ];
    let plain = plain.map(|[y, b, r]| {
        let (y, b, r) = (y * brightness, b * chroma, r * chroma);
        [y * scale, b * scale, r * scale, -y * low - (b + r) * middle]
    });
    matrix.map(|row| {
        std::array::from_fn(|i| {
            let sum: f64 = (0..3).map(|k| row[k] * plain[k][i]).sum();
            sum + if i == 3 { row[3] } else { 0.0 }
        })
    })
}

struct Plane {
    texture: ID3D11Texture2D,
    view: ID3D11ShaderResourceView,
}

/// The picture that is drawn, kept to draw it again with other settings.
enum Held {
    /// One texture with both planes, for pictures from the graphics card.
    Joined(ID3D11Texture2D, [ID3D11ShaderResourceView; 2]),
    /// A texture for each plane, which every graphics card has.
    Split(Vec<Plane>),
}

/// What fits a high dynamic range to the screen.
struct Tables {
    hdr: Option<Hdr>,
    output: Output,
    texture: ID3D11Texture2D,
    view: ID3D11ShaderResourceView,
    mapping: Option<(Scene, Mapping)>,
}

/// Measures how bright a picture is.
struct Meter {
    shader: ID3D11ComputeShader,
    sums: ID3D11Buffer,
    view: ID3D11UnorderedAccessView,
    readable: ID3D11Buffer,
}

/// Where to draw, for a picture and a window of these sizes.
type Place = (Placed, (i32, i32), (i32, i32));

/// How it gets there.
#[derive(Clone)]
struct Way {
    place: Place,
    picture: Steps,
    /// Of their own if they need as much care.
    colours: Option<Steps>,
}

#[derive(Clone)]
struct Steps {
    plan: Arc<Plan>,
    readings: ID3D11ShaderResourceView,
    /// What the first step makes, if the picture gets another size.
    between: Option<(ID3D11RenderTargetView, ID3D11ShaderResourceView)>,
}

pub struct Filter {
    device: ID3D11Device,
    context: ID3D11DeviceContext,
    vertex: ID3D11VertexShader,
    gather: ID3D11PixelShader,
    pixel: ID3D11PixelShader,
    settings: ID3D11Buffer,
    sampler: ID3D11SamplerState,
    tables: Option<Tables>,
    /// None as well if the graphics card is too old.
    meter: Option<Meter>,
    scene: Option<Scene>,
    held: Option<Held>,
    way: Option<Way>,
    /// The held picture is not measured yet.
    is_new: bool,
    seed: f32,
}

pub fn describe(
    size: (i32, i32),
    format: DXGI_FORMAT,
    bind: D3D11_BIND_FLAG,
) -> D3D11_TEXTURE2D_DESC {
    D3D11_TEXTURE2D_DESC {
        Width: size.0 as u32,
        Height: size.1 as u32,
        MipLevels: 1,
        ArraySize: 1,
        Format: format,
        SampleDesc: DXGI_SAMPLE_DESC {
            Count: 1,
            Quality: 0,
        },
        Usage: D3D11_USAGE_DEFAULT,
        BindFlags: bind.0 as u32,
        ..Default::default()
    }
}

fn half((width, height): (i32, i32)) -> (i32, i32) {
    (width / 2, height / 2)
}

/// Those for the corners, for the first step to another size, for each point, and to measure.
fn shaders() -> [&'static [u8]; 4] {
    let length = |i: usize| u32::from_le_bytes(SHADERS[i * 4..][..4].try_into().unwrap()) as usize;
    let mut rest = &SHADERS[12..];
    [length(0), length(1), length(2), usize::MAX].map(|length| {
        let (shader, others) = rest.split_at(length.min(rest.len()));
        rest = others;
        shader
    })
}

impl Meter {
    fn new(device: &ID3D11Device) -> Result<Self> {
        let mut shape = D3D11_BUFFER_DESC {
            ByteWidth: 16,
            Usage: D3D11_USAGE_DEFAULT,
            BindFlags: D3D11_BIND_UNORDERED_ACCESS.0 as u32,
            MiscFlags: D3D11_RESOURCE_MISC_BUFFER_ALLOW_RAW_VIEWS.0 as u32,
            ..Default::default()
        };
        let (mut shader, mut sums, mut view, mut readable) = Default::default();
        // SAFETY: plain object creation with descriptions that live through the calls.
        unsafe {
            device.CreateComputeShader(shaders()[3], None, Some(&mut shader))?;
            device.CreateBuffer(&shape, None, Some(&mut sums))?;
            let sums = sums.ok_or(E_POINTER)?;
            let raw = D3D11_UNORDERED_ACCESS_VIEW_DESC {
                Format: DXGI_FORMAT_R32_TYPELESS,
                ViewDimension: D3D11_UAV_DIMENSION_BUFFER,
                Anonymous: D3D11_UNORDERED_ACCESS_VIEW_DESC_0 {
                    Buffer: D3D11_BUFFER_UAV {
                        FirstElement: 0,
                        NumElements: 4,
                        Flags: D3D11_BUFFER_UAV_FLAG_RAW.0 as u32,
                    },
                },
            };
            device.CreateUnorderedAccessView(&sums, Some(&raw), Some(&mut view))?;
            shape.Usage = D3D11_USAGE_STAGING;
            shape.BindFlags = 0;
            shape.MiscFlags = 0;
            shape.CPUAccessFlags = D3D11_CPU_ACCESS_READ.0 as u32;
            device.CreateBuffer(&shape, None, Some(&mut readable))?;
            Ok(Self {
                shader: shader.ok_or(E_POINTER)?,
                sums,
                view: view.ok_or(E_POINTER)?,
                readable: readable.ok_or(E_POINTER)?,
            })
        }
    }

    /// The brightness of a picture and the share of it that is not black. Everything the shader
    /// for the points reads must be set.
    fn measure(
        &self,
        context: &ID3D11DeviceContext,
        filter: &Filter,
        views: &[Option<ID3D11ShaderResourceView>],
        size: (i32, i32),
    ) -> Result<Option<(Scene, f64)>> {
        let groups = |length: i32| (length as u32).div_ceil(32);
        let (across, down) = (groups(size.0), groups(size.1));
        let mut sums = [0u32; 4];
        // SAFETY: live objects of one device; the readable buffer holds 16 bytes.
        unsafe {
            context.ClearUnorderedAccessViewUint(&self.view, &[0; 4]);
            context.CSSetShader(&self.shader, None);
            context.CSSetConstantBuffers(0, Some(&[Some(filter.settings.clone())]));
            context.CSSetSamplers(0, Some(&[Some(filter.sampler.clone())]));
            context.CSSetShaderResources(0, Some(views));
            context.CSSetUnorderedAccessViews(0, 1, Some(&Some(self.view.clone())), None);
            context.Dispatch(across, down, 1);
            context.CSSetUnorderedAccessViews(0, 1, Some(&None), None);
            context.CSSetShaderResources(0, Some(&[None, None, None]));
            context.CopyResource(&self.readable, &self.sums);
            let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
            context.Map(&self.readable, 0, D3D11_MAP_READ, 0, Some(&mut mapped))?;
            sums.copy_from_slice(std::slice::from_raw_parts(mapped.pData.cast(), 4));
            context.Unmap(&self.readable, 0);
        }
        let [counted, average, together, strongest] = sums.map(f64::from);
        Ok((counted > 0.0).then(|| {
            let scene = Scene {
                peak: strongest / 65535.0,
                average: average / counted / 16383.0,
                light: together / counted / 262_143.0 * hdr::MOST,
            };
            (scene, counted / f64::from(across * down))
        }))
    }
}

impl Filter {
    pub fn new(device: &ID3D11Device) -> Result<Self> {
        let [vertex_code, gather_code, pixel_code, _] = shaders();
        // SAFETY: plain object creation with descriptions that live through the calls.
        unsafe {
            let (mut vertex, mut gather, mut pixel, mut settings, mut sampler) = Default::default();
            device.CreateVertexShader(vertex_code, None, Some(&mut vertex))?;
            device.CreatePixelShader(gather_code, None, Some(&mut gather))?;
            device.CreatePixelShader(pixel_code, None, Some(&mut pixel))?;
            device.CreateBuffer(
                &D3D11_BUFFER_DESC {
                    ByteWidth: size_of::<Settings>() as u32,
                    Usage: D3D11_USAGE_DEFAULT,
                    BindFlags: D3D11_BIND_CONSTANT_BUFFER.0 as u32,
                    ..Default::default()
                },
                None,
                Some(&mut settings),
            )?;
            device.CreateSamplerState(
                &D3D11_SAMPLER_DESC {
                    Filter: D3D11_FILTER_MIN_MAG_MIP_LINEAR,
                    AddressU: D3D11_TEXTURE_ADDRESS_CLAMP,
                    AddressV: D3D11_TEXTURE_ADDRESS_CLAMP,
                    AddressW: D3D11_TEXTURE_ADDRESS_CLAMP,
                    ComparisonFunc: D3D11_COMPARISON_NEVER,
                    MaxLOD: f32::MAX,
                    ..Default::default()
                },
                Some(&mut sampler),
            )?;
            Ok(Self {
                device: device.clone(),
                context: device.GetImmediateContext()?,
                vertex: vertex.ok_or(E_POINTER)?,
                gather: gather.ok_or(E_POINTER)?,
                pixel: pixel.ok_or(E_POINTER)?,
                settings: settings.ok_or(E_POINTER)?,
                sampler: sampler.ok_or(E_POINTER)?,
                tables: None,
                meter: None,
                scene: None,
                held: None,
                way: None,
                is_new: false,
                seed: 0.0,
            })
        }
    }

    /// To draw into a texture.
    fn canvas(&self, texture: &ID3D11Texture2D) -> Result<ID3D11RenderTargetView> {
        let mut view = None;
        // SAFETY: a live texture and a writable output.
        unsafe {
            self.device
                .CreateRenderTargetView(texture, None, Some(&mut view))?;
        }
        view.ok_or(E_POINTER.into())
    }

    pub fn holds(&self) -> bool {
        self.held.is_some()
    }

    fn texture(&self, shape: &D3D11_TEXTURE2D_DESC) -> Result<ID3D11Texture2D> {
        texture(&self.device, shape)
    }

    fn view(
        &self,
        texture: &ID3D11Texture2D,
        format: DXGI_FORMAT,
    ) -> Result<ID3D11ShaderResourceView> {
        let shape = D3D11_SHADER_RESOURCE_VIEW_DESC {
            Format: format,
            ViewDimension: D3D_SRV_DIMENSION_TEXTURE2D,
            Anonymous: D3D11_SHADER_RESOURCE_VIEW_DESC_0 {
                Texture2D: D3D11_TEX2D_SRV {
                    MostDetailedMip: 0,
                    MipLevels: 1,
                },
            },
        };
        let mut view = None;
        // SAFETY: a live texture and a description that lives through the call.
        unsafe {
            self.device
                .CreateShaderResourceView(texture, Some(&shape), Some(&mut view))?;
        }
        view.ok_or(E_POINTER.into())
    }

    /// Keep a picture to draw it. `memory` holds it if it is not on the graphics card.
    pub fn hold(&mut self, stream: &Stream, pixels: &Pixels, memory: &[u8]) -> Result<()> {
        self.is_new = true;
        let bind = D3D11_BIND_SHADER_RESOURCE;
        let (whole, formats) = match stream.format {
            Format::Nv12 => (
                DXGI_FORMAT_NV12,
                [DXGI_FORMAT_R8_UNORM, DXGI_FORMAT_R8G8_UNORM],
            ),
            Format::P010 => (
                DXGI_FORMAT_P010,
                [DXGI_FORMAT_R16_UNORM, DXGI_FORMAT_R16G16_UNORM],
            ),
            Format::Bgra => (DXGI_FORMAT_B8G8R8A8_UNORM, [DXGI_FORMAT_B8G8R8A8_UNORM; 2]),
        };
        match pixels {
            Pixels::Texture(from, index, _) => {
                if !matches!(self.held, Some(Held::Joined(..))) {
                    let texture = self.texture(&describe(stream.size, whole, bind))?;
                    let views = [
                        self.view(&texture, formats[0])?,
                        self.view(&texture, formats[1])?,
                    ];
                    self.held = Some(Held::Joined(texture, views));
                }
                if let Some(Held::Joined(texture, _)) = &self.held {
                    copy(&self.context, texture, from, *index, stream.size);
                }
            }
            Pixels::Memory { stride, rows } => {
                if !matches!(self.held, Some(Held::Split(_))) {
                    let mut planes = Vec::new();
                    for (i, format) in formats.into_iter().enumerate() {
                        if i == 1 && stream.format == Format::Bgra {
                            break;
                        }
                        let size = if i == 0 {
                            stream.size
                        } else {
                            half(stream.size)
                        };
                        let texture = self.texture(&describe(size, format, bind))?;
                        let view = self.view(&texture, format)?;
                        planes.push(Plane { texture, view });
                    }
                    self.held = Some(Held::Split(planes));
                }
                if let Some(Held::Split(planes)) = &self.held {
                    let needed = stride
                        * if planes.len() == 2 {
                            rows + rows / 2
                        } else {
                            *rows
                        };
                    if memory.len() < needed {
                        return Err(E_POINTER.into());
                    }
                    for (i, plane) in planes.iter().enumerate() {
                        // SAFETY: the rows of this plane lie in the memory, as checked above.
                        unsafe {
                            self.context.UpdateSubresource(
                                &plane.texture,
                                0,
                                None,
                                memory[i * stride * rows..].as_ptr().cast(),
                                *stride as u32,
                                0,
                            );
                        }
                    }
                }
            }
        }
        Ok(())
    }

    /// Where to draw from now on.
    pub fn place(&mut self, place: Place, stored: Format) -> Result<()> {
        if self.way.as_ref().is_some_and(|way| way.place == place) {
            return Ok(());
        }
        let (placed, size, window) = &place;
        // The steps make values between those of the file.
        let (plan, colours, format) = if stored == Format::Bgra {
            let plan = Plan::new(placed, *size, *window);
            (plan, None, DXGI_FORMAT_R16G16B16A16_FLOAT)
        } else {
            let (plan, colours) = Plan::with_colours(placed, *size, *window);
            (plan, colours, DXGI_FORMAT_R16_FLOAT)
        };
        let colours = colours.map(|plan| self.steps(plan, DXGI_FORMAT_R16G16_FLOAT));
        self.way = Some(Way {
            place,
            picture: self.steps(plan, format)?,
            colours: colours.transpose()?,
        });
        Ok(())
    }

    fn steps(&self, plan: Plan, format: DXGI_FORMAT) -> Result<Steps> {
        let (across, down) = (&plan.across, &plan.down);
        let width = across.window.max(down.window) as usize;
        let mut rows = Vec::new();
        for pair in [across, down].iter().flat_map(|line| line.rows.chunks(2)) {
            let reading = |row: usize, point: usize| {
                let row = pair.get(row).and_then(|row| row.get(point));
                row.copied().unwrap_or_default()
            };
            rows.extend((0..width).map(|point| [reading(0, point), reading(1, point)]));
        }
        // A picture outside the window needs none, but a texture has at least one row.
        rows.resize(rows.len().max(width), Default::default());
        let pairs = DXGI_FORMAT_R32G32B32A32_FLOAT;
        let size = (width as i32, (rows.len() / width) as i32);
        let texture = self.texture(&describe(size, pairs, D3D11_BIND_SHADER_RESOURCE))?;
        // SAFETY: the pairs fill every row of the texture.
        unsafe {
            let data = rows.as_ptr().cast();
            self.context
                .UpdateSubresource(&texture, 0, None, data, width as u32 * 16, 0);
        }
        let readings = self.view(&texture, pairs)?;
        let between = if plan.is_whole() {
            None
        } else {
            let bind = D3D11_BIND_SHADER_RESOURCE | D3D11_BIND_RENDER_TARGET;
            let texture = self.texture(&describe((across.window, plan.height), format, bind))?;
            Some((self.canvas(&texture)?, self.view(&texture, format)?))
        };
        Ok(Steps {
            plan: Arc::new(plan),
            readings,
            between,
        })
    }

    /// Set a row of the table texture.
    fn fill(&self, texture: &ID3D11Texture2D, row: u32, values: &[f32]) {
        let area = D3D11_BOX {
            left: 0,
            top: row,
            front: 0,
            right: values.len() as u32,
            bottom: row + 1,
            back: 1,
        };
        // SAFETY: the box has as many values as the slice, and no row is longer than the texture.
        unsafe {
            let data = values.as_ptr().cast();
            self.context
                .UpdateSubresource(texture, 0, Some(&area), data, STEPS * 4, 0);
        }
    }

    fn make_tables(&mut self, hdr: Option<Hdr>, output: Output) -> Result<()> {
        if let Some(old) = &self.tables
            && (old.hdr, old.output) == (hdr, output)
        {
            return Ok(());
        }
        let format = DXGI_FORMAT_R32_FLOAT;
        let shape = describe((STEPS as i32, 4), format, D3D11_BIND_SHADER_RESOURCE);
        let texture = self.texture(&shape)?;
        if let Some(hdr) = &hdr {
            self.fill(&texture, 0, &hdr.table(STEPS as usize));
        }
        if output == Output::Normal || hdr.is_none() {
            for (row, table) in (2..).zip(hdr::hues(HUES)) {
                self.fill(&texture, row, &table);
            }
        }
        let view = self.view(&texture, format)?;
        self.tables = Some(Tables {
            hdr,
            output,
            texture,
            view,
            mapping: None,
        });
        self.scene = None;
        self.is_new = true;
        Ok(())
    }

    /// Fit the brightness of the held picture to the screen, and tell the shader.
    fn fit(
        &mut self,
        settings: &mut Settings,
        views: &[Option<ID3D11ShaderResourceView>],
        hdr: &Hdr,
        output: Output,
        size: (i32, i32),
    ) -> Result<()> {
        // A screen that is told to take everything needs no fitting.
        if std::mem::take(&mut self.is_new) && output != Output::High(hdr::MOST) {
            if self.meter.is_none() && self.scene.is_none() {
                self.meter = Meter::new(&self.device).ok();
            }
            self.send(settings);
            let measured = match &self.meter {
                Some(meter) => meter.measure(&self.context, self, views, size)?,
                None => None,
            };
            match (&mut self.scene, measured) {
                (Some(scene), Some((next, share))) => scene.follow(next, share),
                (None, Some((next, _))) => self.scene = Some(next),
                _ => {}
            }
        }
        let scene = self.scene.unwrap_or_else(|| Scene::unknown(hdr));
        let Some(tables) = &self.tables else {
            return Err(E_POINTER.into());
        };
        let is_near = |(old, _): &(Scene, Mapping)| old.is_near(&scene);
        if !tables.mapping.as_ref().is_some_and(is_near) {
            let mapping = Mapping::new(&scene, output.range(), SHOWN_STEPS);
            self.fill(&tables.texture, 1, &mapping.table);
            if let Some(tables) = &mut self.tables {
                tables.mapping = Some((scene, mapping));
            }
        }
        if let Some(Tables {
            mapping: Some((_, mapping)),
            ..
        }) = &self.tables
        {
            settings.range[2] = mapping.reach as f32;
            settings.range[3] = mapping.exposure as f32;
            settings.film[0] = mapping.flare as f32;
            settings.film[1] = mapping.knee as f32;
            settings.film[2] = (1.0 / mapping.knee_gain) as f32;
        }
        Ok(())
    }

    fn send(&self, settings: &Settings) {
        // SAFETY: the settings have the size of their buffer.
        unsafe {
            let data = std::ptr::from_ref(settings).cast();
            self.context
                .UpdateSubresource(&self.settings, 0, None, data, 0, 0);
        }
    }

    /// Draw the held picture into a texture, at the place it was given. The rest becomes black.
    pub fn draw(
        &mut self,
        target: &ID3D11Texture2D,
        stream: &Stream,
        colour: &Colour,
        detail: &Detail,
        output: Output,
    ) -> Result<()> {
        let mut views = match &self.held {
            Some(Held::Joined(_, views)) => views.iter().cloned().map(Some).collect(),
            Some(Held::Split(planes)) => planes
                .iter()
                .map(|plane| Some(plane.view.clone()))
                .collect::<Vec<_>>(),
            None => return Err(E_POINTER.into()),
        };
        let Way {
            picture,
            colours: fine,
            ..
        } = self.way.clone().ok_or(E_POINTER)?;
        let (across, down) = (&picture.plan.across, &picture.plan.down);
        views.resize(2, None);
        views.push(if stream.hdr.is_some() || stream.wide {
            self.make_tables(stream.hdr, output)?;
            self.tables.as_ref().map(|tables| tables.view.clone())
        } else {
            None
        });
        views.push(Some(picture.readings.clone()));
        // Colours BT.2020 has, but not a normal brightness, always go to a normal range.
        let range = stream.hdr.map_or(Range::NORMAL, |_| output.range());
        let (bright, power) = stream.hdr.map_or((1.0, 0.0), |hdr| hdr.system(range));
        let single = |row: [f64; 4]| row.map(|v| v as f32);
        self.seed = (self.seed + 0.618) % 1.0;
        let (width, height) = (stream.size.0 as f32, stream.size.1 as f32);
        // The same grain is much more light where the scale reaches further.
        let grain = stream.hdr.map_or(1.0, |hdr| hdr.reach());
        let deband = [
            // As mpv scales them.
            detail.threshold / 16384.0,
            detail.range,
            detail.grain / 8192.0 / grain,
            if detail.deband {
                detail.iterations
            } else {
                0.0
            },
        ];
        let share = |light: f64| (light / hdr::MOST) as f32;
        let mut settings = Settings {
            colours: colours(stream, colour).map(single),
            range: [share(range.black), share(range.white), 1.0, 1.0],
            film: [0.0, 0.0, 0.0, power as f32],
            pixel: [1.0 / width, 1.0 / height],
            exponent: colour.exponent() as f32,
            // Colour lies on the left of the two pixels it belongs to.
            shift: 0.5 / width,
            deband: single(deband),
            sharpen: detail.sharpen as f32,
            // Hides the steps of 8 bits where the picture has more.
            noise: if stream.format == Format::P010 && output == Output::Normal {
                1.0 / 255.0
            } else {
                0.0
            },
            seed: self.seed,
            mode: match (stream.hdr, output) {
                (Some(_), Output::Normal) => 1,
                (Some(_), Output::High(_)) => 2,
                (None, _) if stream.wide => 3,
                _ => 0,
            },
            whole: u32::from(stream.format == Format::Bgra),
            bright: bright as f32,
            counts: match picture.between {
                Some(_) => [across, down].map(|line| line.rows.len().div_ceil(2) as u32),
                None => [0; 2],
            },
            turned: picture.plan.turned.into(),
            fine: fine.is_some().into(),
            unused: [0; 2],
            places: [
                across.places.0,
                across.places.1,
                down.places.0,
                down.places.1,
            ],
        };
        if let Some(hdr) = &stream.hdr {
            self.fit(&mut settings, &views, hdr, output, stream.size)?;
        }
        self.send(&settings);
        let canvas = self.canvas(target)?;
        let covers = |line: &Line| line.start == 0 && line.end == line.window;
        // SAFETY: live objects of one device.
        unsafe {
            let context = &self.context;
            if !(covers(across) && covers(down)) {
                context.ClearRenderTargetView(&canvas, &[0.0, 0.0, 0.0, 1.0]);
            }
            context.IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
            context.VSSetShader(&self.vertex, None);
            context.PSSetConstantBuffers(0, Some(&[Some(self.settings.clone())]));
            context.PSSetSamplers(0, Some(&[Some(self.sampler.clone())]));
            let mut last = [None, None];
            let paint = |shader, canvas, (top, bottom): (i32, i32)| {
                if across.start >= across.end || top >= bottom {
                    return;
                }
                context.RSSetViewports(Some(&[D3D11_VIEWPORT {
                    TopLeftX: across.start as f32,
                    TopLeftY: top as f32,
                    Width: (across.end - across.start) as f32,
                    Height: (bottom - top) as f32,
                    MaxDepth: 1.0,
                    ..Default::default()
                }]));
                context.PSSetShader(shader, None);
                context.OMSetRenderTargets(Some(&[Some(canvas)]), None);
                context.Draw(3, 0);
                // A view of a swap chain's buffer must not stay.
                context.OMSetRenderTargets(None, None);
            };
            let gather = |steps: &Steps, from: &Option<ID3D11ShaderResourceView>| {
                let (canvas, gathered) = steps.between.clone()?;
                context.PSSetShaderResources(0, Some(std::slice::from_ref(from)));
                context.PSSetShaderResources(3, Some(&[Some(steps.readings.clone())]));
                paint(&self.gather, canvas, steps.plan.read());
                Some(gathered)
            };
            if let Some(steps) = &fine {
                let gathered = gather(steps, &views[1]);
                last = [Some(steps.readings.clone()), gathered];
            }
            views.push(gather(&picture, &views[0]));
            views.extend(last);
            context.PSSetShaderResources(0, Some(&views));
            paint(&self.pixel, canvas, (down.start, down.end));
            context.PSSetShaderResources(0, Some(&[const { None }; 7]));
        }
        Ok(())
    }

    /// The held picture in its own size, as a normal screen shows it.
    pub fn bitmap(&mut self, stream: &Stream, colour: &Colour, detail: &Detail) -> Result<Bitmap> {
        let format = DXGI_FORMAT_B8G8R8A8_UNORM;
        let shape = describe(stream.size, format, D3D11_BIND_RENDER_TARGET);
        let target = self.texture(&shape)?;
        self.place((Placed::WHOLE, stream.size, stream.size), stream.format)?;
        self.draw(&target, stream, colour, detail, Output::Normal)?;
        read(&self.context, &target, shape)
    }
}

pub fn texture(device: &ID3D11Device, shape: &D3D11_TEXTURE2D_DESC) -> Result<ID3D11Texture2D> {
    let mut texture = None;
    // SAFETY: a description that lives through the call.
    unsafe {
        device.CreateTexture2D(shape, None, Some(&mut texture))?;
    }
    texture.ok_or(E_POINTER.into())
}

/// Read a texture of this shape, which has four bytes for each point.
pub fn read(
    context: &ID3D11DeviceContext,
    from: &ID3D11Texture2D,
    shape: D3D11_TEXTURE2D_DESC,
) -> Result<Bitmap> {
    let (width, height) = (shape.Width as i32, shape.Height as i32);
    let stride = width as usize * 4;
    let mut pixels = Vec::with_capacity(stride * height as usize);
    // SAFETY: both textures have this size; rows are read while the texture is mapped.
    unsafe {
        let readable = texture(
            &context.GetDevice()?,
            &D3D11_TEXTURE2D_DESC {
                Usage: D3D11_USAGE_STAGING,
                BindFlags: 0,
                CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32,
                ..shape
            },
        )?;
        context.CopyResource(&readable, from);
        let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
        context.Map(&readable, 0, D3D11_MAP_READ, 0, Some(&mut mapped))?;
        for row in 0..height as usize {
            let row = mapped
                .pData
                .cast::<u8>()
                .add(row * mapped.RowPitch as usize);
            pixels.extend_from_slice(std::slice::from_raw_parts(row, stride));
        }
        context.Unmap(&readable, 0);
    }
    Ok(Bitmap {
        width,
        height,
        pixels,
    })
}

/// Copy a picture of a decoder, whose textures can be larger.
pub fn copy(
    context: &ID3D11DeviceContext,
    target: &ID3D11Texture2D,
    from: &ID3D11Texture2D,
    index: u32,
    (width, height): (i32, i32),
) {
    let area = D3D11_BOX {
        left: 0,
        top: 0,
        front: 0,
        right: width as u32,
        bottom: height as u32,
        back: 1,
    };
    // SAFETY: live objects of one device; the box lies within both textures.
    unsafe {
        context.CopySubresourceRegion(target, 0, 0, 0, 0, from, index, Some(&area));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::native::colour::{BT601, BT709, BT2020};
    use windows::Win32::Graphics::Direct3D::Fxc::*;
    use windows::core::{PCSTR, s};

    /// `LIVELY_WRITE_SHADERS=1` writes the file instead.
    #[test]
    fn the_shaders_are_up_to_date() {
        let source = include_str!("filter.hlsl").replace("\r\n", "\n");
        let compile = |entry: PCSTR, target: PCSTR| {
            let (mut code, mut errors) = (None, None);
            let flags = D3DCOMPILE_OPTIMIZATION_LEVEL3 | D3DCOMPILE_ENABLE_STRICTNESS;
            // SAFETY: the source, the names and the outputs live through the calls.
            unsafe {
                let bytes = |blob: &ID3DBlob| {
                    std::slice::from_raw_parts(blob.GetBufferPointer().cast(), blob.GetBufferSize())
                        .to_vec()
                };
                let result = D3DCompile(
                    source.as_ptr().cast(),
                    source.len(),
                    None,
                    None,
                    None,
                    entry,
                    target,
                    flags,
                    0,
                    &mut code,
                    Some(&mut errors),
                );
                // Each shader also hears about what only the others can do.
                if result.is_err() {
                    panic!("{}", String::from_utf8_lossy(&bytes(&errors.unwrap())));
                }
                let mut code = bytes(&code.unwrap());
                // Names and types of what a shader reads are only for tools.
                let strip = D3DCOMPILER_STRIP_REFLECTION_DATA.0 | D3DCOMPILER_STRIP_DEBUG_INFO.0;
                let stripped =
                    D3DStripShader(code.as_mut_ptr().cast(), code.len(), strip as u32).unwrap();
                bytes(&stripped)
            }
        };
        let vertex = compile(s!("corners"), s!("vs_4_0"));
        let gather = compile(s!("gather"), s!("ps_4_0"));
        let pixel = compile(s!("paint"), s!("ps_4_0"));
        let mut all = Vec::new();
        for shader in [&vertex, &gather, &pixel] {
            all.extend((shader.len() as u32).to_le_bytes());
        }
        all.extend([vertex, gather, pixel].concat());
        all.extend(compile(s!("measure"), s!("cs_5_0")));
        if std::env::var_os("LIVELY_WRITE_SHADERS").is_some() {
            std::fs::write("src/native/filter.bin", &all).unwrap();
        } else {
            assert!(all == SHADERS, "run this test with LIVELY_WRITE_SHADERS=1");
        }
    }

    #[test]
    fn the_matrix_covers_every_way_to_store_colours() {
        for (format, steps, full_range) in [
            (Format::Nv12, 1.0, false),
            (Format::Nv12, 1.0, true),
            (Format::P010, 4.0, false),
            (Format::P010, 4.0, true),
        ] {
            for luma in [BT601, BT709, BT2020] {
                let stream = Stream {
                    format,
                    full_range,
                    luma,
                    ..Stream::default()
                };
                let rows = colours(&stream, &Colour::default());
                // What the shader reads for a number in the file.
                let read = |value: f64| match format {
                    Format::P010 => value * 64.0 / 65535.0,
                    _ => value / 255.0,
                };
                let shown = |y: f64, b: f64, r: f64| {
                    let input = [read(y), read(b), read(r), 1.0];
                    rows.map(|row| (0..4).map(|i| row[i] * input[i]).sum::<f64>())
                };
                let close = |a: [f64; 3], b: [f64; 3]| (0..3).all(|i| (a[i] - b[i]).abs() < 0.002);
                let middle = 128.0 * steps;
                let (black, white) = if full_range {
                    (0.0, 256.0 * steps - 1.0)
                } else {
                    (16.0 * steps, 235.0 * steps)
                };
                assert!(close(shown(black, middle, middle), [0.0; 3]), "{stream:?}");
                assert!(close(shown(white, middle, middle), [1.0; 3]), "{stream:?}");
                // Pure red has the most of the red difference.
                let most = if full_range {
                    white / 2.0
                } else {
                    112.0 * steps
                };
                let y = black + luma.red * (white - black);
                let b = middle - most * luma.red / (1.0 - luma.blue);
                assert!(
                    close(shown(y, b, middle + most), [1.0, 0.0, 0.0]),
                    "{stream:?}"
                );
            }
        }
    }

    #[test]
    fn properties_have_the_ranges_of_mpv() {
        let mut detail = Detail::default();
        let plain = detail;
        for (name, value, taken) in [
            ("deband-threshold", 5000.0, false),
            ("deband-range", 0.0, false),
            ("deband-iterations", 17.0, false),
            ("scale", 1.0, false),
            ("deband-grain", 0.0, true),
        ] {
            assert_eq!(detail.set(name, value), taken, "{name}");
        }
        assert_eq!(detail.sharpen, plain.sharpen);
        assert!(!detail.deband && detail.set("deband", 1.0) && detail.deband);
    }
}
