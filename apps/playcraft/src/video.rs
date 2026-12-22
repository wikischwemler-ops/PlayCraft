//! Draws video pictures: uploads the planes and converts them to RGB in a shader.

use eframe::egui;
use eframe::egui_glow;
use eframe::glow::{self, HasContext};
use pc_media::reader::{Format, Frame, Matrix, Transfer};
use std::sync::{Arc, Mutex};

const VERTEX: &str = "#version 140
in vec2 corner;
uniform vec4 area; // left, bottom, width, height in clip space
uniform int turns;
out vec2 uv;
void main() {
    vec2 p = vec2(corner.x, 1.0 - corner.y);
    if (turns == 1) uv = vec2(p.y, 1.0 - p.x);
    else if (turns == 2) uv = vec2(1.0 - p.x, 1.0 - p.y);
    else if (turns == 3) uv = vec2(1.0 - p.y, p.x);
    else uv = p;
    gl_Position = vec4(area.xy + corner * area.zw, 0.0, 1.0);
}";

const FRAGMENT: &str = "#version 140
in vec2 uv;
out vec4 color;
uniform sampler2D luma;
uniform sampler2D chroma;
uniform vec2 scale;   // black level and gain for luma
uniform float cgain;
uniform vec4 matrix;  // Cr to R, Cb to G, Cr to G, Cb to B
uniform int transfer; // 0 normal, 1 PQ, 2 HLG
uniform bool wide;

// brightness relative to normal white (203 cd/m2)
vec3 pq(vec3 v) {
    vec3 p = pow(max(v, 0.0), vec3(1.0 / 78.84375));
    vec3 l = pow(max(p - 0.8359375, 0.0) / (18.8515625 - 18.6875 * p), vec3(1.0 / 0.1593017578125));
    return l * 10000.0 / 203.0;
}
vec3 hlg(vec3 v) {
    vec3 lo = v * v / 3.0;
    vec3 hi = (exp((v - 0.55991073) / 0.17883277) + 0.28466892) / 12.0;
    vec3 s = mix(hi, lo, lessThanEqual(v, vec3(0.5)));
    float y = dot(s, vec3(0.2627, 0.6780, 0.0593));
    return s * pow(max(y, 1e-6), 0.2) * 1000.0 / 203.0;
}
void main() {
    float y = (texture(luma, uv).r - scale.x) * scale.y;
    vec2 c = (texture(chroma, uv).rg - 0.50196) * cgain;
    vec3 rgb = vec3(y + matrix.x * c.y, y - matrix.y * c.x - matrix.z * c.y, y + matrix.w * c.x);
    if (transfer != 0) {
        vec3 l = transfer == 1 ? pq(rgb) : hlg(clamp(rgb, 0.0, 1.0));
        if (wide) l = max(mat3(1.6605, -0.1246, -0.0182, -0.5876, 1.1329, -0.1006, -0.0728, -0.0083, 1.1187) * l, 0.0);
        // compress highlights above normal white, keep the hue
        float m = max(l.r, max(l.g, l.b));
        l *= (1.0 + m / 24.0) / (1.0 + m);
        rgb = pow(l * 1.6, vec3(1.0 / 2.2));
    }
    color = vec4(clamp(rgb, 0.0, 1.0), 1.0);
}";

struct Gl {
    program: glow::Program,
    vao: glow::VertexArray,
    luma: glow::Texture,
    chroma: glow::Texture,
    shown: *const Frame,
    size: (u32, u32, bool),
}

// SAFETY: the pointer is only compared, never read.
unsafe impl Send for Gl {}

#[derive(Clone, Default)]
pub struct Renderer {
    gl: Arc<Mutex<Option<Gl>>>,
}

impl Gl {
    unsafe fn new(gl: &glow::Context) -> Result<Gl, String> {
        // SAFETY: called with the current GL context.
        unsafe {
            let program = gl.create_program()?;
            for (kind, src) in [
                (glow::VERTEX_SHADER, VERTEX),
                (glow::FRAGMENT_SHADER, FRAGMENT),
            ] {
                let s = gl.create_shader(kind)?;
                gl.shader_source(s, src);
                gl.compile_shader(s);
                if !gl.get_shader_compile_status(s) {
                    return Err(gl.get_shader_info_log(s));
                }
                gl.attach_shader(program, s);
                gl.delete_shader(s);
            }
            gl.bind_attrib_location(program, 0, "corner");
            gl.link_program(program);
            if !gl.get_program_link_status(program) {
                return Err(gl.get_program_info_log(program));
            }
            let vao = gl.create_vertex_array()?;
            gl.bind_vertex_array(Some(vao));
            let vbo = gl.create_buffer()?;
            gl.bind_buffer(glow::ARRAY_BUFFER, Some(vbo));
            let corners: Vec<u8> = [0f32, 0., 1., 0., 0., 1., 1., 1.]
                .iter()
                .flat_map(|v| v.to_ne_bytes())
                .collect();
            gl.buffer_data_u8_slice(glow::ARRAY_BUFFER, &corners, glow::STATIC_DRAW);
            gl.enable_vertex_attrib_array(0);
            gl.vertex_attrib_pointer_f32(0, 2, glow::FLOAT, false, 0, 0);
            gl.bind_vertex_array(None);
            gl.bind_buffer(glow::ARRAY_BUFFER, None);
            Ok(Gl {
                program,
                vao,
                luma: gl.create_texture()?,
                chroma: gl.create_texture()?,
                shown: std::ptr::null(),
                size: (0, 0, false),
            })
        }
    }

    unsafe fn upload(&mut self, gl: &glow::Context, f: &Frame) {
        let fmt = &f.format;
        let size = (fmt.width, fmt.height, fmt.ten_bit);
        let (cw, ch) = (fmt.width.div_ceil(2) as i32, fmt.height.div_ceil(2) as i32);
        let ty = if fmt.ten_bit {
            glow::UNSIGNED_SHORT
        } else {
            glow::UNSIGNED_BYTE
        };
        let (one, two) = if fmt.ten_bit {
            (glow::R16, glow::RG16)
        } else {
            (glow::R8, glow::RG8)
        };
        // SAFETY: the slices hold exactly the rows that are uploaded.
        unsafe {
            gl.pixel_store_i32(glow::UNPACK_ALIGNMENT, 1);
            for (tex, internal, format, w, h, data) in [
                (
                    self.luma,
                    one,
                    glow::RED,
                    fmt.width as i32,
                    fmt.height as i32,
                    f.luma(),
                ),
                (self.chroma, two, glow::RG, cw, ch, f.chroma()),
            ] {
                gl.bind_texture(glow::TEXTURE_2D, Some(tex));
                if size != self.size {
                    for k in [glow::TEXTURE_WRAP_S, glow::TEXTURE_WRAP_T] {
                        gl.tex_parameter_i32(glow::TEXTURE_2D, k, glow::CLAMP_TO_EDGE as i32);
                    }
                    gl.tex_parameter_i32(
                        glow::TEXTURE_2D,
                        glow::TEXTURE_MIN_FILTER,
                        glow::LINEAR as i32,
                    );
                    let data = glow::PixelUnpackData::Slice(Some(data));
                    gl.tex_image_2d(
                        glow::TEXTURE_2D,
                        0,
                        internal as i32,
                        w,
                        h,
                        0,
                        format,
                        ty,
                        data,
                    );
                } else {
                    let data = glow::PixelUnpackData::Slice(Some(data));
                    gl.tex_sub_image_2d(glow::TEXTURE_2D, 0, 0, 0, w, h, format, ty, data);
                }
            }
            gl.pixel_store_i32(glow::UNPACK_ALIGNMENT, 4);
        }
        self.size = size;
        self.shown = f;
    }

    unsafe fn draw(&self, gl: &glow::Context, f: &Format, turns: u8, area: [f32; 4], sharp: bool) {
        // SAFETY: called with the current GL context and textures of this object.
        unsafe {
            gl.use_program(Some(self.program));
            let filter = if sharp { glow::NEAREST } else { glow::LINEAR } as i32;
            for (unit, tex, name) in [(1, self.chroma, "chroma"), (0, self.luma, "luma")] {
                gl.active_texture(glow::TEXTURE0 + unit);
                gl.bind_texture(glow::TEXTURE_2D, Some(tex));
                gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MAG_FILTER, filter);
                gl.uniform_1_i32(self.loc(gl, name).as_ref(), unit as i32);
            }
            let (black, gain, cgain) = if f.full_range {
                (0.0, 1.0, 1.0)
            } else {
                (16.0 / 255.0, 255.0 / 219.0, 255.0 / 224.0)
            };
            let m = match f.matrix {
                Matrix::Bt601 => [1.402, 0.344_136, 0.714_136, 1.772],
                Matrix::Bt709 => [1.5748, 0.187_324, 0.468_124, 1.8556],
                Matrix::Bt2020 => [1.4746, 0.164_553, 0.571_353, 1.8814],
            };
            let t = match f.transfer {
                Transfer::Sdr => 0,
                Transfer::Pq => 1,
                Transfer::Hlg => 2,
            };
            gl.uniform_2_f32(self.loc(gl, "scale").as_ref(), black, gain);
            gl.uniform_1_f32(self.loc(gl, "cgain").as_ref(), cgain);
            gl.uniform_4_f32(self.loc(gl, "matrix").as_ref(), m[0], m[1], m[2], m[3]);
            gl.uniform_1_i32(self.loc(gl, "transfer").as_ref(), t);
            gl.uniform_1_i32(
                self.loc(gl, "wide").as_ref(),
                (f.matrix == Matrix::Bt2020) as i32,
            );
            gl.uniform_1_i32(self.loc(gl, "turns").as_ref(), turns as i32);
            gl.uniform_4_f32(
                self.loc(gl, "area").as_ref(),
                area[0],
                area[1],
                area[2],
                area[3],
            );
            gl.disable(glow::BLEND);
            gl.bind_vertex_array(Some(self.vao));
            gl.draw_arrays(glow::TRIANGLE_STRIP, 0, 4);
            gl.bind_vertex_array(None);
            gl.enable(glow::BLEND);
            gl.use_program(None);
        }
    }

    unsafe fn loc(&self, gl: &glow::Context, name: &str) -> Option<glow::UniformLocation> {
        // SAFETY: the program is linked.
        unsafe { gl.get_uniform_location(self.program, name) }
    }
}

impl Renderer {
    /// Paints `frame` so that the whole picture lies at `place` (left, top, width,
    /// height relative to `rect`); parts outside of `rect` are cut off.
    pub fn paint(
        &self,
        painter: &egui::Painter,
        rect: egui::Rect,
        frame: Arc<Frame>,
        extra_turns: u8,
        place: pc_core::view::Area,
    ) {
        let me = self.gl.clone();
        let (w, h) = (rect.width(), rect.height());
        let area = [
            place.0 / w * 2.0 - 1.0,
            1.0 - (place.1 + place.3) / h * 2.0,
            place.2 / w * 2.0,
            place.3 / h * 2.0,
        ];
        let turns = (frame.format.turns + extra_turns) % 4;
        // very large pixels are shown as squares, so details are not blurred
        let across = if turns % 2 == 1 {
            frame.format.height
        } else {
            frame.format.width
        };
        let sharp = place.2 / across as f32 >= 6.0;
        let cb = egui_glow::CallbackFn::new(move |_, p| {
            let gl = p.gl();
            let mut g = me.lock().unwrap_or_else(|e| e.into_inner());
            // SAFETY: egui calls this with its GL context current.
            unsafe {
                if g.is_none() {
                    match Gl::new(gl) {
                        Ok(n) => *g = Some(n),
                        Err(e) => return eprintln!("video shader: {e}"),
                    }
                }
                if let Some(g) = g.as_mut() {
                    gl.active_texture(glow::TEXTURE0);
                    if !std::ptr::eq(g.shown, &*frame) {
                        g.upload(gl, &frame);
                    }
                    g.draw(gl, &frame.format, turns, area, sharp);
                }
            }
        });
        painter.add(egui::PaintCallback {
            rect,
            callback: Arc::new(cb),
        });
    }
}
