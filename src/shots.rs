//! Draws the app to a picture without a window, so the look of a screen can be checked.
//! A plain software renderer: slow, and only as exact as it needs to be for that.

use eframe::egui::{self, epaint::Primitive, Color32, ImageData, Pos2, Rect, TextureId, Vec2};
use std::collections::HashMap;

struct Texture {
    size: [usize; 2],
    pixels: Vec<Color32>,
}

impl Texture {
    fn sample(&self, uv: Pos2) -> [f32; 4] {
        let x = (uv.x * self.size[0] as f32 - 0.5).clamp(0.0, self.size[0] as f32 - 1.0);
        let y = (uv.y * self.size[1] as f32 - 0.5).clamp(0.0, self.size[1] as f32 - 1.0);
        let (x0, y0) = (x as usize, y as usize);
        let (x1, y1) = ((x0 + 1).min(self.size[0] - 1), (y0 + 1).min(self.size[1] - 1));
        let (fx, fy) = (x - x0 as f32, y - y0 as f32);
        let at = |x: usize, y: usize| self.pixels[y * self.size[0] + x].to_array().map(|c| c as f32 / 255.0);
        let (a, b, c, d) = (at(x0, y0), at(x1, y0), at(x0, y1), at(x1, y1));
        std::array::from_fn(|k| (a[k] * (1.0 - fx) + b[k] * fx) * (1.0 - fy) + (c[k] * (1.0 - fx) + d[k] * fx) * fy)
    }
}

#[derive(Default)]
pub struct Renderer {
    textures: HashMap<TextureId, Texture>,
}

impl Renderer {
    /// Runs one frame and returns it as RGB bytes, `width * scale` pixels wide.
    pub fn frame(&mut self, ctx: &egui::Context, size: Vec2, scale: f32, time: f64, draw: impl FnMut(&egui::Context)) -> image::RgbImage {
        ctx.set_pixels_per_point(scale);
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)),
            time: Some(time),
            ..Default::default()
        };
        let out = ctx.run(input, draw);
        for (id, delta) in out.textures_delta.set {
            let (size, pixels): ([usize; 2], Vec<Color32>) = match &delta.image {
                ImageData::Color(c) => (c.size, c.pixels.clone()),
                ImageData::Font(f) => (f.size, f.srgba_pixels(None).collect()),
            };
            match delta.pos {
                None => {
                    self.textures.insert(id, Texture { size, pixels });
                }
                Some([px, py]) => {
                    let t = self.textures.get_mut(&id).expect("a patch for a texture that isn't there");
                    for y in 0..size[1] {
                        for x in 0..size[0] {
                            t.pixels[(py + y) * t.size[0] + px + x] = pixels[y * size[0] + x];
                        }
                    }
                }
            }
        }
        let (w, h) = ((size.x * scale) as usize, (size.y * scale) as usize);
        let mut canvas = vec![[0.0_f32; 3]; w * h];
        for prim in ctx.tessellate(out.shapes, scale) {
            let Primitive::Mesh(mesh) = prim.primitive else { continue };
            let Some(tex) = self.textures.get(&mesh.texture_id) else { continue };
            let clip = prim.clip_rect;
            let (cx0, cy0) = ((clip.min.x * scale).round().max(0.0) as i32, (clip.min.y * scale).round().max(0.0) as i32);
            let (cx1, cy1) = (((clip.max.x * scale).round() as i32).min(w as i32), ((clip.max.y * scale).round() as i32).min(h as i32));
            for tri in mesh.indices.chunks_exact(3) {
                let v = [0, 1, 2].map(|k| mesh.vertices[tri[k] as usize]);
                let p = v.map(|v| (v.pos.x * scale, v.pos.y * scale));
                let area = (p[1].0 - p[0].0) * (p[2].1 - p[0].1) - (p[1].1 - p[0].1) * (p[2].0 - p[0].0);
                if area.abs() < 1e-6 {
                    continue;
                }
                let min_x = (p.iter().map(|p| p.0).fold(f32::MAX, f32::min).floor() as i32).max(cx0);
                let max_x = (p.iter().map(|p| p.0).fold(f32::MIN, f32::max).ceil() as i32).min(cx1);
                let min_y = (p.iter().map(|p| p.1).fold(f32::MAX, f32::min).floor() as i32).max(cy0);
                let max_y = (p.iter().map(|p| p.1).fold(f32::MIN, f32::max).ceil() as i32).min(cy1);
                let col = v.map(|v| v.color.to_array().map(|c| c as f32 / 255.0));
                for y in min_y..max_y {
                    for x in min_x..max_x {
                        let (sx, sy) = (x as f32 + 0.5, y as f32 + 0.5);
                        let edge = |a: (f32, f32), b: (f32, f32)| ((b.0 - a.0) * (sy - a.1) - (b.1 - a.1) * (sx - a.0)) / area;
                        let bary = [edge(p[1], p[2]), edge(p[2], p[0]), edge(p[0], p[1])];
                        if bary.iter().any(|b| *b < 0.0) {
                            continue;
                        }
                        let uv = Pos2::new(
                            bary[0] * v[0].uv.x + bary[1] * v[1].uv.x + bary[2] * v[2].uv.x,
                            bary[0] * v[0].uv.y + bary[1] * v[1].uv.y + bary[2] * v[2].uv.y,
                        );
                        let t = tex.sample(uv);
                        let src: [f32; 4] = std::array::from_fn(|k| (bary[0] * col[0][k] + bary[1] * col[1][k] + bary[2] * col[2][k]) * t[k]);
                        let dst = &mut canvas[y as usize * w + x as usize];
                        for k in 0..3 {
                            dst[k] = src[k] + dst[k] * (1.0 - src[3]);
                        }
                    }
                }
            }
        }
        image::RgbImage::from_fn(w as u32, h as u32, |x, y| {
            image::Rgb(canvas[y as usize * w + x as usize].map(|c| (c.clamp(0.0, 1.0) * 255.0) as u8))
        })
    }
}
