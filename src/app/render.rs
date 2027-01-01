//! 3D-Zeichnung mit OpenGL und die Kamera.

use eframe::glow::{self, HasContext};
use glam::{Mat4, Vec3, Vec4};

#[derive(Clone)]
pub struct Camera {
    pub target: Vec3,
    pub yaw: f32,
    pub pitch: f32,
    pub distance: f32,
}

impl Default for Camera {
    fn default() -> Self {
        Self { target: Vec3::new(0.0, 0.8, 0.0), yaw: 0.6, pitch: 0.25, distance: 4.0 }
    }
}

impl Camera {
    fn back(&self) -> Vec3 {
        let (sy, cy) = self.yaw.sin_cos();
        let (sp, cp) = self.pitch.sin_cos();
        Vec3::new(sy * cp, sp, cy * cp)
    }

    pub fn eye(&self) -> Vec3 {
        self.target + self.back() * self.distance
    }

    pub fn matrix(&self, aspect: f32) -> Mat4 {
        let near = (self.distance * 0.01).max(1e-4);
        Mat4::perspective_rh_gl(45f32.to_radians(), aspect.max(0.01), near, self.distance * 60.0 + 50.0)
            * Mat4::look_at_rh(self.eye(), self.target, Vec3::Y)
    }

    pub fn orbit(&mut self, dx: f32, dy: f32) {
        self.yaw -= dx * 0.008;
        self.pitch = (self.pitch + dy * 0.008).clamp(-1.54, 1.54);
    }

    /// Verschiebt so, dass der Punkt unter der Maus mitwandert.
    pub fn pan(&mut self, dx: f32, dy: f32, height: f32) {
        let back = self.back();
        let right = Vec3::Y.cross(back).normalize_or(Vec3::X);
        let up = back.cross(right);
        let unit = 2.0 * self.distance * 22.5f32.to_radians().tan() / height.max(1.0);
        self.target += (up * dy - right * dx) * unit;
    }

    pub fn zoom(&mut self, amount: f32) {
        self.distance = (self.distance * (-amount).exp()).clamp(1e-3, 1e5);
    }

    pub fn fit(&mut self, lo: Vec3, hi: Vec3) {
        if !(hi - lo).is_finite() || lo.x > hi.x {
            return;
        }
        self.target = (lo + hi) * 0.5;
        self.distance = ((hi - lo).length() * 1.35).clamp(0.01, 1e4);
    }
}

pub struct Batch {
    pub texture: Option<u64>,
    pub first: usize,
    pub count: usize,
    pub tint: [f32; 4],
}

/// Alles, was in einem Bild gezeichnet wird.
#[derive(Default)]
pub struct Frame {
    pub matrix: Mat4,
    pub eye: Vec3,
    /// Position 3, Normale 3, Texturkoordinate 2.
    pub vertices: Vec<f32>,
    pub indices: Vec<u32>,
    pub batches: Vec<Batch>,
    pub wire: bool,
    pub solid: bool,
    /// Position 3, Farbe 4 – mit Tiefenprüfung (Boden).
    pub grid: Vec<f32>,
    /// Wie `grid`, aber immer sichtbar (Skelett).
    pub overlay: Vec<f32>,
}

impl Frame {
    pub fn line(list: &mut Vec<f32>, a: Vec3, b: Vec3, color: [f32; 4]) {
        for p in [a, b] {
            list.extend(p.to_array());
            list.extend(color);
        }
    }
}

pub struct Renderer {
    mesh: glow::Program,
    line: glow::Program,
    mesh_array: glow::VertexArray,
    line_array: glow::VertexArray,
    vertices: glow::Buffer,
    indices: glow::Buffer,
    lines: glow::Buffer,
    textures: std::collections::HashMap<u64, glow::Texture>,
    /// Neu hinzugekommene Bilder: Nummer, Breite, Höhe, RGBA.
    pub uploads: Vec<(u64, usize, usize, Vec<u8>)>,
}

const MESH_VERTEX: &str = "
layout(location=0) in vec3 a_pos; layout(location=1) in vec3 a_normal; layout(location=2) in vec2 a_uv;
uniform mat4 u_matrix; out vec3 v_pos; out vec3 v_normal; out vec2 v_uv;
void main() { v_pos = a_pos; v_normal = a_normal; v_uv = a_uv; gl_Position = u_matrix * vec4(a_pos, 1.0); }";
const MESH_FRAGMENT: &str = "
in vec3 v_pos; in vec3 v_normal; in vec2 v_uv; out vec4 color;
uniform vec4 u_tint; uniform vec3 u_eye; uniform bool u_textured; uniform bool u_flat; uniform sampler2D u_image;
void main() {
  if (u_flat) { color = u_tint; return; }
  vec3 base = u_textured ? texture(u_image, v_uv).rgb : vec3(0.78, 0.79, 0.81);
  vec3 to_eye = normalize(u_eye - v_pos);
  vec3 n = length(v_normal) > 0.1 ? normalize(v_normal) : normalize(cross(dFdx(v_pos), dFdy(v_pos)));
  if (dot(n, to_eye) < 0.0) n = -n;
  vec3 key = normalize(to_eye + vec3(0.35, 0.75, 0.1));
  float sky = 0.5 + 0.5 * n.y;
  float light = 0.30 + 0.16 * sky + 0.62 * max(dot(n, key), 0.0);
  float shine = pow(max(dot(n, normalize(key + to_eye)), 0.0), 28.0) * 0.10;
  color = vec4(mix(base * light + shine, u_tint.rgb, u_tint.a), 1.0);
}";
const LINE_VERTEX: &str = "
layout(location=0) in vec3 a_pos; layout(location=1) in vec4 a_color; uniform mat4 u_matrix; out vec4 v_color;
void main() { v_color = a_color; gl_Position = u_matrix * vec4(a_pos, 1.0); }";
const LINE_FRAGMENT: &str = "in vec4 v_color; out vec4 color; void main() { color = v_color; }";

fn bytes<T>(v: &[T]) -> &[u8] {
    // Nur für f32 und u32 benutzt: beide ohne Lücken und ungültige Werte.
    unsafe { std::slice::from_raw_parts(v.as_ptr().cast(), std::mem::size_of_val(v)) }
}

impl Renderer {
    pub fn new(gl: &glow::Context) -> Result<Self, String> {
        unsafe {
            let es = gl.get_parameter_string(glow::SHADING_LANGUAGE_VERSION).contains("ES");
            let head = if es { "#version 300 es\nprecision highp float;\n" } else { "#version 330 core\n" };
            let build = |parts: [(u32, &str); 2]| -> Result<glow::Program, String> {
                let program = gl.create_program()?;
                for (kind, text) in parts {
                    let shader = gl.create_shader(kind)?;
                    gl.shader_source(shader, &format!("{head}{text}"));
                    gl.compile_shader(shader);
                    if !gl.get_shader_compile_status(shader) {
                        return Err(gl.get_shader_info_log(shader));
                    }
                    gl.attach_shader(program, shader);
                }
                gl.link_program(program);
                if gl.get_program_link_status(program) { Ok(program) } else { Err(gl.get_program_info_log(program)) }
            };
            let mesh = build([(glow::VERTEX_SHADER, MESH_VERTEX), (glow::FRAGMENT_SHADER, MESH_FRAGMENT)])?;
            let line = build([(glow::VERTEX_SHADER, LINE_VERTEX), (glow::FRAGMENT_SHADER, LINE_FRAGMENT)])?;
            let (vertices, indices, lines) = (gl.create_buffer()?, gl.create_buffer()?, gl.create_buffer()?);
            let layout = |buffer, parts: &[i32]| -> Result<glow::VertexArray, String> {
                let array = gl.create_vertex_array()?;
                gl.bind_vertex_array(Some(array));
                gl.bind_buffer(glow::ARRAY_BUFFER, Some(buffer));
                let stride = parts.iter().sum::<i32>() * 4;
                let mut at = 0;
                for (i, n) in parts.iter().enumerate() {
                    gl.enable_vertex_attrib_array(i as u32);
                    gl.vertex_attrib_pointer_f32(i as u32, *n, glow::FLOAT, false, stride, at);
                    at += n * 4;
                }
                Ok(array)
            };
            let mesh_array = layout(vertices, &[3, 3, 2])?;
            gl.bind_buffer(glow::ELEMENT_ARRAY_BUFFER, Some(indices));
            let line_array = layout(lines, &[3, 4])?;
            gl.bind_vertex_array(None);
            Ok(Self { mesh, line, mesh_array, line_array, vertices, indices, lines, textures: Default::default(), uploads: Vec::new() })
        }
    }

    fn upload(&mut self, gl: &glow::Context) {
        for (id, w, h, rgba) in std::mem::take(&mut self.uploads) {
            unsafe {
                let Ok(t) = gl.create_texture() else { continue };
                gl.bind_texture(glow::TEXTURE_2D, Some(t));
                let data = glow::PixelUnpackData::Slice(Some(&rgba));
                let (format, kind) = (glow::RGBA, glow::UNSIGNED_BYTE);
                gl.tex_image_2d(glow::TEXTURE_2D, 0, glow::RGBA8 as i32, w as i32, h as i32, 0, format, kind, data);
                gl.generate_mipmap(glow::TEXTURE_2D);
                gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MIN_FILTER, glow::LINEAR_MIPMAP_LINEAR as i32);
                gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MAG_FILTER, glow::LINEAR as i32);
                self.textures.insert(id, t);
            }
        }
    }

    pub fn paint(&mut self, gl: &glow::Context, frame: &Frame) {
        self.upload(gl);
        let matrix = frame.matrix.to_cols_array();
        unsafe {
            gl.enable(glow::DEPTH_TEST);
            gl.depth_func(glow::LEQUAL);
            gl.depth_mask(true);
            gl.clear_depth_f32(1.0);
            gl.clear(glow::DEPTH_BUFFER_BIT);
            gl.disable(glow::CULL_FACE);
            gl.enable(glow::BLEND);
            // Alpha getrennt mischen, sonst wird das Fenster an halbdurchsichtigen Stellen durchsichtig.
            gl.blend_func_separate(glow::SRC_ALPHA, glow::ONE_MINUS_SRC_ALPHA, glow::ONE, glow::ONE_MINUS_SRC_ALPHA);

            self.lines(gl, &frame.grid, &matrix);

            if !frame.indices.is_empty() {
                gl.use_program(Some(self.mesh));
                let at = |n: &str| gl.get_uniform_location(self.mesh, n);
                gl.uniform_matrix_4_f32_slice(at("u_matrix").as_ref(), false, &matrix);
                gl.uniform_3_f32(at("u_eye").as_ref(), frame.eye.x, frame.eye.y, frame.eye.z);
                gl.uniform_1_i32(at("u_image").as_ref(), 0);
                gl.active_texture(glow::TEXTURE0);
                gl.bind_vertex_array(Some(self.mesh_array));
                gl.bind_buffer(glow::ARRAY_BUFFER, Some(self.vertices));
                gl.buffer_data_u8_slice(glow::ARRAY_BUFFER, bytes(&frame.vertices), glow::STREAM_DRAW);
                gl.bind_buffer(glow::ELEMENT_ARRAY_BUFFER, Some(self.indices));
                if frame.solid {
                    gl.buffer_data_u8_slice(glow::ELEMENT_ARRAY_BUFFER, bytes(&frame.indices), glow::STREAM_DRAW);
                    gl.uniform_1_i32(at("u_flat").as_ref(), 0);
                    gl.enable(glow::POLYGON_OFFSET_FILL);
                    gl.polygon_offset(1.0, 1.0);
                    for b in &frame.batches {
                        let image = b.texture.and_then(|t| self.textures.get(&t).copied());
                        gl.bind_texture(glow::TEXTURE_2D, image);
                        gl.uniform_1_i32(at("u_textured").as_ref(), image.is_some() as i32);
                        gl.uniform_4_f32_slice(at("u_tint").as_ref(), &b.tint);
                        let (count, first) = (b.count as i32, b.first as i32 * 4);
                        gl.draw_elements(glow::TRIANGLES, count, glow::UNSIGNED_INT, first);
                    }
                    gl.disable(glow::POLYGON_OFFSET_FILL);
                }
                if frame.wire {
                    let edges: Vec<u32> =
                        frame.indices.chunks_exact(3).flat_map(|t| [t[0], t[1], t[1], t[2], t[2], t[0]]).collect();
                    gl.buffer_data_u8_slice(glow::ELEMENT_ARRAY_BUFFER, bytes(&edges), glow::STREAM_DRAW);
                    gl.uniform_1_i32(at("u_flat").as_ref(), 1);
                    let c = if frame.solid { [0.0, 0.0, 0.0, 0.35] } else { [0.85, 0.88, 0.95, 0.55] };
                    gl.uniform_4_f32_slice(at("u_tint").as_ref(), &c);
                    gl.draw_elements(glow::LINES, edges.len() as i32, glow::UNSIGNED_INT, 0);
                }
            }

            gl.disable(glow::DEPTH_TEST);
            self.lines(gl, &frame.overlay, &matrix);
            gl.bind_vertex_array(None);
            gl.use_program(None);
        }
    }

    unsafe fn lines(&self, gl: &glow::Context, list: &[f32], matrix: &[f32; 16]) {
        if list.is_empty() {
            return;
        }
        unsafe {
            gl.use_program(Some(self.line));
            gl.uniform_matrix_4_f32_slice(gl.get_uniform_location(self.line, "u_matrix").as_ref(), false, matrix);
            gl.bind_vertex_array(Some(self.line_array));
            gl.bind_buffer(glow::ARRAY_BUFFER, Some(self.lines));
            gl.buffer_data_u8_slice(glow::ARRAY_BUFFER, bytes(list), glow::STREAM_DRAW);
            gl.draw_arrays(glow::LINES, 0, (list.len() / 7) as i32);
        }
    }
}

/// Bildschirmposition (0…1, y nach unten) eines Punktes; `None` hinter der Kamera.
pub fn project(matrix: Mat4, p: Vec3) -> Option<(f32, f32)> {
    let v: Vec4 = matrix * p.extend(1.0);
    (v.w > 1e-6).then(|| (v.x / v.w * 0.5 + 0.5, 0.5 - v.y / v.w * 0.5))
}

/// Bodengitter, dessen Maschenweite zur Entfernung passt.
pub fn grid(frame: &mut Frame, camera: &Camera) {
    let step = 10f32.powf((camera.distance * 0.35).log10().floor());
    let reach = 40;
    let snap = |v: f32| (v / (step * 10.0)).round() * step * 10.0;
    let (cx, cz) = (snap(camera.target.x), snap(camera.target.z));
    let span = reach as f32 * step;
    for i in -reach..=reach {
        let o = i as f32 * step;
        let strong = i % 10 == 0;
        let edge = 1.0 - (i as f32 / reach as f32).abs();
        let c = [0.0, 0.0, 0.0, if strong { 0.75 } else { 0.32 } * edge.sqrt()];
        // Zur Mitte hin geteilt, damit die Linien nach außen verblassen.
        for (a, b) in [(-span, 0.0), (0.0, span)] {
            let fade = |v: f32| [c[0], c[1], c[2], if v == 0.0 { c[3] } else { 0.0 }];
            for (p, k) in [
                (Vec3::new(cx + o, 0.0, cz + a), a),
                (Vec3::new(cx + o, 0.0, cz + b), b),
                (Vec3::new(cx + a, 0.0, cz + o), a),
                (Vec3::new(cx + b, 0.0, cz + o), b),
            ] {
                frame.grid.extend(p.to_array());
                frame.grid.extend(fade(k));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn target_is_in_the_middle() {
        let mut c = Camera::default();
        c.fit(Vec3::ZERO, Vec3::ONE);
        let (x, y) = project(c.matrix(1.6), Vec3::splat(0.5)).unwrap();
        assert!((x - 0.5).abs() < 1e-4 && (y - 0.5).abs() < 1e-4);
        // Nach oben ziehen schiebt das Bild nach oben.
        c.pan(0.0, -100.0, 800.0);
        assert!(project(c.matrix(1.6), Vec3::splat(0.5)).unwrap().1 < 0.5);
    }
}
