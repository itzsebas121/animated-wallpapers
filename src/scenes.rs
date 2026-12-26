//! Wallpapers drawn in real time by the GPU, with no video files.
//! The same `assets/scenes.txt` code is used here (HLSL) and in the panel (GLSL).
use crate::logic::Pointer;
use serde::Deserialize;
use windows::core::{s, Error, Interface, Result, HSTRING, PCSTR};
use windows::Win32::Foundation::E_INVALIDARG;
use windows::Win32::Graphics::Direct3D::Fxc::{D3DCompile, D3DCOMPILE_OPTIMIZATION_LEVEL3};
use windows::Win32::Graphics::Direct3D::*;
use windows::Win32::Graphics::Direct3D11::*;

const SOURCE: &str = include_str!("../assets/scenes.txt");
const LIST: &str = include_str!("../assets/scenes.json");
const PRELUDE: &str = "
#define vec2 float2
#define vec3 float3
#define mix lerp
#define fract frac
cbuffer Uniforms : register(b0) { float2 R; float T; float padding; float4 K0; float4 K1; float4 K2; float4 K3; float4 M[16]; }
#define C0 K0.rgb
#define C1 K1.rgb
#define C2 K2.rgb
#define C3 K3.rgb
";

#[derive(Deserialize)]
struct Catalog {
    /// Name, title, drawing resolution as a % of the screen, and whether it reacts to the mouse.
    scenes: Vec<(String, String, i32, bool)>,
    palettes: Vec<[String; 6]>,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct Uniforms {
    size: [f32; 2],
    time: f32,
    padding: f32,
    colors: [[f32; 4]; 4],
    pointer: [[f32; 4]; 16],
}

pub struct Scene {
    vertex: ID3D11VertexShader,
    pixel: ID3D11PixelShader,
    data: ID3D11Buffer,
    colors: [[f32; 4]; 4],
    scale: i32,
    pub reactive: bool,
}

fn color(h: &str) -> [f32; 4] {
    let n = u32::from_str_radix(h.trim_start_matches('#'), 16).unwrap_or(0);
    [(n >> 16 & 255) as f32 / 255.0, (n >> 8 & 255) as f32 / 255.0, (n & 255) as f32 / 255.0, 1.0]
}

fn compile(code: &str, entry: PCSTR, profile: PCSTR) -> Result<Vec<u8>> {
    let (mut b, mut e) = (None, None);
    unsafe {
        let r = D3DCompile(
            code.as_ptr() as *const _,
            code.len(),
            PCSTR::null(),
            None,
            None,
            entry,
            profile,
            D3DCOMPILE_OPTIMIZATION_LEVEL3,
            0,
            &mut b,
            Some(&mut e),
        );
        let bytes = |b: &ID3DBlob| {
            std::slice::from_raw_parts(b.GetBufferPointer() as *const u8, b.GetBufferSize()).to_vec()
        };
        match (r, b) {
            (Ok(()), Some(b)) => Ok(bytes(&b)),
            (r, _) => {
                let t = e.map(|e| String::from_utf8_lossy(&bytes(&e)).into_owned()).unwrap_or_default();
                let hr = r.err().map(|e| e.code()).unwrap_or(E_INVALIDARG);
                Err(Error::new(hr, HSTRING::from(t).to_string()))
            }
        }
    }
}

fn pixel(id: &str) -> Result<Vec<u8>> {
    let code = format!(
        "{PRELUDE}{SOURCE}
float4 entry(float4 s : SV_Position) : SV_Target {{
  float2 q = float2(s.x, R.y - s.y);
  return float4({id}((q - 0.5 * R) / min(R.x, R.y), T), 1.0);
}}"
    );
    compile(&code, s!("entry"), s!("ps_4_0"))
}

impl Scene {
    pub fn new(d3d: &ID3D11Device, id: &str, palette: &str) -> Result<Self> {
        let l: Catalog = serde_json::from_str(LIST).map_err(|_| Error::from(E_INVALIDARG))?;
        let p = l.palettes.iter().find(|p| p[0] == palette).ok_or(E_INVALIDARG)?;
        let &(_, _, scale, reactive) = l.scenes.iter().find(|e| e.0 == id).ok_or(E_INVALIDARG)?;
        let v = compile(
            "float4 entry(uint i : SV_VertexID) : SV_Position { float2 v = float2((i << 1) & 2, i & 2); return float4(v * float2(2, -2) + float2(-1, 1), 0, 1); }",
            s!("entry"),
            s!("vs_4_0"),
        )?;
        let f = pixel(id)?;
        let (mut vertex, mut pix, mut data) = (None, None, None);
        unsafe {
            d3d.CreateVertexShader(&v, None, Some(&mut vertex))?;
            d3d.CreatePixelShader(&f, None, Some(&mut pix))?;
            let d = D3D11_BUFFER_DESC {
                ByteWidth: std::mem::size_of::<Uniforms>() as u32,
                Usage: D3D11_USAGE_DEFAULT,
                BindFlags: D3D11_BIND_CONSTANT_BUFFER.0 as u32,
                ..Default::default()
            };
            d3d.CreateBuffer(&d, None, Some(&mut data))?;
        }
        Ok(Self {
            vertex: vertex.ok_or(E_INVALIDARG)?,
            pixel: pix.ok_or(E_INVALIDARG)?,
            data: data.ok_or(E_INVALIDARG)?,
            colors: [color(&p[2]), color(&p[3]), color(&p[4]), color(&p[5])],
            scale,
            reactive,
        })
    }

    /// Size it is drawn at; Windows scales it up to the screen.
    pub fn size(&self, width: i32, height: i32) -> (i32, i32) {
        ((width * self.scale / 100).max(1), (height * self.scale / 100).max(1))
    }

    pub fn draw(
        &self,
        d3d: &ID3D11Device,
        canvas: &ID3D11Texture2D,
        (w, h): (i32, i32),
        t: f64,
        pointer: &Pointer,
    ) -> Result<()> {
        unsafe {
            let c = d3d.GetImmediateContext()?;
            let mut v = None;
            d3d.CreateRenderTargetView(&canvas.cast::<ID3D11Resource>()?, None, Some(&mut v))?;
            let d = Uniforms {
                size: [w as f32, h as f32],
                time: t as f32,
                padding: 0.0,
                colors: self.colors,
                pointer: pointer.data,
            };
            c.UpdateSubresource(&self.data, 0, None, &d as *const _ as *const _, 0, 0);
            c.OMSetRenderTargets(Some(&[v]), None);
            c.RSSetViewports(Some(&[D3D11_VIEWPORT { Width: w as f32, Height: h as f32, MaxDepth: 1.0, ..Default::default() }]));
            c.IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
            c.VSSetShader(&self.vertex, None);
            c.PSSetShader(&self.pixel, None);
            c.PSSetConstantBuffers(0, Some(&[Some(self.data.clone())]));
            c.Draw(3, 0);
            c.OMSetRenderTargets(None, None);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_scene_compiles() {
        let l: Catalog = serde_json::from_str(LIST).unwrap();
        assert_eq!((l.scenes.len(), l.palettes.len()), (20, 12));
        for e in &l.scenes {
            assert!((25..=100).contains(&e.2));
            if let Err(x) = pixel(&e.0) {
                panic!("{}: {}", e.0, x.message());
            }
        }
    }
}
