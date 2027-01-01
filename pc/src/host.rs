//! Runs the interface on the CPU (winit + softbuffer), so no graphics driver is loaded.
use std::{collections::HashMap, num::NonZeroU32, rc::Rc, time::Instant};
use winit::application::ApplicationHandler;
use winit::event::{StartCause, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop, EventLoopProxy};
use winit::window::{Icon, Window, WindowId};

pub trait App {
    fn update(&mut self, ctx: &egui::Context);
}

/// Shared with egui where possible, so a page picture is not stored twice.
type Texture = std::sync::Arc<egui::ColorImage>;

struct Screen {
    window: Rc<Window>,
    surface: softbuffer::Surface<Rc<Window>, Rc<Window>>,
    input: egui_winit::State,
}

struct Host<A> {
    title: String,
    app: A,
    ctx: egui::Context,
    screen: Option<Screen>,
    textures: HashMap<egui::TextureId, Texture>,
    wake: Option<Instant>,
}

pub fn run(title: &str, app: impl App) -> Result<(), Box<dyn std::error::Error>> {
    let events = EventLoop::<()>::with_user_event().build()?;
    let ctx = egui::Context::default();
    crate::theme(&ctx);
    // Background work asks for a repaint from another thread.
    let proxy: EventLoopProxy<()> = events.create_proxy();
    ctx.set_request_repaint_callback(move |_| {
        let _ = proxy.send_event(());
    });
    let mut host = Host { title: title.into(), app, ctx, screen: None, textures: HashMap::new(), wake: None };
    events.run_app(&mut host)?;
    Ok(())
}

impl<A: App> Host<A> {
    fn redraw(&self) {
        if let Some(s) = &self.screen {
            s.window.request_redraw();
        }
    }

    fn paint(&mut self, flow: &ActiveEventLoop) {
        let Some(screen) = &mut self.screen else { return };
        let size = screen.window.inner_size();
        let (Some(w), Some(h)) = (NonZeroU32::new(size.width), NonZeroU32::new(size.height)) else { return };
        let input = screen.input.take_egui_input(&screen.window);
        let app = &mut self.app;
        let output = self.ctx.run(input, |ctx| app.update(ctx));
        screen.input.handle_platform_output(&screen.window, output.platform_output);
        for (id, delta) in output.textures_delta.set {
            let image = match delta.image {
                egui::ImageData::Color(image) => image,
                egui::ImageData::Font(font) => std::sync::Arc::new(egui::ColorImage { size: font.size, pixels: font.srgba_pixels(None).collect() }),
            };
            match delta.pos {
                None => {
                    self.textures.insert(id, image);
                }
                Some([x, y]) => {
                    if let Some(t) = self.textures.get_mut(&id) {
                        let t = std::sync::Arc::make_mut(t);
                        for (row, line) in image.pixels.chunks(image.size[0]).enumerate() {
                            let at = (y + row) * t.size[0] + x;
                            t.pixels[at..at + line.len()].copy_from_slice(line);
                        }
                    }
                }
            }
        }
        if screen.surface.resize(w, h).is_ok() {
            if let Ok(mut buffer) = screen.surface.buffer_mut() {
                buffer.fill(0x17181d);
                let scale = output.pixels_per_point;
                let meshes = self.ctx.tessellate(output.shapes, scale);
                // Horizontal strips are drawn in parallel, one per core.
                let cores = std::thread::available_parallelism().map_or(1, |n| n.get()).min(6);
                let rows = (size.height as usize).div_ceil(cores);
                let (textures, width) = (&self.textures, size.width as usize);
                std::thread::scope(|scope| {
                    for (n, strip) in buffer.chunks_mut(rows * width).enumerate() {
                        let meshes = &meshes;
                        scope.spawn(move || draw_strip(strip, width as i32, (n * rows) as i32, scale, meshes, textures));
                    }
                });
                let _ = buffer.present();
            }
        }
        for id in output.textures_delta.free {
            self.textures.remove(&id);
        }
        for view in output.viewport_output.values() {
            if view.commands.iter().any(|c| matches!(c, egui::ViewportCommand::Close)) {
                flow.exit();
            }
            // Zero means "again now"; a huge delay means "only on the next event".
            if view.repaint_delay.is_zero() {
                screen.window.request_redraw();
            } else {
                self.wake = Instant::now().checked_add(view.repaint_delay);
            }
        }
    }
}

fn draw_strip(out: &mut [u32], width: i32, top: i32, scale: f32, meshes: &[egui::ClippedPrimitive],
    textures: &HashMap<egui::TextureId, Texture>) {
    let height = out.len() as i32 / width;
    for clipped in meshes {
        let egui::epaint::Primitive::Mesh(mesh) = &clipped.primitive else { continue };
        let Some(texture) = textures.get(&mesh.texture_id) else { continue };
        let r = clipped.clip_rect;
        let clip = [(r.min.x * scale).max(0.0) as i32, ((r.min.y * scale) as i32 - top).max(0),
            (r.max.x * scale).min(width as f32) as i32, ((r.max.y * scale) as i32 - top).min(height)];
        if clip[1] >= clip[3] {
            continue;
        }
        let vertex = |i: u32| {
            let mut v = mesh.vertices[i as usize];
            v.pos.y -= top as f32 / scale;
            v
        };
        let mut i = 0;
        while i + 3 <= mesh.indices.len() {
            let t = &mesh.indices[i..];
            // Glyphs and pictures are upright rectangles, which can be copied much faster.
            if t.len() >= 6 && t[3] == t[2] && t[4] == t[1] && rectangle(out, width, clip, scale, [t[0], t[1], t[2], t[5]].map(vertex), texture) {
                i += 6;
                continue;
            }
            triangle(out, width, clip, scale, [t[0], t[1], t[2]].map(vertex), texture);
            i += 3;
        }
    }
}

fn blend(pixel: &mut u32, src: [u32; 4]) {
    if src[3] >= 255 {
        *pixel = src[0] << 16 | src[1] << 8 | src[2];
    } else if src != [0; 4] {
        let keep = 255 - src[3];
        let mix = |s: u32, shift: u32| (s + ((*pixel >> shift) & 255) * keep / 255).min(255) << shift;
        *pixel = mix(src[0], 16) | mix(src[1], 8) | mix(src[2], 0);
    }
}

/// Corners: left top, right top, left bottom, right bottom. False if they are not such a rectangle.
fn rectangle(out: &mut [u32], width: i32, clip: [i32; 4], scale: f32, v: [egui::epaint::Vertex; 4], texture: &Texture) -> bool {
    let [a, b, c, d] = v;
    let upright = a.pos.y == b.pos.y && c.pos.y == d.pos.y && a.pos.x == c.pos.x && b.pos.x == d.pos.x
        && a.uv.y == b.uv.y && c.uv.y == d.uv.y && a.uv.x == c.uv.x && b.uv.x == d.uv.x;
    if !upright || a.color != b.color || a.color != c.color || a.color != d.color {
        return false;
    }
    let (x0, y0, x1, y1) = (a.pos.x * scale, a.pos.y * scale, d.pos.x * scale, d.pos.y * scale);
    if x1 <= x0 || y1 <= y0 {
        return false;
    }
    let [tw, th] = texture.size;
    // Texture position in 1/256 of a texel.
    let du = (d.uv.x - a.uv.x) * tw as f32 / (x1 - x0);
    let dv = (d.uv.y - a.uv.y) * th as f32 / (y1 - y0);
    let start = |uv: f32, size: usize, at: f32, step: f32| (((uv * size as f32 + at * step - 0.5) * 256.0).round() as i64, (step * 256.0).round() as i64);
    let (xs, xe) = (((x0 - 0.5).ceil() as i32).max(clip[0]), ((x1 - 0.5).ceil() as i32).min(clip[2]));
    let (ys, ye) = (((y0 - 0.5).ceil() as i32).max(clip[1]), ((y1 - 0.5).ceil() as i32).min(clip[3]));
    let (u, ustep) = start(a.uv.x, tw, xs as f32 + 0.5 - x0, du);
    let (mut t, tstep) = start(a.uv.y, th, ys as f32 + 0.5 - y0, dv);
    let color = a.color.to_array().map(u32::from);
    for y in ys..ye {
        let row = (t.max(0) >> 8) as usize;
        let (r0, r1, fy) = (row.min(th - 1) * tw, (row + 1).min(th - 1) * tw, (t.max(0) & 255) as u32);
        let mut p = u;
        for x in xs..xe {
            let column = (p.max(0) >> 8) as usize;
            let (c0, c1, fx) = (column.min(tw - 1), (column + 1).min(tw - 1), (p.max(0) & 255) as u32);
            let mut s = if fx == 0 && fy == 0 {
                texture.pixels[r0 + c0].to_array().map(u32::from)
            } else {
                let q = [r0 + c0, r0 + c1, r1 + c0, r1 + c1].map(|i| texture.pixels[i].to_array().map(u32::from));
                [0, 1, 2, 3].map(|i| ((q[0][i] * (256 - fx) + q[1][i] * fx) * (256 - fy) + (q[2][i] * (256 - fx) + q[3][i] * fx) * fy) >> 16)
            };
            if color != [255; 4] {
                s = [0, 1, 2, 3].map(|i| s[i] * color[i] / 255);
            }
            blend(&mut out[(y * width + x) as usize], s);
            p += ustep;
        }
        t += tstep;
    }
    true
}

/// Fill one triangle, blending premultiplied colour times texture.
fn triangle(out: &mut [u32], width: i32, clip: [i32; 4], scale: f32, mut v: [egui::epaint::Vertex; 3], texture: &Texture) {
    let p = |v: &egui::epaint::Vertex| (v.pos.x * scale, v.pos.y * scale);
    let edge = |a: (f32, f32), b: (f32, f32), c: (f32, f32)| (b.0 - a.0) * (c.1 - a.1) - (b.1 - a.1) * (c.0 - a.0);
    let mut area = edge(p(&v[0]), p(&v[1]), p(&v[2]));
    if area == 0.0 {
        return;
    }
    if area < 0.0 {
        v.swap(1, 2);
        area = -area;
    }
    let q = [p(&v[0]), p(&v[1]), p(&v[2])];
    let low = |i: usize| q.iter().map(|p| if i == 0 { p.0 } else { p.1 }).fold(f32::MAX, f32::min).floor() as i32;
    let high = |i: usize| q.iter().map(|p| if i == 0 { p.0 } else { p.1 }).fold(f32::MIN, f32::max).ceil() as i32;
    // Pixels exactly on a shared edge belong to only one of the two triangles.
    let owns = [(1, 2), (2, 0), (0, 1)].map(|(a, b): (usize, usize)| {
        let (dx, dy) = (q[b].0 - q[a].0, q[b].1 - q[a].1);
        dy < 0.0 || (dy == 0.0 && dx > 0.0)
    });
    let [tw, th] = texture.size;
    let texel = |u: f32, t: f32| -> [f32; 4] {
        let (x, y) = ((u * tw as f32 - 0.5).max(0.0), (t * th as f32 - 0.5).max(0.0));
        let (x0, y0) = ((x as usize).min(tw - 1), (y as usize).min(th - 1));
        let (x1, y1) = ((x0 + 1).min(tw - 1), (y0 + 1).min(th - 1));
        let (fx, fy) = (x - x0 as f32, y - y0 as f32);
        let at = |x: usize, y: usize| texture.pixels[y * tw + x].to_array().map(f32::from);
        if (fx < 0.01 || fx > 0.99) && (fy < 0.01 || fy > 0.99) {
            return at(if fx > 0.5 { x1 } else { x0 }, if fy > 0.5 { y1 } else { y0 });
        }
        let (a, b, c, d) = (at(x0, y0), at(x1, y0), at(x0, y1), at(x1, y1));
        [0, 1, 2, 3].map(|i| (a[i] * (1.0 - fx) + b[i] * fx) * (1.0 - fy) + (c[i] * (1.0 - fx) + d[i] * fx) * fy)
    };
    let colors = v.map(|v| v.color.to_array().map(f32::from));
    let mix = |texel: [f32; 4], color: [f32; 4]| [0, 1, 2, 3].map(|i| (texel[i] * color[i] / 255.0) as u32);
    let flat = (v[0].uv == v[1].uv && v[1].uv == v[2].uv && v[0].color == v[1].color && v[1].color == v[2].color)
        .then(|| mix(texel(v[0].uv.x, v[0].uv.y), colors[0]));
    for y in low(1).max(clip[1])..high(1).min(clip[3]) {
        // The part of this line inside all three edges, so empty space is never visited.
        let (mut from, mut to) = (low(0).max(clip[0]), high(0).min(clip[2]));
        let cy = y as f32 + 0.5;
        for (i, (a, b)) in [(1, 2), (2, 0), (0, 1)].into_iter().enumerate() {
            let (dx, dy) = (q[b].0 - q[a].0, q[b].1 - q[a].1);
            if dy == 0.0 {
                let w = dx * (cy - q[a].1);
                if w < 0.0 || (w == 0.0 && !owns[i]) {
                    to = from;
                }
                continue;
            }
            let cross = q[a].0 + dx * (cy - q[a].1) / dy - 0.5;
            if dy > 0.0 {
                to = to.min(cross.floor() as i32 + 2);
            } else {
                from = from.max(cross.ceil() as i32 - 1);
            }
        }
        let inside = |x: i32| {
            let c = (x as f32 + 0.5, cy);
            let w = [edge(q[1], q[2], c), edge(q[2], q[0], c), edge(q[0], q[1], c)];
            (!(0..3).any(|i| w[i] < 0.0 || (w[i] == 0.0 && !owns[i]))).then_some(w)
        };
        if let Some(src) = flat.filter(|s| s[3] >= 255) {
            while from < to && inside(from).is_none() {
                from += 1;
            }
            while from < to && inside(to - 1).is_none() {
                to -= 1;
            }
            if from < to {
                let row = (y * width) as usize;
                out[row + from as usize..row + to as usize].fill(src[0] << 16 | src[1] << 8 | src[2]);
            }
            continue;
        }
        for x in from..to {
            let Some(w) = inside(x) else { continue };
            let src = flat.unwrap_or_else(|| {
                let w = w.map(|w| w / area);
                let u = w[0] * v[0].uv.x + w[1] * v[1].uv.x + w[2] * v[2].uv.x;
                let t = w[0] * v[0].uv.y + w[1] * v[1].uv.y + w[2] * v[2].uv.y;
                mix(texel(u, t), [0, 1, 2, 3].map(|i| w[0] * colors[0][i] + w[1] * colors[1][i] + w[2] * colors[2][i]))
            });
            blend(&mut out[(y * width + x) as usize], src);
        }
    }
}

impl<A: App> ApplicationHandler<()> for Host<A> {
    fn resumed(&mut self, flow: &ActiveEventLoop) {
        if self.screen.is_some() {
            return;
        }
        let icon = image::load_from_memory(include_bytes!("../assets/icon.png")).ok().and_then(|i| {
            let i = i.to_rgba8();
            Icon::from_rgba(i.to_vec(), i.width(), i.height()).ok()
        });
        // Maximized always fits; the small size is what "restore" returns to.
        let attributes = Window::default_attributes().with_title(&self.title).with_window_icon(icon).with_maximized(true)
            .with_inner_size(winit::dpi::LogicalSize::new(760.0, 460.0))
            .with_min_inner_size(winit::dpi::LogicalSize::new(640.0, 420.0));
        let made = flow.create_window(attributes).ok().map(Rc::new).and_then(|window| {
            let context = softbuffer::Context::new(window.clone()).ok()?;
            let surface = softbuffer::Surface::new(&context, window.clone()).ok()?;
            let input = egui_winit::State::new(self.ctx.clone(), egui::ViewportId::ROOT, &window, None, None, Some(4096));
            window.set_maximized(true);
            Some(Screen { window, surface, input })
        });
        match made {
            Some(screen) => self.screen = Some(screen),
            None => flow.exit(),
        }
    }

    fn window_event(&mut self, flow: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::CloseRequested => flow.exit(),
            WindowEvent::RedrawRequested => self.paint(flow),
            event => {
                if let Some(s) = &mut self.screen {
                    if s.input.on_window_event(&s.window, &event).repaint {
                        s.window.request_redraw();
                    }
                }
            }
        }
    }

    fn user_event(&mut self, _: &ActiveEventLoop, _: ()) {
        self.redraw();
    }

    fn new_events(&mut self, _: &ActiveEventLoop, cause: StartCause) {
        if matches!(cause, StartCause::ResumeTimeReached { .. }) {
            self.wake = None;
            self.redraw();
        }
    }

    fn about_to_wait(&mut self, flow: &ActiveEventLoop) {
        flow.set_control_flow(self.wake.map_or(ControlFlow::Wait, ControlFlow::WaitUntil));
    }
}
