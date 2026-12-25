//! Real, live pictures and measurements for the F12 screen, from public NASA, NOAA and USGS
//! services. A background thread fetches only what the open tab needs.

use eframe::egui::{Color32, ColorImage};
use serde_json::Value;
use std::collections::HashMap;
use std::io::Read;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const DIAL_A_MOON: &str = "https://science.nasa.gov/specials/apps/dial-a-moon/jsons";
const MAX_DOWNLOAD_BYTES: u64 = 8 * 1024 * 1024;
const RETRY_AFTER_ERROR: Duration = Duration::from_secs(120);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SkyTab {
    Sun,
    Moon,
    Earth,
    DeepSpace,
}

impl SkyTab {
    pub const ALL: [(SkyTab, &'static str); 4] = [
        (SkyTab::Sun, "SUN"),
        (SkyTab::Moon, "MOON"),
        (SkyTab::Earth, "EARTH"),
        (SkyTab::DeepSpace, "DEEP SPACE"),
    ];
}

pub struct SunBand {
    pub label: &'static str,
    pub about: &'static str,
    file: &'static str,
    /// How far the edge of the Sun is from the middle, as a part of the picture's width.
    pub disc: f32,
}

pub const SUN_BANDS: [SunBand; 4] = [
    SunBand {
        label: "CORONA",
        about: "Million-degree outer atmosphere. Dark areas are coronal holes, where fast solar wind escapes.",
        file: "0193",
        disc: 0.395,
    },
    SunBand {
        label: "LOOPS",
        about: "Arches of hot gas held up by magnetic fields, mostly above sunspots.",
        file: "0171",
        disc: 0.395,
    },
    SunBand {
        label: "PROMINENCES",
        about: "Cooler gas near the surface. Look for filaments and eruptions at the edge.",
        file: "0304",
        disc: 0.395,
    },
    SunBand {
        label: "SUNSPOTS",
        about: "The visible surface. Dark spots are strong magnetic fields, and where flares start.",
        file: "HMIIF",
        disc: 0.47,
    },
];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Feed {
    Xray,
    Sun(usize),
    Kp,
    MoonNow,
    MoonMap,
    Earth,
    Quakes,
    Iss,
    CraftNames,
    Dsn,
}

impl Feed {
    fn interval(self) -> Duration {
        Duration::from_secs(match self {
            Feed::Dsn => 30,
            Feed::Iss => 30,
            Feed::Xray | Feed::Quakes => 300,
            Feed::Sun(_) => 900,
            Feed::Kp | Feed::MoonNow => 3600,
            Feed::Earth => 6 * 3600,
            // These don't change
            Feed::MoonMap | Feed::CraftNames => 7 * 24 * 3600,
        })
    }

    fn needed_for(tab: SkyTab, sun_band: usize) -> Vec<Feed> {
        match tab {
            SkyTab::Sun => vec![Feed::Sun(sun_band), Feed::Kp],
            SkyTab::Moon => vec![Feed::MoonNow, Feed::MoonMap],
            SkyTab::Earth => vec![Feed::Earth, Feed::Quakes, Feed::Iss],
            SkyTab::DeepSpace => vec![Feed::CraftNames, Feed::Dsn],
        }
    }
}

#[derive(Clone)]
pub struct Picture {
    pub image: Arc<ColorImage>,
    /// Changes whenever the image does, so the screen knows to reload its texture.
    pub version: u64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct MoonNow {
    pub lit_percent: f32,
    pub age_days: f32,
    pub distance_km: f32,
    image_url: String,
}

#[cfg(test)]
/// One row of NASA's table of the Moon for every hour of a year.
#[derive(serde::Deserialize)]
struct MoonHour {
    time: String,
    phase: f32,
    age: f32,
    distance: f32,
}

impl MoonNow {
    pub fn sample() -> Self {
        Self {
            lit_percent: 16.0,
            age_days: 4.3,
            distance_km: 404_607.0,
            image_url: String::new(),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Quake {
    pub id: String,
    pub magnitude: f32,
    pub place: String,
    pub unix_sec: f64,
    pub lat: f32,
    pub lon: f32,
    pub depth_km: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Contact {
    pub code: String,
    pub dish: String,
    pub station: String,
    pub range_km: f64,
    pub round_trip_sec: f64,
    pub down_bps: f64,
    pub receiving: bool,
    pub sending: bool,
}

#[derive(Default, Clone)]
pub struct SkyData {
    pub sun: [Option<Picture>; SUN_BANDS.len()],
    pub moon_picture: Option<Picture>,
    pub moon_map: Option<Picture>,
    pub earth: Option<Picture>,
    pub moon: Option<MoonNow>,
    pub quakes: Vec<Quake>,
    pub iss: Option<(f32, f32)>,
    /// Solar X-ray flux (W/m²) against Unix time, oldest first.
    pub xray: Vec<(f64, f64)>,
    pub kp: Option<f32>,
    pub contacts: Vec<Contact>,
    pub craft_names: HashMap<String, String>,
    pub updated: HashMap<Feed, Instant>,
    pub errors: HashMap<Feed, String>,
}

impl SkyData {
    /// The latest solar X-ray flux, unless the reading is stale.
    pub fn current_xray(&self) -> Option<f64> {
        let (time, flux) = *self.xray.last()?;
        (unix_now() - time < 1800.0).then_some(flux)
    }

    pub fn craft_name(&self, code: &str) -> String {
        self.craft_names
            .get(&code.to_lowercase())
            .cloned()
            .unwrap_or_else(|| code.to_string())
    }
}

struct Control {
    enabled: AtomicBool,
    open: AtomicBool,
    tab: AtomicUsize,
    sun_band: AtomicUsize,
}

pub struct Observatory {
    pub data: Arc<Mutex<SkyData>>,
    control: Arc<Control>,
}

impl Observatory {
    /// Holds data but fetches nothing until `start` is called.
    pub fn idle() -> Self {
        Self {
            data: Arc::default(),
            control: Arc::new(Control {
                enabled: AtomicBool::new(true),
                open: AtomicBool::new(false),
                tab: AtomicUsize::new(0),
                sun_band: AtomicUsize::new(0),
            }),
        }
    }

    /// Tells the fetcher what is on screen.
    pub fn watch(&self, enabled: bool, open: bool, tab: SkyTab, sun_band: usize) {
        let index = SkyTab::ALL.iter().position(|(t, _)| *t == tab).unwrap_or(0);
        self.control.enabled.store(enabled, Ordering::Relaxed);
        self.control.open.store(open, Ordering::Relaxed);
        self.control.tab.store(index, Ordering::Relaxed);
        self.control.sun_band.store(sun_band, Ordering::Relaxed);
    }

    pub fn start(&self) {
        let (data, control) = (self.data.clone(), self.control.clone());
        thread::spawn(move || {
            let agent = ureq::AgentBuilder::new()
                .timeout_connect(Duration::from_secs(6))
                .timeout(Duration::from_secs(25))
                .build();
            let mut due: HashMap<Feed, Instant> = HashMap::new();
            loop {
                if control.enabled.load(Ordering::Relaxed) {
                    // Always watched, because real flares and earthquakes affect the game.
                    let mut feeds = vec![Feed::Xray, Feed::Quakes];
                    if control.open.load(Ordering::Relaxed) {
                        let tab = SkyTab::ALL[control.tab.load(Ordering::Relaxed)].0;
                        let band = control.sun_band.load(Ordering::Relaxed);
                        feeds.splice(0..0, Feed::needed_for(tab, band));
                    }
                    let next = feeds
                        .into_iter()
                        .find(|f| due.get(f).map_or(true, |t| Instant::now() >= *t));
                    if let Some(feed) = next {
                        let wait = match fetch(&agent, feed, &data) {
                            Ok(()) => {
                                let mut d = data.lock().unwrap();
                                d.updated.insert(feed, Instant::now());
                                d.errors.remove(&feed);
                                feed.interval()
                            }
                            Err(e) => {
                                data.lock().unwrap().errors.insert(feed, e);
                                RETRY_AFTER_ERROR.max(feed.interval().min(RETRY_AFTER_ERROR * 4))
                            }
                        };
                        due.insert(feed, Instant::now() + wait);
                        continue;
                    }
                }
                thread::sleep(Duration::from_millis(250));
            }
        });
    }
}

type Shared = Mutex<SkyData>;

fn fetch(agent: &ureq::Agent, feed: Feed, data: &Shared) -> Result<(), String> {
    let save = |change: &mut dyn FnMut(&mut SkyData)| change(&mut data.lock().unwrap());
    match feed {
        Feed::Sun(band) => {
            let url = format!(
                "https://sdo.gsfc.nasa.gov/assets/img/latest/latest_512_{}.jpg",
                SUN_BANDS[band].file
            );
            let pic = get_picture(agent, &url)?;
            save(&mut |d| d.sun[band] = Some(pic.clone()));
        }
        Feed::Xray => {
            let json = get_json(
                agent,
                "https://services.swpc.noaa.gov/json/goes/primary/xrays-6-hour.json",
            )?;
            let xray = parse_xray(&json);
            if xray.is_empty() {
                return Err("no readings in reply".into());
            }
            save(&mut |d| d.xray = xray.clone());
        }
        Feed::Kp => {
            let json = get_json(
                agent,
                "https://services.swpc.noaa.gov/products/noaa-planetary-k-index.json",
            )?;
            let kp = parse_kp(&json).ok_or("no readings in reply")?;
            save(&mut |d| d.kp = Some(kp));
        }
        Feed::MoonNow => {
            let now = unix_now();
            let list = get_json(agent, &format!("{DIAL_A_MOON}/manifest.json"))?;
            let year = utc_parts(now).0;
            // Two megabytes that never change, so the year's table is only downloaded once.
            static TABLE: Mutex<Option<(i64, Vec<MoonHour>)>> = Mutex::new(None);
            let mut table = TABLE.lock().unwrap();
            if !matches!(&*table, Some((y, _)) if *y == year) {
                let bytes = get_bytes(agent, &format!("{DIAL_A_MOON}/years/mooninfo_{year}.json"))?;
                *table = Some((year, serde_json::from_slice(&bytes).map_err(|_| "unexpected reply")?));
            }
            let hours = table.as_ref().map_or(&[][..], |(_, t)| t);
            let moon = moon_at(&list, hours, now).ok_or("nothing for this hour")?;
            save(&mut |d| d.moon = Some(moon.clone()));
            let pic = get_picture(agent, &moon.image_url)?;
            save(&mut |d| d.moon_picture = Some(pic.clone()));
        }
        Feed::MoonMap => {
            let pic = get_picture(
                agent,
                "https://svs.gsfc.nasa.gov/vis/a000000/a004700/a004720/lroc_color_poles_1k.jpg",
            )?;
            save(&mut |d| d.moon_map = Some(pic.clone()));
        }
        Feed::Earth => {
            // Yesterday is the newest day with full coverage. A satellite can miss a day, and
            // then its picture comes back black.
            let (y, m, day, _) = utc_parts(unix_now() - 86_400.0);
            let mut found = None;
            for satellite in ["NOAA20", "NOAA21"] {
                let pic = get_picture(agent, &format!(
                    "https://wvs.earthdata.nasa.gov/api/v1/snapshot?REQUEST=GetSnapshot&TIME={y:04}-{m:02}-{day:02}\
                     &BBOX=-90,-180,90,180&CRS=EPSG:4326&LAYERS=VIIRS_{satellite}_CorrectedReflectance_TrueColor,Coastlines_15m\
                     &WIDTH=1024&HEIGHT=512&FORMAT=image/jpeg"
                ))?;
                if mean_brightness(&pic.image) > 20.0 {
                    found = Some(pic);
                    break;
                }
            }
            let pic = found.ok_or("today's picture isn't ready yet")?;
            save(&mut |d| d.earth = Some(pic.clone()));
        }
        Feed::Quakes => {
            let json = get_json(
                agent,
                "https://earthquake.usgs.gov/earthquakes/feed/v1.0/summary/2.5_day.geojson",
            )?;
            let quakes = parse_quakes(&json);
            save(&mut |d| d.quakes = quakes.clone());
        }
        Feed::Iss => {
            let json = get_json(agent, "https://api.wheretheiss.at/v1/satellites/25544")?;
            let at = |k: &str| json.get(k).and_then(Value::as_f64).map(|v| v as f32);
            let pos = at("latitude").zip(at("longitude")).ok_or("unexpected reply")?;
            save(&mut |d| d.iss = Some(pos));
        }
        Feed::CraftNames => {
            let xml = get_text(agent, "https://eyes.nasa.gov/apps/dsn-now/config.xml")?;
            let names = parse_craft_names(&xml)?;
            save(&mut |d| d.craft_names = names.clone());
        }
        Feed::Dsn => {
            let xml = get_text(agent, "https://eyes.nasa.gov/dsn/data/dsn.xml")?;
            let contacts = parse_contacts(&xml)?;
            save(&mut |d| d.contacts = contacts.clone());
        }
    }
    Ok(())
}

fn get_bytes(agent: &ureq::Agent, url: &str) -> Result<Vec<u8>, String> {
    let resp = agent.get(url).call().map_err(|e| match e {
        ureq::Error::Status(code, _) => format!("server answered {code}"),
        ureq::Error::Transport(_) => "no connection".to_string(),
    })?;
    let mut bytes = Vec::new();
    resp.into_reader()
        .take(MAX_DOWNLOAD_BYTES)
        .read_to_end(&mut bytes)
        .map_err(|_| "download was cut off".to_string())?;
    Ok(bytes)
}

fn get_text(agent: &ureq::Agent, url: &str) -> Result<String, String> {
    String::from_utf8(get_bytes(agent, url)?).map_err(|_| "unexpected reply".into())
}

fn get_json(agent: &ureq::Agent, url: &str) -> Result<Value, String> {
    serde_json::from_slice(&get_bytes(agent, url)?).map_err(|_| "unexpected reply".into())
}

fn get_picture(agent: &ureq::Agent, url: &str) -> Result<Picture, String> {
    decode_jpeg(&get_bytes(agent, url)?)
}

pub fn decode_jpeg(bytes: &[u8]) -> Result<Picture, String> {
    static VERSION: AtomicUsize = AtomicUsize::new(1);
    let rgb = image::load_from_memory_with_format(bytes, image::ImageFormat::Jpeg)
        .map_err(|_| "not a readable picture".to_string())?
        .to_rgb8();
    let size = [rgb.width() as usize, rgb.height() as usize];
    Ok(Picture {
        image: Arc::new(ColorImage::from_rgb(size, &rgb)),
        version: VERSION.fetch_add(1, Ordering::Relaxed) as u64,
    })
}

fn mean_brightness(image: &ColorImage) -> f32 {
    let sum: u64 = image.pixels.iter().map(|p: &Color32| p.g() as u64).sum();
    sum as f32 / image.pixels.len().max(1) as f32
}

// ---------- reading the replies

pub fn parse_xray(json: &Value) -> Vec<(f64, f64)> {
    json.as_array()
        .into_iter()
        .flatten()
        .filter(|r| r["energy"] == "0.1-0.8nm")
        .filter_map(|r| Some((parse_utc(r["time_tag"].as_str()?)?, r["flux"].as_f64()?)))
        .filter(|(_, flux)| *flux > 0.0)
        .collect()
}

pub fn parse_kp(json: &Value) -> Option<f32> {
    json.as_array()?
        .iter()
        .max_by_key(|r| r["time_tag"].as_str().unwrap_or(""))?["Kp"]
        .as_f64()
        .map(|v| v as f32)
}

/// The Moon in the hour of `unix_sec`, from NASA's list of picture sets and its table for the year.
fn moon_at(list: &Value, table: &[MoonHour], unix_sec: f64) -> Option<MoonNow> {
    const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    let (y, m, day, hour) = utc_parts(unix_sec);
    let time = format!("{day:02} {} {y} {hour:02}:00 UT", MONTHS[m as usize - 1]);
    let row = table.iter().position(|h| h.time == time)?;
    let set = &list["years"][y.to_string()]["images"]["north"];
    let base = list["frameBaseUrl"].as_str()?.trim_end_matches('/');
    let file = set["itemFilename"].as_str()?.replace("%04d", &format!("{:04}", row + 1));
    let image_url = format!("{base}/{}/_jcr_content/items/{file}", set["frameSetPath"].as_str()?);
    if !image_url.starts_with("https://assets.science.nasa.gov/") {
        return None;
    }
    let h = &table[row];
    Some(MoonNow { lit_percent: h.phase, age_days: h.age, distance_km: h.distance, image_url })
}

pub fn parse_quakes(json: &Value) -> Vec<Quake> {
    json["features"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|f| {
            let p = &f["properties"];
            let c = &f["geometry"]["coordinates"];
            Some(Quake {
                id: f["id"].as_str().unwrap_or_default().to_string(),
                magnitude: p["mag"].as_f64()? as f32,
                place: p["place"].as_str().unwrap_or("unknown place").to_string(),
                unix_sec: p["time"].as_f64()? / 1000.0,
                lon: c[0].as_f64()? as f32,
                lat: c[1].as_f64()? as f32,
                depth_km: c[2].as_f64().unwrap_or(0.0) as f32,
            })
        })
        .collect()
}

pub fn parse_craft_names(xml: &str) -> Result<HashMap<String, String>, String> {
    let doc = roxmltree::Document::parse(xml).map_err(|_| "unexpected reply")?;
    Ok(doc
        .descendants()
        .filter(|n| n.has_tag_name("spacecraft"))
        .filter_map(|n| {
            Some((
                n.attribute("name")?.to_lowercase(),
                n.attribute("friendlyName")?.to_string(),
            ))
        })
        .collect())
}

/// Spacecraft the Deep Space Network is in contact with right now, nearest first.
pub fn parse_contacts(xml: &str) -> Result<Vec<Contact>, String> {
    let doc = roxmltree::Document::parse(xml).map_err(|_| "unexpected reply")?;
    let mut station = String::new();
    let mut contacts = Vec::new();
    for node in doc.root_element().children().filter(|n| n.is_element()) {
        // Each <station> is followed by its dishes.
        if node.has_tag_name("station") {
            station = node.attribute("friendlyName").unwrap_or("").to_string();
        }
        if !node.has_tag_name("dish") {
            continue;
        }
        for target in node.children().filter(|n| n.has_tag_name("target")) {
            let num = |k: &str| target.attribute(k).and_then(|v| v.parse::<f64>().ok());
            let code = target.attribute("name").unwrap_or("");
            let range_km = num("downlegRange")
                .unwrap_or(-1.0)
                .max(num("uplegRange").unwrap_or(-1.0));
            if range_km <= 0.0 {
                continue; // maintenance and tests have no distance
            }
            let active = |tag: &'static str| {
                node.children().filter(move |n| {
                    n.has_tag_name(tag)
                        && n.attribute("active") == Some("true")
                        && n.attribute("spacecraft") == Some(code)
                })
            };
            let receiving = active("downSignal").next().is_some();
            let sending = active("upSignal").next().is_some();
            if !receiving && !sending {
                continue;
            }
            contacts.push(Contact {
                code: code.to_string(),
                dish: node.attribute("name").unwrap_or("").replace("DSS", "DSS-"),
                station: station.clone(),
                range_km,
                round_trip_sec: range_km * 2.0 / 299_792.458,
                down_bps: active("downSignal")
                    .filter_map(|n| n.attribute("dataRate")?.parse::<f64>().ok())
                    .sum(),
                receiving,
                sending,
            });
        }
    }
    contacts.sort_by(|a, b| a.range_km.total_cmp(&b.range_km));
    Ok(contacts)
}

// ---------- astronomy and time

/// NOAA flare class, e.g. "C5.9". M and X flares disturb radio.
pub fn flare_class(flux: f64) -> String {
    let (letter, base) = match flux {
        f if f >= 1e-4 => ('X', 1e-4),
        f if f >= 1e-5 => ('M', 1e-5),
        f if f >= 1e-6 => ('C', 1e-6),
        f if f >= 1e-7 => ('B', 1e-7),
        _ => ('A', 1e-8),
    };
    format!("{letter}{:.1}", flux / base)
}

/// Crater Daedalus, the player's station: latitude and longitude on the Moon.
pub const DAEDALUS: (f32, f32) = (-5.9, 179.4);

fn days_since_j2000(unix_sec: f64) -> f64 {
    unix_sec / 86_400.0 - 10_957.5
}

/// The Sun's direction along the ecliptic as seen from Earth, in degrees.
fn sun_ecliptic_lon(days: f64) -> f64 {
    let g = (357.529 + 0.985_600_28 * days).to_radians();
    280.459 + 0.985_647_36 * days + 1.915 * g.sin() + 0.020 * (2.0 * g).sin()
}

/// Where on the Moon the Sun is overhead. Within 0.2° of NASA's Dial-A-Moon, with no network.
pub fn moon_subsolar(unix_sec: f64) -> (f32, f32) {
    let days = days_since_j2000(unix_sec);
    let from_sun = sun_ecliptic_lon(days) + 180.0;
    let moon_mean_lon = 218.3165 + 13.176_396_48 * days;
    let node = 125.0445 - 0.052_953_8 * days;
    let lat = -1.5424 * (from_sun - node).to_radians().sin();
    let lon = (from_sun - moon_mean_lon + 180.0).rem_euclid(360.0) - 180.0;
    (lat as f32, lon as f32)
}

/// The Sun's height above the horizon at Daedalus, in degrees.
pub fn daedalus_sun_deg(unix_sec: f64) -> f32 {
    sun_height(DAEDALUS.0, DAEDALUS.1, moon_subsolar(unix_sec)).asin().to_degrees()
}

/// Seconds until the next sunrise or sunset at Daedalus, to the nearest few minutes.
pub fn daedalus_next_change_sec(unix_sec: f64) -> f64 {
    const STEP: f64 = 600.0;
    let is_day = daedalus_sun_deg(unix_sec) > 0.0;
    let mut wait = STEP;
    while wait < 20.0 * 86_400.0 && (daedalus_sun_deg(unix_sec + wait) > 0.0) == is_day {
        wait += STEP;
    }
    wait
}

/// "40° UP, SUNSET IN 3.2 DAYS"
pub fn daedalus_sun_report(unix_sec: f64) -> String {
    let height = daedalus_sun_deg(unix_sec);
    let hours = daedalus_next_change_sec(unix_sec) / 3600.0;
    let wait = if hours < 48.0 {
        format!("{hours:.0} HOURS")
    } else {
        format!("{:.1} DAYS", hours / 24.0)
    };
    if height > 0.0 {
        format!("{height:.0}° UP, SUNSET IN {wait}")
    } else {
        format!("{:.0}° BELOW HORIZON, SUNRISE IN {wait}", -height)
    }
}

/// Latitude and longitude where the Sun is overhead on Earth.
pub fn earth_subsolar(unix_sec: f64) -> (f32, f32) {
    let days = days_since_j2000(unix_sec);
    let lon = sun_ecliptic_lon(days).to_radians();
    let tilt = 23.439_f64.to_radians();
    let ra = (tilt.cos() * lon.sin()).atan2(lon.cos()).to_degrees();
    let dec = (tilt.sin() * lon.sin()).asin().to_degrees();
    let sidereal = (18.697_374_558 + 24.065_709_824_419_08 * days) * 15.0;
    (dec as f32, wrap_lon((ra - sidereal) as f32))
}

/// Sine of the Sun's height above the horizon: positive in daylight.
pub fn sun_height(lat: f32, lon: f32, subsolar: (f32, f32)) -> f32 {
    let (a, b) = (lat.to_radians(), subsolar.0.to_radians());
    a.sin() * b.sin() + a.cos() * b.cos() * (lon - subsolar.1).to_radians().cos()
}

pub fn wrap_lon(lon: f32) -> f32 {
    (lon + 180.0).rem_euclid(360.0) - 180.0
}

pub fn unix_now() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0.0, |d| d.as_secs_f64())
}

/// Year, month, day and hour in UTC.
pub fn utc_parts(unix_sec: f64) -> (i64, i64, i64, i64) {
    let secs = unix_sec as i64;
    let z = secs.div_euclid(86_400) + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    (year, month, doy - (153 * mp + 2) / 5 + 1, secs.rem_euclid(86_400) / 3600)
}

/// Reads "2026-12-13T09:05:00Z".
fn parse_utc(text: &str) -> Option<f64> {
    let n = |r: std::ops::Range<usize>| text.get(r)?.parse::<i64>().ok();
    let (y, m, d) = (n(0..4)?, n(5..7)?, n(8..10)?);
    let y2 = if m <= 2 { y - 1 } else { y };
    let era = y2.div_euclid(400);
    let yoe = y2.rem_euclid(400);
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    let days = era * 146_097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719_468;
    Some((days * 86_400 + n(11..13)? * 3600 + n(14..16)? * 60) as f64)
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use serde_json::json;

    pub const DSN_SAMPLE: &str = r#"<dsn>
        <station name="gdscc" friendlyName="Goldstone"/>
        <dish name="DSS14" activity="Engineering"><target name="DSN" uplegRange="-1" downlegRange="-1" rtlt="-1"/></dish>
        <dish name="DSS23">
            <upSignal active="true" dataRate="0" spacecraft="JNO"/>
            <downSignal active="true" dataRate="40000" spacecraft="JNO"/>
            <target name="JNO" uplegRange="724000000" downlegRange="724000000" rtlt="4830"/>
        </dish>
        <dish name="DSS24">
            <downSignal active="false" dataRate="3000000" spacecraft="MRO"/>
            <target name="MRO" uplegRange="160000000" downlegRange="160000000" rtlt="1070"/>
        </dish>
        <station name="mdscc" friendlyName="Madrid"/>
        <dish name="DSS65">
            <downSignal active="true" dataRate="1000" spacecraft="LRO"/>
            <target name="LRO" uplegRange="404000" downlegRange="404000" rtlt="2.7"/>
        </dish>
    </dsn>"#;

    #[test]
    fn dsn_lists_only_live_contacts_nearest_first() {
        let c = parse_contacts(DSN_SAMPLE).unwrap();
        let codes: Vec<_> = c.iter().map(|c| c.code.as_str()).collect();
        assert_eq!(codes, ["LRO", "JNO"]);
        assert_eq!((c[0].station.as_str(), c[0].dish.as_str()), ("Madrid", "DSS-65"));
        assert!(c[0].receiving && !c[0].sending);
        assert_eq!(c[1].down_bps, 40_000.0);
        assert!((c[1].round_trip_sec - 4830.0).abs() < 2.0);
        assert!(parse_contacts("<html><p>Down</html>").is_err());
    }

    #[test]
    fn replies_are_read_and_bad_rows_skipped() {
        let xray = parse_xray(&json!([
            {"time_tag": "2026-12-13T03:08:00Z", "flux": 8.8e-9, "energy": "0.05-0.4nm"},
            {"time_tag": "2026-12-13T03:08:00Z", "flux": 5.8e-7, "energy": "0.1-0.8nm"},
            {"time_tag": "bad", "flux": 5.8e-7, "energy": "0.1-0.8nm"}
        ]));
        assert_eq!(xray, [(1_797_131_280.0, 5.8e-7)]);
        let kp = json!([{"time_tag": "2026-12-06T03:00:00", "Kp": 2.67}, {"time_tag": "2026-12-06T00:00:00", "Kp": 3.0}]);
        assert_eq!(parse_kp(&kp), Some(2.67));
        let quakes = parse_quakes(&json!({"features": [
            {"properties": {"mag": null, "time": 1}, "geometry": {"coordinates": [1, 2, 3]}},
            {"properties": {"mag": 3.5, "place": "Alaska", "time": 1797151654106_i64}, "geometry": {"coordinates": [-153.8, 57.8, 20.0]}}
        ]}));
        assert_eq!(quakes.len(), 1);
        assert_eq!((quakes[0].lat, quakes[0].lon), (57.8, -153.8));
        assert!(parse_quakes(&json!("nonsense")).is_empty());
    }

    #[test]
    fn sun_position_matches_published_values() {
        // Reported by wheretheiss.at for this moment
        let (lat, lon) = earth_subsolar(1_797_152_901.0);
        assert!((lat - -23.156).abs() < 0.1, "{lat}");
        assert!((lon - 41.437).abs() < 0.3, "{lon}");
        // A waxing crescent Moon: Sun over 129 E, so it is day at Daedalus and night at 60 W
        assert!(sun_height(-5.9, 179.4, (-1.4, 129.3)) > 0.5);
        assert!(sun_height(0.0, -60.0, (-1.4, 129.3)) < -0.9);
    }

    #[test]
    fn the_moon_is_looked_up_by_the_hour() {
        let table: Vec<MoonHour> = serde_json::from_value(json!([
            {"time": "01 Jan 2027 00:00 UT", "phase": 37.82, "age": 22.964, "distance": 391461, "posangle": 21.2},
            {"time": "01 Jan 2027 01:00 UT", "phase": 37.41, "age": 23.005, "distance": 391670}
        ])).unwrap();
        let mut list = json!({"frameBaseUrl": "https://assets.science.nasa.gov/svs/", "years": {"2027": {"images": {"north": {
            "frameSetPath": "a005691/730.jpg", "itemFilename": "moon.%04d.jpg"}}}}});
        let new_year = 1_798_761_600.0;
        let moon = moon_at(&list, &table, new_year + 5000.0).unwrap();
        assert_eq!(moon.image_url, "https://assets.science.nasa.gov/svs/a005691/730.jpg/_jcr_content/items/moon.0002.jpg");
        assert_eq!((moon.lit_percent, moon.distance_km), (37.41, 391_670.0));
        assert!(moon_at(&list, &table, new_year - 1.0).is_none(), "an hour outside the table");
        list["frameBaseUrl"] = "https://example.com/".into();
        assert!(moon_at(&list, &table, new_year).is_none(), "picture from another site accepted");
    }

    #[test]
    fn lunar_sun_matches_nasa() {
        // Dial-A-Moon subsolar latitude and longitude
        for (unix, lat, lon) in [
            (1_736_467_200.0, -1.453, 52.703),
            (1_750_248_000.0, 1.522, -91.176),
            (1_762_311_600.0, -1.285, 4.380),
            (1_772_517_600.0, 0.130, 7.602),
            (1_779_634_800.0, 1.543, 82.870),
            (1_787_335_200.0, 0.050, 73.788),
            (1_797_152_400.0, -1.394, 129.300),
            (1_798_329_600.0, -1.117, -36.151),
        ] {
            let (a, b) = moon_subsolar(unix);
            assert!((a - lat).abs() < 0.1 && (b - lon).abs() < 0.3, "{unix}: {a} {b}");
        }
    }

    #[test]
    fn lunar_days_last_about_two_weeks() {
        let start = 1_797_152_400.0;
        assert!((daedalus_sun_deg(start) - 40.0).abs() < 1.0);
        let sunset = start + daedalus_next_change_sec(start);
        assert!(daedalus_sun_deg(sunset + 3600.0) < 0.0);
        let night = daedalus_next_change_sec(sunset) / 86_400.0;
        assert!((14.0..15.6).contains(&night), "{night}");
        assert_eq!(daedalus_sun_report(start), "40° UP, SUNSET IN 3.3 DAYS");
    }

    #[test]
    fn dates_and_flare_classes() {
        assert_eq!(utc_parts(1_797_152_901.0), (2026, 12, 13, 9));
        assert_eq!(utc_parts(1_709_164_800.0), (2024, 2, 29, 0));
        assert_eq!(parse_utc("2024-02-29T00:00:00Z"), Some(1_709_164_800.0));
        assert_eq!(flare_class(5.9e-7), "B5.9");
        assert_eq!(flare_class(1.2e-5), "M1.2");
        assert_eq!(flare_class(2.5e-4), "X2.5");
    }
}
