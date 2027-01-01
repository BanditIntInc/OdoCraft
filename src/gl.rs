//! Draws surfaces, lines and points with the graphics card.
use egui_glow::glow::{self, HasContext as _};
use glam::{Mat3, Mat4, Vec3};
use crate::scene::Picture;
use std::collections::HashMap;
use std::sync::Arc;

/// Everything of one item that goes to the graphics card.
#[derive(Default)]
pub struct Geo {
    /// position, normal, colour, selected, texture position, kind (0 no map, 1 map, 2 map and picture)
    pub tris: Vec<[f32; 13]>,
    /// Which picture each stretch of triangles uses: (picture, first corner, corners).
    pub runs: Vec<(Option<usize>, i32, i32)>,
    /// Pictures made for this item alone, by number.
    pub pics: Vec<(usize, Picture)>,
    /// The colours follow what the scene's pictures show.
    pub live: bool,
    /// start, end, colour, width
    pub lines: Vec<[f32; 10]>,
    /// position, colour, size
    pub points: Vec<[f32; 7]>,
}
impl Geo {
    pub fn line(&mut self, a: Vec3, b: Vec3, c: [f32; 3], w: f32) {
        self.lines.push([a.x, a.y, a.z, b.x, b.y, b.z, c[0], c[1], c[2], w]);
    }
    pub fn point(&mut self, p: Vec3, c: [f32; 3], s: f32) {
        self.points.push([p.x, p.y, p.z, c[0], c[1], c[2], s]);
    }
}

#[derive(Clone)]
pub struct Part {
    pub key: u64,
    pub version: u64,
    pub geo: Arc<Geo>,
    pub model: Mat4,
    pub surface: bool,
    pub lines: bool,
    /// Lines darken what is behind them as much as they are darker than the background.
    pub soft: bool,
}
pub struct Frame {
    pub parts: Vec<Part>,
    pub view: Mat4,
    pub proj: Mat4,
    /// Plain grey shading instead of material colours.
    pub plain: bool,
    /// One grey without any shading.
    pub solid: bool,
    pub back: [f32; 3],
    pub scale: f32,
    /// Number, a mark that changes with the contents, and the picture.
    pub images: Vec<(usize, u64, Picture)>,
    pub checker: bool,
}

struct Buffers {
    version: u64,
    vao: [glow::VertexArray; 3],
    vbo: [glow::Buffer; 3],
    count: [i32; 3],
    seen: u64,
}
pub struct Gpu {
    prog: [glow::Program; 3],
    buf: HashMap<u64, Buffers>,
    tex: HashMap<usize, (u64, glow::Texture)>,
    tick: u64,
}

const TRI_V: &str = "layout(location=0) in vec3 p; layout(location=1) in vec3 n; layout(location=2) in vec3 c; layout(location=3) in float s; layout(location=4) in vec3 t;
uniform mat4 mv; uniform mat4 pr; uniform mat3 nm; out vec3 N; out vec3 C; out float S; out vec3 P; out vec2 T; flat out float K;
void main(){ T=t.xy; K=t.z; vec4 q=mv*vec4(p,1.0); P=q.xyz; N=nm*n; C=c; S=s; gl_Position=pr*q; }";
const TRI_F: &str = "in vec3 N; in vec3 C; in float S; in vec3 P; in vec2 T; flat in float K; out vec4 o; uniform float plain; uniform float solid; uniform float ortho; uniform float checker; uniform sampler2D pic;
void main(){ vec3 v = ortho>0.5 ? vec3(0,0,1) : normalize(-P); vec3 n=normalize(N); float side=dot(n,v); bool back=!gl_FrontFacing; if(back) n=-n;
 vec3 c=C; vec3 px=texture(pic, vec2(T.x,1.0-T.y)).rgb; if(K>1.5) c=px; c=mix(c, vec3(0.62,0.63,0.65), plain);
 if(checker>0.5 && K>0.5){ vec2 q=floor(T*16.0); float a=mod(q.x+q.y,2.0); vec2 b=floor(T*2.0); c=mix(vec3(0.92),mix(vec3(0.25,0.35,0.55),vec3(0.55,0.3,0.25),mod(b.x+b.y,2.0)),a); } if(solid>0.5) c=vec3(0.6); c=mix(c, vec3(1.0,0.62,0.12), S*0.62);
 if(solid>0.5){ o=vec4(back? c*0.6 : c, 1.0); return; }
 float k=max(dot(n,normalize(vec3(-0.45,0.65,0.62))),0.0), f=max(dot(n,normalize(vec3(0.6,-0.15,0.55))),0.0);
 vec3 h=normalize(v+normalize(vec3(-0.45,0.65,0.62)));
 float sp=pow(max(dot(n,h),0.0),40.0)*0.10;
 vec3 r=c*(0.24+0.66*k+0.16*f)+sp; if(back) r*=vec3(0.45,0.45,0.52);
 o=vec4(r,1.0); }";
const LINE_V: &str = "layout(location=0) in vec3 a; layout(location=1) in vec3 b; layout(location=2) in vec3 c; layout(location=3) in float w;
uniform mat4 mv; uniform mat4 pr; uniform vec2 size; uniform float scale; out vec3 C;
void main(){ vec4 A=pr*mv*vec4(a,1.0), B=pr*mv*vec4(b,1.0); float e=1e-4;
 if(A.w<e && B.w<e){ gl_Position=vec4(2,2,2,1); return; }
 if(A.w<e) A=mix(A,B,(e-A.w)/(B.w-A.w)); else if(B.w<e) B=mix(B,A,(e-B.w)/(A.w-B.w));
 vec2 s=(B.xy/B.w-A.xy/A.w)*size; float l=length(s); vec2 d=l>1e-6? s/l : vec2(1,0); vec2 n=vec2(-d.y,d.x);
 int i=gl_VertexID; vec4 q=(i==0||i==1||i==3)?A:B; float y=(i==0||i==3||i==5)?-1.0:1.0; float x=(i==0||i==1||i==3)?-0.5:0.5;
 q.xy+=(n*y+d*x*0.6)*w*scale/size*q.w; q.z-=(0.00012+0.00004*w)*q.w; gl_Position=q; C=c; }";
const LINE_F: &str = "in vec3 C; out vec4 o; uniform float soft; void main(){ o = soft>0.0 ? vec4(0.0,0.0,0.0,clamp(1.0-C.r/soft,0.0,1.0)) : vec4(C,1.0); }";
const POINT_V: &str = "layout(location=0) in vec3 p; layout(location=1) in vec3 c; layout(location=2) in float w;
uniform mat4 mv; uniform mat4 pr; uniform vec2 size; uniform float scale; out vec3 C; out vec2 U;
void main(){ vec4 q=pr*mv*vec4(p,1.0); int i=gl_VertexID; vec2 k=vec2((i==0||i==1||i==3)?-1.0:1.0,(i==0||i==3||i==5)?-1.0:1.0);
 q.xy+=k*w*scale/size*q.w; q.z-=0.0004*q.w; gl_Position=q; C=c; U=k; }";
const POINT_F: &str = "in vec3 C; in vec2 U; out vec4 o; void main(){ if(dot(U,U)>1.0) discard; o=vec4(C,1.0); }";

impl Gpu {
    pub fn new(gl: &glow::Context) -> Result<Gpu, String> {
        // Same shader language as the rest of the window; desktop needs 3.30.
        let head = if gl.version().is_embedded { "#version 300 es\nprecision highp float;\n" } else { "#version 330 core\n" };
        let build = |v: &str, f: &str| -> Result<glow::Program, String> {
            unsafe {
                let p = gl.create_program()?;
                for (kind, src) in [(glow::VERTEX_SHADER, v), (glow::FRAGMENT_SHADER, f)] {
                    let s = gl.create_shader(kind)?;
                    gl.shader_source(s, &format!("{head}{src}"));
                    gl.compile_shader(s);
                    if !gl.get_shader_compile_status(s) {
                        return Err(gl.get_shader_info_log(s));
                    }
                    gl.attach_shader(p, s);
                    gl.delete_shader(s);
                }
                gl.link_program(p);
                if !gl.get_program_link_status(p) {
                    return Err(gl.get_program_info_log(p));
                }
                Ok(p)
            }
        };
        Ok(Gpu { prog: [build(TRI_V, TRI_F)?, build(LINE_V, LINE_F)?, build(POINT_V, POINT_F)?], buf: HashMap::new(), tex: HashMap::new(), tick: 0 })
    }

    unsafe fn upload(&mut self, gl: &glow::Context, p: &Part) -> Result<(), String> {
        unsafe {
            if !self.buf.contains_key(&p.key) {
                let mut vao = vec![];
                let mut vbo = vec![];
                for sizes in [&[3, 3, 3, 1, 3][..], &[3, 3, 3, 1], &[3, 3, 1]] {
                    let (a, b) = (gl.create_vertex_array()?, gl.create_buffer()?);
                    gl.bind_vertex_array(Some(a));
                    gl.bind_buffer(glow::ARRAY_BUFFER, Some(b));
                    let stride = sizes.iter().sum::<i32>() * 4;
                    let mut off = 0;
                    for (i, n) in sizes.iter().enumerate() {
                        gl.enable_vertex_attrib_array(i as u32);
                        gl.vertex_attrib_pointer_f32(i as u32, *n, glow::FLOAT, false, stride, off);
                        // Lines and points repeat one small quad per entry.
                        gl.vertex_attrib_divisor(i as u32, if vao.is_empty() { 0 } else { 1 });
                        off += n * 4;
                    }
                    vao.push(a);
                    vbo.push(b);
                }
                let b = Buffers {
                    version: u64::MAX,
                    vao: [vao[0], vao[1], vao[2]],
                    vbo: [vbo[0], vbo[1], vbo[2]],
                    count: [0; 3],
                    seen: 0,
                };
                self.buf.insert(p.key, b);
            }
            let b = self.buf.get_mut(&p.key).unwrap();
            b.seen = self.tick;
            if b.version != p.version {
                b.version = p.version;
                fn raw<T: Copy>(v: &[T]) -> &[u8] {
                    // Plain float arrays may always be viewed as bytes.
                    unsafe { std::slice::from_raw_parts(v.as_ptr().cast(), std::mem::size_of_val(v)) }
                }
                let g = &p.geo;
                for (i, d) in [raw(&g.tris), raw(&g.lines), raw(&g.points)].into_iter().enumerate() {
                    gl.bind_buffer(glow::ARRAY_BUFFER, Some(b.vbo[i]));
                    gl.buffer_data_u8_slice(glow::ARRAY_BUFFER, d, glow::DYNAMIC_DRAW);
                }
                b.count = [g.tris.len() as i32, g.lines.len() as i32, g.points.len() as i32];
            }
            Ok(())
        }
    }

    pub fn paint(&mut self, gl: &glow::Context, f: &Frame, px: (f32, f32)) {
        self.tick += 1;
        unsafe {
            for p in &f.parts {
                if self.upload(gl, p).is_err() {
                    return;
                }
            }
            gl.active_texture(glow::TEXTURE0);
            for (i, at, p) in &f.images {
                let (i, at) = (*i, *at);
                if self.tex.get(&i).is_some_and(|t| t.0 == at) || p.px.len() != (p.w * p.h * 4) as usize {
                    continue;
                }
                let t = match self.tex.get(&i) {
                    Some(t) => t.1,
                    None => match gl.create_texture() {
                        Ok(t) => t,
                        Err(_) => continue,
                    },
                };
                gl.bind_texture(glow::TEXTURE_2D, Some(t));
                gl.pixel_store_i32(glow::UNPACK_ALIGNMENT, 1);
                gl.tex_image_2d(glow::TEXTURE_2D, 0, glow::RGBA8 as i32, p.w as i32, p.h as i32, 0, glow::RGBA, glow::UNSIGNED_BYTE, glow::PixelUnpackData::Slice(Some(&p.px)));
                gl.generate_mipmap(glow::TEXTURE_2D);
                for (k, v) in [
                    (glow::TEXTURE_MIN_FILTER, glow::LINEAR_MIPMAP_LINEAR),
                    (glow::TEXTURE_MAG_FILTER, glow::LINEAR),
                    (glow::TEXTURE_WRAP_S, glow::REPEAT),
                    (glow::TEXTURE_WRAP_T, glow::REPEAT),
                ] {
                    gl.tex_parameter_i32(glow::TEXTURE_2D, k, v as i32);
                }
                self.tex.insert(i, (at, t));
            }
            gl.disable(glow::BLEND);
            gl.disable(glow::CULL_FACE);
            gl.enable(glow::DEPTH_TEST);
            gl.depth_mask(true);
            gl.depth_func(glow::LEQUAL);
            gl.clear_color(f.back[0], f.back[1], f.back[2], 1.0);
            gl.clear_depth_f32(1.0);
            gl.clear(glow::COLOR_BUFFER_BIT | glow::DEPTH_BUFFER_BIT);
            let ortho = f.proj.w_axis.w == 1.0;
            for (i, prog) in self.prog.iter().enumerate() {
                gl.use_program(Some(*prog));
                let at = |n: &str| gl.get_uniform_location(*prog, n);
                gl.uniform_matrix_4_f32_slice(at("pr").as_ref(), false, &f.proj.to_cols_array());
                gl.uniform_1_f32(at("plain").as_ref(), f.plain as u8 as f32);
                gl.uniform_1_f32(at("solid").as_ref(), f.solid as u8 as f32);
                gl.uniform_1_f32(at("checker").as_ref(), f.checker as u8 as f32);
                gl.uniform_1_i32(at("pic").as_ref(), 0);
                gl.uniform_1_f32(at("ortho").as_ref(), ortho as u8 as f32);
                gl.uniform_2_f32(at("size").as_ref(), px.0, px.1);
                gl.uniform_1_f32(at("scale").as_ref(), f.scale);
                for p in &f.parts {
                    if !(if i == 0 { p.surface } else { p.lines }) {
                        continue;
                    }
                    let b = &self.buf[&p.key];
                    if b.count[i] == 0 {
                        continue;
                    }
                    let mv = f.view * p.model;
                    gl.uniform_matrix_4_f32_slice(at("mv").as_ref(), false, &mv.to_cols_array());
                    if i == 0 {
                        let m = Mat3::from_mat4(mv);
                        gl.uniform_matrix_3_f32_slice(at("nm").as_ref(), false, &m.inverse().transpose().to_cols_array());
                        gl.front_face(if m.determinant() < 0.0 { glow::CW } else { glow::CCW });
                    }
                    gl.bind_vertex_array(Some(b.vao[i]));
                    if i == 0 {
                        for (t, a, n) in &p.geo.runs {
                            gl.bind_texture(glow::TEXTURE_2D, t.and_then(|t| self.tex.get(&t)).map(|t| t.1));
                            gl.draw_arrays(glow::TRIANGLES, *a, *n);
                        }
                    } else {
                        gl.uniform_1_f32(at("soft").as_ref(), if p.soft { f.back[0] } else { 0.0 });
                        if p.soft {
                            gl.enable(glow::BLEND);
                            gl.blend_func_separate(glow::SRC_ALPHA, glow::ONE_MINUS_SRC_ALPHA, glow::ZERO, glow::ONE);
                        }
                        gl.draw_arrays_instanced(glow::TRIANGLES, 0, 6, b.count[i]);
                        if p.soft {
                            gl.disable(glow::BLEND);
                        }
                    }
                }
            }
            gl.front_face(glow::CCW);
            gl.disable(glow::DEPTH_TEST);
            gl.bind_vertex_array(None);
            gl.bind_texture(glow::TEXTURE_2D, None);
            gl.use_program(None);
            // Items that have not been drawn for a while are gone.
            let old: Vec<u64> = self.buf.iter().filter(|(_, b)| b.seen + 600 < self.tick).map(|(k, _)| *k).collect();
            for k in old {
                if let Some(b) = self.buf.remove(&k) {
                    b.vao.iter().for_each(|v| gl.delete_vertex_array(*v));
                    b.vbo.iter().for_each(|v| gl.delete_buffer(*v));
                }
            }
        }
    }
}
