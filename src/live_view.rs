//! The F12 screen: live pictures and maps of the Sun, Moon, Earth and deep-space traffic.

use crate::app::LunarTerminalApp;
use crate::faces::{earths_bar, small, xray_graph, Graph};
use crate::observatory::{
    daedalus_next_change_sec, daedalus_sun_deg, earth_subsolar, flare_class, moon_subsolar, sun_height, unix_now, wrap_lon, Contact, Feed, Picture, SkyData,
    SkyTab, DAEDALUS, SUN_BANDS,
};
use crate::theme::*;
use eframe::egui::{self, Align2, Color32, FontId, Pos2, Rect, RichText, Stroke, Vec2};
use std::collections::HashMap;

const PANEL_W: f32 = 290.0;

pub struct LiveViewState {
    pub tab: SkyTab,
    pub sun_band: usize,
    textures: HashMap<&'static str, (u64, egui::TextureHandle)>,
}

impl LiveViewState {
    pub fn new() -> Self {
        Self { tab: SkyTab::Sun, sun_band: 0, textures: HashMap::new() }
    }

    fn texture(&mut self, ctx: &egui::Context, name: &'static str, pic: &Picture) -> egui::TextureId {
        let fresh = matches!(self.textures.get(name), Some((v, _)) if *v == pic.version);
        if !fresh {
            let handle =
                ctx.load_texture(name, pic.image.clone(), egui::TextureOptions::LINEAR);
            self.textures.insert(name, (pic.version, handle));
        }
        self.textures[name].1.id()
    }
}

/// A whole-globe map with `center_lon` in the middle.
struct Globe {
    rect: Rect,
    center_lon: f32,
}

impl Globe {
    fn at(&self, lat: f32, lon: f32) -> Pos2 {
        let x = wrap_lon(lon - self.center_lon) / 360.0 + 0.5;
        Pos2::new(
            self.rect.left() + x * self.rect.width(),
            self.rect.top() + (90.0 - lat) / 180.0 * self.rect.height(),
        )
    }

    /// Draws a picture whose own centre is 0° longitude, wrapped around to suit this map.
    fn paint_picture(&self, painter: &egui::Painter, texture: egui::TextureId) {
        let shift = (self.center_lon / 360.0).rem_euclid(1.0);
        let split = self.rect.left() + (1.0 - shift) * self.rect.width();
        let part = |x0: f32, x1: f32, u0: f32, u1: f32| {
            if x1 - x0 > 0.5 {
                painter.image(
                    texture,
                    Rect::from_min_max(Pos2::new(x0, self.rect.top()), Pos2::new(x1, self.rect.bottom())),
                    Rect::from_min_max(Pos2::new(u0, 0.0), Pos2::new(u1, 1.0)),
                    Color32::WHITE,
                );
            }
        };
        part(self.rect.left(), split, shift, 1.0);
        part(split, self.rect.right(), 0.0, shift);
    }

    /// Shades the side facing away from the Sun.
    fn paint_night(&self, painter: &egui::Painter, subsolar: (f32, f32), darkness: f32, twilight: f32) {
        const NX: usize = 120;
        const NY: usize = 60;
        let mut mesh = egui::Mesh::default();
        for j in 0..=NY {
            for i in 0..=NX {
                let (fx, fy) = (i as f32 / NX as f32, j as f32 / NY as f32);
                let (lat, lon) = (90.0 - fy * 180.0, self.center_lon + (fx - 0.5) * 360.0);
                let depth = (-sun_height(lat, lon, subsolar) / twilight).clamp(0.0, 1.0);
                mesh.colored_vertex(
                    self.rect.min + Vec2::new(fx * self.rect.width(), fy * self.rect.height()),
                    Color32::from_black_alpha((depth * darkness) as u8),
                );
            }
        }
        let row = (NX + 1) as u32;
        for j in 0..NY as u32 {
            for i in 0..NX as u32 {
                let a = j * row + i;
                mesh.add_triangle(a, a + 1, a + row);
                mesh.add_triangle(a + 1, a + row + 1, a + row);
            }
        }
        painter.add(mesh);
    }

    /// Lines of latitude and longitude every thirty degrees, with ticks every ten.
    fn rule(&self, painter: &egui::Painter) {
        let (r, faint) = (self.rect, Stroke::new(1.0, GREEN.gamma_multiply(0.16)));
        let name = |deg: i32, plus: &str, minus: &str| match deg {
            0 | 180 | -180 => format!("{}°", deg.abs()),
            d => format!("{}°{}", d.abs(), if d > 0 { plus } else { minus }),
        };
        let write = |at: Pos2, align: Align2, text: String| {
            let galley = painter.layout_no_wrap(text, FontId::monospace(9.5), TEXT);
            let area = align.anchor_size(at, galley.size());
            painter.rect_filled(area.expand(1.0), 0.0, Color32::from_black_alpha(150));
            painter.galley(area.min, galley, TEXT);
        };
        for step in -17..18 {
            let deg = step * 10;
            let x = self.at(0.0, self.center_lon + deg as f32).x;
            painter.vline(x, r.bottom() - if deg % 30 == 0 { 7.0 } else { 4.0 }..=r.bottom(), Stroke::new(1.0, TEXT));
            if deg % 30 == 0 {
                painter.vline(x, r.y_range(), faint);
                let lon = wrap_lon(self.center_lon + deg as f32).round() as i32;
                write(Pos2::new(x, r.bottom() - 9.0), Align2::CENTER_BOTTOM, name(lon, "E", "W"));
            }
        }
        for step in -8..9 {
            let deg = step * 10;
            let y = self.at(deg as f32, 0.0).y;
            painter.hline(r.right() - if deg % 30 == 0 { 7.0 } else { 4.0 }..=r.right(), y, Stroke::new(1.0, TEXT));
            if deg % 30 == 0 {
                painter.hline(r.x_range(), y, faint);
                write(Pos2::new(r.right() - 10.0, y), Align2::RIGHT_CENTER, name(deg, "N", "S"));
            }
        }
    }

    fn label(&self, painter: &egui::Painter, lat: f32, lon: f32, text: &str, color: Color32) {
        let p = self.at(lat, lon);
        painter.circle_filled(p, 3.5, color);
        painter.circle_stroke(p, 5.5, Stroke::new(1.0, Color32::BLACK));
        tag(painter, self.rect, p, text, color);
    }
}

/// Text beside a point, on a dark backing, kept inside `area`.
fn tag(painter: &egui::Painter, area: Rect, p: Pos2, text: &str, color: Color32) {
    let galley = painter.layout_no_wrap(text.to_string(), FontId::monospace(10.5), color);
    let mut pos = p + Vec2::new(8.0, -galley.size().y / 2.0);
    // Near the right edge, or with a trailing space, the text goes on the left.
    if pos.x + galley.size().x > area.right() - 3.0 || text.ends_with(' ') {
        pos.x = p.x - 8.0 - galley.size().x;
    }
    pos.y = pos.y.clamp(area.top() + 2.0, area.bottom() - galley.size().y - 2.0);
    painter.rect_filled(
        Rect::from_min_size(pos, galley.size()).expand(2.0),
        2.0,
        Color32::from_black_alpha(170),
    );
    painter.galley(pos, galley, color);
}

/// The largest area of the given shape (width / height) that fits, centred at the top.
fn fit(area: Rect, aspect: f32) -> Rect {
    let w = area.width().min(area.height() * aspect);
    Rect::from_min_size(
        Pos2::new(area.center().x - w / 2.0, area.top()),
        Vec2::new(w, w / aspect),
    )
}

fn line(ui: &mut egui::Ui, text: impl Into<String>, color: Color32) {
    ui.label(RichText::new(text.into()).font(FontId::monospace(11.0)).color(color));
}

/// "3 min ago"
pub fn ago(sec: f64) -> String {
    match sec.max(0.0) {
        s if s < 90.0 => format!("{s:.0} s ago"),
        s if s < 5400.0 => format!("{:.0} min ago", s / 60.0),
        s => format!("{:.0} h ago", s / 3600.0),
    }
}

fn duration(sec: f64) -> String {
    let minutes = (sec / 60.0).round() as u64;
    if sec < 60.0 {
        format!("{sec:.1} s")
    } else if minutes < 60 {
        format!("{minutes} min")
    } else {
        format!("{} h {:02} min", minutes / 60, minutes % 60)
    }
}

fn distance(km: f64) -> String {
    if km < 1e6 {
        format!("{:.0} thousand km", km / 1e3)
    } else if km < 1e9 {
        format!("{:.1} million km", km / 1e6)
    } else {
        format!("{:.1} billion km", km / 1e9)
    }
}

fn data_rate(bps: f64) -> String {
    match bps {
        b if b <= 0.0 => "carrier only".into(),
        b if b < 1e3 => format!("{b:.0} bit/s"),
        b if b < 1e6 => format!("{:.0} kbit/s", b / 1e3),
        b => format!("{:.1} Mbit/s", b / 1e6),
    }
}

/// Where a feed's data came from and how fresh it is.
fn source(ui: &mut egui::Ui, sky: &SkyData, feed: Feed, name: &str, live: bool) {
    let (text, color) = if let Some(e) = sky.errors.get(&feed) {
        (format!("{name}: {e}, will retry"), RED)
    } else if let Some(t) = sky.updated.get(&feed) {
        (format!("{name}: checked {}", ago(t.elapsed().as_secs_f64())), DIM)
    } else if live {
        (format!("{name}: loading..."), DIM)
    } else {
        (format!("{name}: turn on LIVE DATA"), RED)
    };
    ui.label(RichText::new(text).font(FontId::monospace(10.0)).color(color));
}

impl LunarTerminalApp {
    pub(crate) fn draw_live_view(&mut self, ui: &mut egui::Ui) {
        let sky = self.observatory.data.lock().unwrap().clone();
        ui.horizontal_wrapped(|ui| {
            for (tab, label) in SkyTab::ALL {
                let text = RichText::new(label).font(FontId::monospace(12.5));
                if ui.selectable_label(self.live_view.tab == tab, text).clicked() {
                    self.live_view.tab = tab;
                }
            }
            ui.separator();
            line(ui, "REAL DATA, AS IT HAPPENS", BLUE);
        });
        ui.add_space(4.0);

        let area = ui.available_rect_before_wrap();
        // The words get what a square picture leaves over
        let panel_w = match self.live_view.tab {
            SkyTab::Sun => (area.width() - area.height() - 10.0).clamp(PANEL_W, 460.0),
            _ => PANEL_W,
        };
        let canvas = Rect::from_min_max(
            area.min,
            Pos2::new((area.right() - panel_w - 10.0).max(area.left() + 100.0), area.bottom()),
        );
        let side = Rect::from_min_max(Pos2::new(canvas.right() + 10.0, area.top()), area.max);
        ui.allocate_rect(area, egui::Sense::hover());
        let painter = ui.painter_at(canvas);
        let mut panel = ui.new_child(egui::UiBuilder::new().max_rect(side));
        panel.set_clip_rect(side);
        let mut body = |draw: &mut dyn FnMut(&mut egui::Ui)| {
            egui::ScrollArea::vertical()
                .id_salt("live_side")
                .auto_shrink(false)
                .show(&mut panel, |ui| draw(ui));
        };

        match self.live_view.tab {
            SkyTab::Sun => {
                self.paint_sun(ui.ctx(), &painter, canvas, &sky);
                body(&mut |ui| self.sun_panel(ui, &sky));
            }
            SkyTab::Moon => {
                self.paint_moon(ui.ctx(), &painter, canvas, &sky);
                body(&mut |ui| moon_panel(ui, &sky, self.use_live_data));
            }
            SkyTab::Earth => {
                let pointer = ui.input(|i| i.pointer.hover_pos());
                self.paint_earth(ui.ctx(), &painter, canvas, &sky, pointer);
                body(&mut |ui| earth_panel(ui, &sky, self.use_live_data));
            }
            SkyTab::DeepSpace => {
                paint_deep_space(&painter, canvas, &sky, ui.input(|i| i.time), self.use_live_data);
                body(&mut |ui| deep_space_panel(ui, &sky, self.use_live_data));
            }
        }
    }

    fn missing(&self, painter: &egui::Painter, rect: Rect, error: Option<&String>) {
        painter.rect_stroke(rect, 0.0, Stroke::new(1.0, EDGE));
        let text = match (self.use_live_data, error) {
            (false, _) => "TICK 'LIVE DATA' AT THE TOP TO LOAD THIS PICTURE".to_string(),
            (true, Some(e)) => format!("COULDN'T LOAD THIS PICTURE: {}", e.to_uppercase()),
            (true, None) => "LOADING LIVE PICTURE...".into(),
        };
        painter.text(rect.center(), Align2::CENTER_CENTER, text, FontId::monospace(12.0), DIM);
    }

    fn paint_sun(&mut self, ctx: &egui::Context, painter: &egui::Painter, area: Rect, sky: &SkyData) {
        let rect = fit(area, 1.0);
        let band = self.live_view.sun_band;
        match &sky.sun[band] {
            Some(pic) => {
                let id = self.live_view.texture(ctx, SUN_BANDS[band].label, pic);
                let whole = Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));
                painter.image(id, rect, whole, Color32::WHITE);
                let sun = rect.width() * SUN_BANDS[band].disc;
                earths_bar(painter, rect.right_bottom() - Vec2::new(10.0, 6.0), sun / 109.1);
                // Which way is up. The corner is always empty sky.
                let turn = rect.min + Vec2::new(36.0, 44.0);
                painter.arrow(turn, Vec2::new(0.0, -16.0), Stroke::new(1.2, TEXT));
                painter.arrow(turn, Vec2::new(-16.0, 0.0), Stroke::new(1.2, TEXT));
                small(painter, turn - Vec2::new(0.0, 18.0), Align2::CENTER_BOTTOM, "N", TEXT);
                small(painter, turn - Vec2::new(19.0, 0.0), Align2::RIGHT_CENTER, "E", TEXT);
                corners(painter, rect, 10.0, Stroke::new(1.0, EDGE));
            }
            None => self.missing(painter, rect, sky.errors.get(&Feed::Sun(band))),
        }
    }

    fn sun_panel(&mut self, ui: &mut egui::Ui, sky: &SkyData) {
        heading(ui, "THE SUN NOW");
        ui.horizontal_wrapped(|ui| {
            for (i, band) in SUN_BANDS.iter().enumerate() {
                let text = RichText::new(band.label).font(FontId::monospace(10.5));
                if ui.selectable_label(self.live_view.sun_band == i, text).clicked() {
                    self.live_view.sun_band = i;
                }
            }
        });
        line(ui, SUN_BANDS[self.live_view.sun_band].about, TEXT);

        heading(ui, "SOLAR X-RAYS, LAST 6 HOURS");
        if let Some(flux) = sky.current_xray() {
            let (note, color) = match flux {
                f if f >= 1e-4 => ("EXTREME FLARE", RED),
                f if f >= 1e-5 => ("STRONG FLARE", RED),
                f if f >= 1e-6 => ("SMALL FLARE ACTIVITY", AMBER),
                _ => ("QUIET", GREEN),
            };
            line(ui, format!("CLASS {}  {note}", flare_class(flux)), color);
        }
        let now = unix_now();
        let readings: Vec<(f64, f64)> = sky.xray.iter().map(|&(t, f)| ((t - now) / 3600.0, f)).collect();
        xray_graph(ui, &readings);
        line(ui, "Real M and X flares raise the noise in your receiver while the Sun is up at Daedalus.", DIM);

        heading(ui, "SPACE WEATHER AT EARTH");
        let wind = self.live_feeds.lock().unwrap().clone();
        if wind.connected {
            line(ui, format!("SOLAR WIND  {:.0} km/s", wind.solar_wind_kms), TEXT);
            line(ui, format!("DENSITY     {:.1} protons/cm³", wind.proton_density_cm3), TEXT);
        }
        if let Some(kp) = sky.kp {
            let (note, color) = match kp {
                k if k >= 5.0 => ("GEOMAGNETIC STORM", RED),
                k if k >= 4.0 => ("UNSETTLED", AMBER),
                _ => ("CALM", GREEN),
            };
            line(ui, format!("Kp INDEX    {kp:.1}  {note}"), color);
        }

        heading(ui, "SOURCES");
        source(ui, sky, Feed::Sun(self.live_view.sun_band), "NASA SDO", self.use_live_data);
        source(ui, sky, Feed::Xray, "NOAA GOES X-ray", self.use_live_data);
        source(ui, sky, Feed::Kp, "NOAA Kp", self.use_live_data);
    }

    fn paint_moon(&mut self, ctx: &egui::Context, painter: &egui::Painter, area: Rect, sky: &SkyData) {
        // Far-side map on top, the view from Earth underneath.
        let top = fit(
            Rect::from_min_size(area.min, Vec2::new(area.width(), area.height() * 0.60)),
            2.0,
        );
        let globe = Globe { rect: top, center_lon: 180.0 };
        let map = painter.with_clip_rect(top);
        match &sky.moon_map {
            Some(pic) => {
                let id = self.live_view.texture(ctx, "moon_map", pic);
                globe.paint_picture(&map, id);
                globe.paint_night(&map, moon_subsolar(unix_now()), 185.0, 0.03);
                globe.rule(&map);
                globe.label(&map, 0.67, 23.47, "APOLLO 11", BLUE);
                globe.label(&map, -45.46, 177.60, "CHANG'E 4 ", BLUE);
                globe.label(&map, -41.64, -153.99, "CHANG'E 6", BLUE);
                globe.label(&map, DAEDALUS.0, DAEDALUS.1, "DAEDALUS: YOU ARE HERE", GREEN);
            }
            None => self.missing(&map, top, sky.errors.get(&Feed::MoonMap)),
        }
        painter.rect_stroke(top, 0.0, Stroke::new(1.0, EDGE));

        let below = Rect::from_min_max(Pos2::new(area.left(), top.bottom() + 8.0), area.max);
        let disc = fit(below, 1.0);
        match &sky.moon_picture {
            Some(pic) => {
                let id = self.live_view.texture(ctx, "moon_now", pic);
                let whole = Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));
                painter.image(id, disc, whole, Color32::WHITE);
                painter.text(
                    Pos2::new(disc.left() - 10.0, disc.top() + 10.0),
                    Align2::RIGHT_TOP,
                    "THE MOON FROM EARTH\nRIGHT NOW",
                    FontId::monospace(11.0),
                    AMBER,
                );
            }
            None => self.missing(painter, disc, sky.errors.get(&Feed::MoonNow)),
        }
    }

    fn paint_earth(
        &mut self,
        ctx: &egui::Context,
        painter: &egui::Painter,
        area: Rect,
        sky: &SkyData,
        pointer: Option<Pos2>,
    ) {
        let rect = fit(area, 2.0);
        let globe = Globe { rect, center_lon: 0.0 };
        let map = painter.with_clip_rect(rect);
        match &sky.earth {
            Some(pic) => {
                let id = self.live_view.texture(ctx, "earth", pic);
                globe.paint_picture(&map, id);
            }
            None => self.missing(&map, rect, sky.errors.get(&Feed::Earth)),
        }
        let now = unix_now();
        globe.paint_night(&map, earth_subsolar(now), 165.0, 0.2);
        if sky.earth.is_some() {
            globe.rule(&map);
        }

        let mut nearest: Option<(f32, usize)> = None;
        for (i, q) in sky.quakes.iter().enumerate() {
            let p = globe.at(q.lat, q.lon);
            let recent = now - q.unix_sec < 3600.0;
            let color = if recent { RED } else { AMBER };
            let radius = 2.0 + (q.magnitude - 2.0).max(0.0) * 2.2;
            map.circle_filled(p, radius, color.gamma_multiply(0.35));
            map.circle_stroke(p, radius, Stroke::new(1.3, color));
            if let Some(d) = pointer.map(|m| m.distance(p)) {
                if d < radius + 5.0 && nearest.map_or(true, |(best, _)| d < best) {
                    nearest = Some((d, i));
                }
            }
        }
        if let Some((lat, lon)) = sky.iss {
            globe.label(&map, lat, lon, "ISS", GREEN);
        }
        for (name, lat, lon) in [
            ("GOLDSTONE", 35.24, -116.89),
            ("MADRID", 40.24, -4.25),
            ("CANBERRA", -35.22, 148.98),
        ] {
            let p = globe.at(lat, lon);
            map.rect_filled(Rect::from_center_size(p, Vec2::splat(6.0)), 0.0, BLUE);
            tag(&map, rect, p, name, BLUE);
        }
        if let Some((_, i)) = nearest {
            let q = &sky.quakes[i];
            let text = format!("M{:.1} {}, {}", q.magnitude, q.place, ago(now - q.unix_sec));
            tag(&map, rect, globe.at(q.lat, q.lon), &text, Color32::WHITE);
        }
        painter.rect_stroke(rect, 0.0, Stroke::new(1.0, EDGE));

        let below = Rect::from_min_max(rect.left_bottom() + Vec2::new(0.0, 14.0), area.max);
        if below.height() >= 170.0 {
            paint_quake_day(painter, Rect::from_min_size(below.min, Vec2::new(below.width(), below.height().min(380.0))), sky, now);
        }
    }
}

/// The last day's earthquakes, by when they came and how strong they were.
fn paint_quake_day(painter: &egui::Painter, rect: Rect, sky: &SkyData, now: f64) {
    let strongest = sky.quakes.iter().max_by(|a, b| a.magnitude.total_cmp(&b.magnitude));
    let top = strongest.map_or(6.0, |q| (q.magnitude + 0.6).ceil().max(6.0));
    let g = Graph { r: Rect::from_min_max(rect.min + Vec2::new(38.0, 22.0), rect.max - Vec2::new(14.0, 36.0)), x: (-24.0, 0.0), y: (2.0, top) };
    small(painter, Pos2::new(g.r.left(), g.r.top() - 5.0), Align2::LEFT_BOTTOM, "EARTHQUAKES, MAGNITUDE", DIM);
    g.rule_x(painter, 4.0, 4);
    g.rule_y(painter, 1.0);
    small(painter, g.r.center_bottom() + Vec2::new(0.0, 21.0), Align2::CENTER_TOP, "HOURS FROM NOW", DIM);
    for q in &sky.quakes {
        let hours = ((q.unix_sec - now) / 3600.0) as f32;
        if !(-24.0..=0.0).contains(&hours) {
            continue;
        }
        let color = if hours > -1.0 { RED } else { AMBER };
        let at = g.at(hours, q.magnitude);
        painter.vline(at.x, at.y..=g.r.bottom(), Stroke::new(1.0, color.gamma_multiply(0.45)));
        painter.circle_filled(at, 2.5, color);
    }
    if let Some(q) = strongest.filter(|q| now - q.unix_sec < 86_400.0) {
        let at = g.at(((q.unix_sec - now) / 3600.0) as f32, q.magnitude);
        tag(painter, rect, at, &format!("M{:.1} {}", q.magnitude, q.place), TEXT);
    }
}

fn moon_panel(ui: &mut egui::Ui, sky: &SkyData, live: bool) {
    heading(ui, "THE MOON NOW");
    if let Some(m) = &sky.moon {
        line(ui, format!("LIT         {:.0}% as seen from Earth", m.lit_percent), TEXT);
        line(ui, format!("AGE         {:.1} days since new Moon", m.age_days), TEXT);
        line(ui, format!("DISTANCE    {:.0} km", m.distance_km), TEXT);
        line(ui, format!("LIGHT DELAY {:.2} s each way", m.distance_km / 299_792.46), TEXT);
    }
    heading(ui, "AT CRATER DAEDALUS");
    let now = unix_now();
    let up = daedalus_sun_deg(now);
    let days = daedalus_next_change_sec(now) / 86_400.0;
    if up > 0.0 {
        line(ui, format!("DAYLIGHT: the Sun is {up:.0}° up"), AMBER);
        line(ui, format!("Sunset in {days:.1} days"), TEXT);
        line(ui, "Plenty of solar power, but more heat and solar radio noise.", DIM);
    } else {
        line(ui, format!("NIGHT: the Sun is {:.0}° below the horizon", -up), BLUE);
        line(ui, format!("Sunrise in {days:.1} days"), TEXT);
        line(ui, "No solar power, but a cold and radio-quiet sky.", DIM);
    }
    line(ui, "Day and night each last about two weeks here.", DIM);
    heading(ui, "THE MAP");
    line(ui, "The far side is in the middle. Earth never rises there, which is what keeps it radio-quiet. The edges are the side we see.", TEXT);
    line(ui, "Blue dots are real landing sites.", BLUE);
    heading(ui, "SOURCES");
    source(ui, sky, Feed::MoonMap, "NASA LRO map", live);
    source(ui, sky, Feed::MoonNow, "NASA Dial-A-Moon", live);
}

fn earth_panel(ui: &mut egui::Ui, sky: &SkyData, live: bool) {
    let now = unix_now();
    heading(ui, "EARTH");
    line(ui, "Yesterday's real clouds, with day and night as they are this minute.", TEXT);
    line(ui, "A black band near a pole is polar night: no sunlight, so no picture.", DIM);
    line(ui, "Squares are NASA's Deep Space Network dishes.", BLUE);

    heading(ui, "EARTHQUAKES, LAST 24 HOURS");
    line(ui, format!("{} of magnitude 2.5 or more. Red is the last hour. Point at one for details.", sky.quakes.len()), TEXT);
    ui.add_space(3.0);
    let mut strongest: Vec<_> = sky.quakes.iter().collect();
    strongest.sort_by(|a, b| b.magnitude.total_cmp(&a.magnitude));
    for q in strongest.iter().take(7) {
        let color = if q.magnitude >= 6.0 { RED } else { AMBER };
        line(ui, format!("M{:.1}  {}", q.magnitude, q.place), color);
        line(ui, format!("      {}, {:.0} km deep", ago(now - q.unix_sec), q.depth_km), DIM);
    }
    heading(ui, "SOURCES");
    source(ui, sky, Feed::Earth, "NASA NOAA-20 picture", live);
    source(ui, sky, Feed::Quakes, "USGS earthquakes", live);
    source(ui, sky, Feed::Iss, "ISS position", live);
}

fn deep_space_panel(ui: &mut egui::Ui, sky: &SkyData, live: bool) {
    heading(ui, "DEEP SPACE NETWORK");
    line(ui, "The real spacecraft NASA's big dishes are in contact with right now.", TEXT);
    line(ui, "Green: data coming down. Blue: commands going up.", TEXT);
    if let Some(far) = sky.contacts.last() {
        heading(ui, "FARTHEST RIGHT NOW");
        line(ui, sky.craft_name(&far.code), AMBER);
        line(ui, distance(far.range_km), TEXT);
        line(ui, format!("A question and its answer take {}.", duration(far.round_trip_sec)), TEXT);
    }
    if let Some(lro) = sky.contacts.iter().find(|c| c.code == "LRO") {
        heading(ui, "YOUR NEIGHBOUR");
        line(ui, format!("Lunar Reconnaissance Orbiter is talking to {}.", lro.station), GREEN);
    }
    heading(ui, "BY STATION");
    for station in ["Goldstone", "Madrid", "Canberra"] {
        let n = sky.contacts.iter().filter(|c| c.station == station).count();
        line(ui, format!("{station:<10} {n} link{}", if n == 1 { "" } else { "s" }), TEXT);
    }
    heading(ui, "SOURCES");
    source(ui, sky, Feed::Dsn, "NASA DSN Now", live);
    source(ui, sky, Feed::CraftNames, "Spacecraft names", live);
}

/// One row per spacecraft, placed along a logarithmic distance scale with signals moving on it.
fn paint_deep_space(painter: &egui::Painter, area: Rect, sky: &SkyData, time: f64, live: bool) {
    painter.rect_filled(area, 0.0, WELL);
    painter.rect_stroke(area, 0.0, Stroke::new(1.0, EDGE));
    if sky.contacts.is_empty() {
        let text = match (live, sky.errors.get(&Feed::Dsn), sky.updated.contains_key(&Feed::Dsn)) {
            (false, _, _) => "TICK 'LIVE DATA' AT THE TOP TO SEE LIVE CONTACTS".to_string(),
            (_, Some(e), _) => format!("COULDN'T REACH NASA'S DSN: {}", e.to_uppercase()),
            (_, None, true) => "NO SPACECRAFT IN CONTACT THIS MINUTE".into(),
            (_, None, false) => "LOADING LIVE CONTACTS...".into(),
        };
        painter.text(area.center(), Align2::CENTER_CENTER, text, FontId::monospace(12.0), DIM);
        return;
    }

    let (left, right) = (area.left() + 60.0, area.right() - 150.0);
    let (lo, hi) = (1e5_f64.log10(), 3e10_f64.log10());
    let x_of = |km: f64| left + ((km.log10() - lo) / (hi - lo)).clamp(0.0, 1.0) as f32 * (right - left);
    // How far, and how long the radio takes. Each long tick is ten times the one before.
    let floor = area.bottom() - 34.0;
    painter.hline(left..=right, floor, Stroke::new(1.0, EDGE));
    for (ten, short) in (5..=10).zip(["100k km", "1M km", "10M km", "100M km", "1B km", "10B km"]) {
        let km = 10.0_f64.powi(ten);
        for n in 1..10 {
            let v = km * n as f64;
            if v <= 3e10 {
                painter.vline(x_of(v), floor..=floor + if n == 1 { 7.0 } else { 4.0 }, Stroke::new(1.0, EDGE));
            }
        }
        small(painter, Pos2::new(x_of(km), floor + 9.0), Align2::CENTER_TOP, short, TEXT);
        small(painter, Pos2::new(x_of(km), floor + 20.0), Align2::CENTER_TOP, duration(km / 299_792.46), DIM);
    }
    for (name, km) in [
        ("MOON", 3.84e5),
        ("SUN", 1.496e8),
        ("JUPITER", 7.8e8),
        ("PLUTO", 5.9e9),
    ] {
        let x = x_of(km);
        painter.line_segment(
            [Pos2::new(x, area.top() + 22.0), Pos2::new(x, floor)],
            Stroke::new(1.0, Color32::from_rgb(28, 48, 44)),
        );
        painter.text(Pos2::new(x, area.top() + 12.0), Align2::CENTER_CENTER, name, FontId::monospace(10.0), DIM);
    }
    let earth = Pos2::new(area.left() + 26.0, (area.top() + floor) / 2.0);
    painter.circle_filled(earth, 13.0, Color32::from_rgb(40, 105, 190));
    painter.circle_stroke(earth, 13.0, Stroke::new(1.5, BLUE));
    painter.text(earth + Vec2::new(0.0, 22.0), Align2::CENTER_CENTER, "EARTH", FontId::monospace(10.0), BLUE);

    let top = area.top() + 30.0;
    let row_h = ((floor - 4.0 - top) / sky.contacts.len() as f32).min(46.0);
    for (i, c) in sky.contacts.iter().enumerate() {
        let craft = Pos2::new(x_of(c.range_km), top + (i as f32 + 0.5) * row_h);
        paint_link(painter, earth, craft, c, time, i);
        painter.circle_filled(craft, 4.0, if c.receiving { GREEN } else { BLUE });
        let title = format!("{} ({} {})", sky.craft_name(&c.code), c.station, c.dish);
        let detail = format!(
            "{}, {} one way, {}",
            distance(c.range_km),
            duration(c.round_trip_sec / 2.0),
            if c.receiving { data_rate(c.down_bps) } else { "sending only".into() }
        );
        if row_h >= 30.0 {
            tag(painter, area, craft - Vec2::new(0.0, 7.0), &title, Color32::WHITE);
            tag(painter, area, craft + Vec2::new(0.0, 8.0), &detail, DIM);
        } else {
            tag(painter, area, craft, &format!("{title} {}", distance(c.range_km)), Color32::WHITE);
        }
    }
}

fn paint_link(painter: &egui::Painter, earth: Pos2, craft: Pos2, c: &Contact, time: f64, row: usize) {
    let bend = Pos2::new(earth.x + 26.0, craft.y);
    let start = earth + (bend - earth).normalized() * 14.0;
    let wire = Stroke::new(1.0, Color32::from_rgb(38, 66, 60));
    painter.line_segment([start, bend], wire);
    painter.line_segment([bend, craft], wire);
    let dots = |inbound: bool, color: Color32| {
        for k in 0..3 {
            let f = ((time * 0.22 + k as f64 / 3.0 + row as f64 * 0.13).fract()) as f32;
            let f = if inbound { 1.0 - f } else { f };
            painter.circle_filled(bend + (craft - bend) * f, 2.0, color);
        }
    };
    if c.receiving {
        dots(true, GREEN);
    }
    if c.sending {
        dots(false, BLUE);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_put_places_where_they_belong() {
        let rect = Rect::from_min_size(Pos2::ZERO, Vec2::new(360.0, 180.0));
        let far_side = Globe { rect, center_lon: 180.0 };
        assert!((far_side.at(0.0, 180.0).x - 180.0).abs() < 1e-3);
        assert!((far_side.at(0.0, -170.0).x - 190.0).abs() < 1e-3);
        assert!((far_side.at(0.0, 170.0).x - 170.0).abs() < 1e-3);
        let earth = Globe { rect, center_lon: 0.0 };
        assert_eq!(earth.at(90.0, -90.0), Pos2::new(90.0, 0.0));
    }

    #[test]
    fn amounts_read_naturally() {
        assert_eq!(ago(30.0), "30 s ago");
        assert_eq!(ago(7200.0), "2 h ago");
        assert_eq!(duration(2.7), "2.7 s");
        assert_eq!(duration(46.0 * 3600.0 + 120.0), "46 h 02 min");
        assert_eq!(duration(24.0 * 3600.0 - 10.0), "24 h 00 min");
        assert_eq!(distance(2.5e10), "25.0 billion km");
        assert_eq!(data_rate(40_000.0), "40 kbit/s");
    }
}
