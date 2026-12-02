//! GPU Kawarp blurred cover-art OpenGL backdrop shader (single fragment pass over a 64×64
//! blurred album-art texture with smooth crossfade, subtle domain-warped simplex noise,
//! vignette, saturation, and anti-banding dither — matching `ytm-rs` visual quality).

use std::sync::{Arc, Mutex};

use eframe::glow::{self, HasContext};

use crate::artwork::{BgArt, BG_ART_SIZE};

const VERTEX_SRC: &str = r#"
OUT vec2 v_uv;
void main() {
  vec2 p = vec2(float((gl_VertexID << 1) & 2), float(gl_VertexID & 2));
  v_uv = vec2(p.x, 1.0 - p.y);
  gl_Position = vec4(p * 2.0 - 1.0, 0.0, 1.0);
}
"#;

const FRAGMENT_SRC: &str = r#"
precision highp float;
uniform sampler2D u_a;
uniform sampler2D u_b;
uniform float u_blend;
uniform float u_time;
uniform float u_intensity;
uniform float u_scale;
uniform float u_saturation;
uniform float u_dim;
uniform float u_contrast;
uniform float u_dither;
uniform vec2 u_resolution;
IN vec2 v_uv;
#if NEW_SHADER_INTERFACE
out vec4 frag_color;
#define FRAG frag_color
#define TEX texture
#else
#define FRAG gl_FragColor
#define TEX texture2D
#endif

vec3 mod289(vec3 x) { return x - floor(x * (1.0 / 289.0)) * 289.0; }
vec2 mod289(vec2 x) { return x - floor(x * (1.0 / 289.0)) * 289.0; }
vec3 permute(vec3 x) { return mod289(((x * 34.0) + 1.0) * x); }

float snoise(vec2 v) {
  const vec4 C = vec4(0.211324865405187, 0.366025403784439, -0.577350269189626, 0.024390243902439);
  vec2 i = floor(v + dot(v, C.yy));
  vec2 x0 = v - i + dot(i, C.xx);
  vec2 i1 = (x0.x > x0.y) ? vec2(1.0, 0.0) : vec2(0.0, 1.0);
  vec4 x12 = x0.xyxy + C.xxzz;
  x12.xy -= i1;
  i = mod289(i);
  vec3 p = permute(permute(i.y + vec3(0.0, i1.y, 1.0)) + i.x + vec3(0.0, i1.x, 1.0));
  vec3 m = max(0.5 - vec3(dot(x0, x0), dot(x12.xy, x12.xy), dot(x12.zw, x12.zw)), 0.0);
  m = m * m;
  m = m * m;
  vec3 x = 2.0 * fract(p * C.www) - 1.0;
  vec3 h = abs(x) - 0.5;
  vec3 ox = floor(x + 0.5);
  vec3 a0 = x - ox;
  m *= 1.79284291400159 - 0.85373472095314 * (a0 * a0 + h * h);
  vec3 g;
  g.x = a0.x * x0.x + h.x * x0.y;
  g.yz = a0.yz * x12.xz + h.yz * x12.yw;
  return 130.0 * dot(m, g);
}

float hash(vec3 p) {
  p = fract(p * 0.1031);
  p += dot(p, p.zyx + 31.32);
  return fract((p.x + p.y) * p.z);
}

void main() {
  vec2 uv = (v_uv - 0.5) / u_scale + 0.5;
  vec2 w = clamp(uv, 0.0, 1.0);
  if (u_intensity > 0.0001) {
    float t = u_time * 0.05;
    float centerWeight = 1.0 - smoothstep(0.0, 0.72, length(uv - 0.5));
    float n1 = snoise(uv * 0.35 + vec2(t, t * 0.7));
    float n2 = snoise(uv * 0.35 + vec2(-t * 0.8, t * 0.5) + vec2(50.0, 50.0));
    float n3 = snoise(uv * 0.9 + vec2(t * 1.2, -t) + vec2(100.0, 0.0));
    float n4 = snoise(uv * 0.9 + vec2(-t, t * 1.1) + vec2(0.0, 100.0));
    vec2 warp = vec2(n1 * 0.65 + n3 * 0.35, n2 * 0.65 + n4 * 0.35) * centerWeight;
    w = clamp(uv + warp * u_intensity, 0.0, 1.0);
  }

  vec3 color = mix(TEX(u_b, w).rgb, TEX(u_a, w).rgb, u_blend);
  vec2 c = v_uv - 0.5;
  color *= 1.0 - dot(c, c) * 0.30;
  float gray = dot(color, vec3(0.299, 0.587, 0.114));
  color = mix(vec3(gray), color, u_saturation);
  color = (color - 0.5) * u_contrast + 0.5;
  color = max(color, vec3(0.0)) * u_dim;
  color += (hash(vec3(floor(v_uv * u_resolution), floor(u_time * 24.0))) - 0.5) * u_dither;
  FRAG = vec4(clamp(color, 0.0, 1.0), 1.0);
}
"#;

const UNIFORM_NAMES: [&str; 11] = [
    "u_a",
    "u_b",
    "u_blend",
    "u_time",
    "u_intensity",
    "u_scale",
    "u_saturation",
    "u_dim",
    "u_contrast",
    "u_dither",
    "u_resolution",
];

#[derive(Clone, Copy)]
pub struct BackdropParams {
    pub time: f32,
    pub blend: f32,
    pub intensity: f32,
    pub scale: f32,
    pub saturation: f32,
    pub dim: f32,
    pub contrast: f32,
    pub dither: f32,
}

struct GlState {
    program: glow::Program,
    vao: glow::VertexArray,
    tex: [glow::Texture; 2],
    cur: usize,
    loc: [Option<glow::UniformLocation>; 11],
}

#[derive(Clone)]
pub struct CoverBackdrop {
    gl: Arc<Mutex<Option<GlState>>>,
    pending: Arc<Mutex<Option<BgArt>>>,
}

unsafe fn upload_tex(gl: &glow::Context, tex: glow::Texture, art: &BgArt) {
    gl.bind_texture(glow::TEXTURE_2D, Some(tex));
    gl.tex_sub_image_2d(
        glow::TEXTURE_2D,
        0,
        0,
        0,
        BG_ART_SIZE as i32,
        BG_ART_SIZE as i32,
        glow::RGBA,
        glow::UNSIGNED_BYTE,
        glow::PixelUnpackData::Slice(Some(&art.rgba)),
    );
}

impl CoverBackdrop {
    pub fn new(gl: &glow::Context) -> Option<Self> {
        let version = eframe::egui_glow::ShaderVersion::get(gl);
        let header = format!(
            "{}\n#define NEW_SHADER_INTERFACE {}\n{}\n",
            version.version_declaration(),
            version.is_new_shader_interface() as i32,
            if version.is_new_shader_interface() {
                "#define IN in\n#define OUT out"
            } else {
                "#define IN varying\n#define OUT varying"
            }
        );

        unsafe {
            let program = gl.create_program().ok()?;
            let mut compiled = Vec::with_capacity(2);
            for (kind, src) in [
                (glow::VERTEX_SHADER, VERTEX_SRC),
                (glow::FRAGMENT_SHADER, FRAGMENT_SRC),
            ] {
                let s = gl.create_shader(kind).ok()?;
                gl.shader_source(s, &format!("{header}{src}"));
                gl.compile_shader(s);
                if !gl.get_shader_compile_status(s) {
                    gl.delete_shader(s);
                    for prev in compiled {
                        gl.delete_shader(prev);
                    }
                    gl.delete_program(program);
                    return None;
                }
                gl.attach_shader(program, s);
                compiled.push(s);
            }
            gl.link_program(program);
            let linked = gl.get_program_link_status(program);
            for s in compiled {
                gl.detach_shader(program, s);
                gl.delete_shader(s);
            }
            if !linked {
                gl.delete_program(program);
                return None;
            }

            let vao = gl.create_vertex_array().ok()?;
            let make_tex = || -> Option<glow::Texture> {
                let t = gl.create_texture().ok()?;
                gl.bind_texture(glow::TEXTURE_2D, Some(t));
                for (p, v) in [
                    (glow::TEXTURE_MIN_FILTER, glow::LINEAR),
                    (glow::TEXTURE_MAG_FILTER, glow::LINEAR),
                    (glow::TEXTURE_WRAP_S, glow::CLAMP_TO_EDGE),
                    (glow::TEXTURE_WRAP_T, glow::CLAMP_TO_EDGE),
                ] {
                    gl.tex_parameter_i32(glow::TEXTURE_2D, p, v as i32);
                }
                gl.tex_image_2d(
                    glow::TEXTURE_2D,
                    0,
                    glow::RGBA8 as i32,
                    BG_ART_SIZE as i32,
                    BG_ART_SIZE as i32,
                    0,
                    glow::RGBA,
                    glow::UNSIGNED_BYTE,
                    glow::PixelUnpackData::Slice(None),
                );
                Some(t)
            };

            let tex = [make_tex()?, make_tex()?];
            let idle = BgArt::idle();
            upload_tex(gl, tex[0], &idle);
            upload_tex(gl, tex[1], &idle);
            gl.bind_texture(glow::TEXTURE_2D, None);

            let loc = UNIFORM_NAMES.map(|n| gl.get_uniform_location(program, n));
            Some(Self {
                gl: Arc::new(Mutex::new(Some(GlState {
                    program,
                    vao,
                    tex,
                    cur: 0,
                    loc,
                }))),
                pending: Arc::new(Mutex::new(None)),
            })
        }
    }

    pub fn set_art(&self, art: BgArt) {
        *self.pending.lock().unwrap_or_else(|e| e.into_inner()) = Some(art);
    }

    pub fn paint(&self, painter: &egui::Painter, rect: egui::Rect, p: BackdropParams) {
        let gl_state = self.gl.clone();
        let pending = self.pending.clone();
        let cb = eframe::egui_glow::CallbackFn::new(move |info, glow_painter| {
            let gl = glow_painter.gl();
            let mut guard = gl_state.lock().unwrap_or_else(|e| e.into_inner());
            let Some(s) = guard.as_mut() else {
                return;
            };
            unsafe {
                if let Some(art) = pending.lock().unwrap_or_else(|e| e.into_inner()).take() {
                    s.cur ^= 1;
                    upload_tex(gl, s.tex[s.cur], &art);
                }
                gl.use_program(Some(s.program));
                gl.bind_vertex_array(Some(s.vao));

                let [u_a, u_b, u_blend, u_time, u_intensity, u_scale, u_sat, u_dim, u_contrast, u_dither, u_res] =
                    s.loc.each_ref();

                gl.active_texture(glow::TEXTURE0);
                gl.bind_texture(glow::TEXTURE_2D, Some(s.tex[s.cur]));
                gl.uniform_1_i32(u_a.as_ref(), 0);

                gl.active_texture(glow::TEXTURE1);
                gl.bind_texture(glow::TEXTURE_2D, Some(s.tex[s.cur ^ 1]));
                gl.uniform_1_i32(u_b.as_ref(), 1);

                gl.active_texture(glow::TEXTURE0);
                gl.uniform_1_f32(u_blend.as_ref(), p.blend);
                gl.uniform_1_f32(u_time.as_ref(), p.time);
                gl.uniform_1_f32(u_intensity.as_ref(), p.intensity);
                gl.uniform_1_f32(u_scale.as_ref(), p.scale);
                gl.uniform_1_f32(u_sat.as_ref(), p.saturation);
                gl.uniform_1_f32(u_dim.as_ref(), p.dim);
                gl.uniform_1_f32(u_contrast.as_ref(), p.contrast);
                gl.uniform_1_f32(u_dither.as_ref(), p.dither);

                let vp = info.viewport_in_pixels();
                gl.uniform_2_f32(u_res.as_ref(), vp.width_px as f32, vp.height_px as f32);
                gl.draw_arrays(glow::TRIANGLES, 0, 3);

                gl.bind_vertex_array(None);
                gl.use_program(None);
            }
        });
        painter.add(egui::PaintCallback {
            rect,
            callback: Arc::new(cb),
        });
    }

    pub fn destroy(&self, gl: &glow::Context) {
        if let Some(s) = self.gl.lock().unwrap_or_else(|e| e.into_inner()).take() {
            unsafe {
                gl.delete_program(s.program);
                gl.delete_vertex_array(s.vao);
                for t in s.tex {
                    gl.delete_texture(t);
                }
            }
        }
    }
}
