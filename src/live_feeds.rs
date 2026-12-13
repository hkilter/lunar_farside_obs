use serde_json::Value;
use std::f64::consts::PI;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

#[derive(Clone, Debug)]
pub struct LiveFeedSnapshot {
    pub connected: bool,
    pub spacecraft: String,
    pub proton_density_cm3: f32,
    pub solar_wind_kms: f32,
    pub imf_bz_nt: f32,
    pub imf_bt_nt: f32,
    pub latest_quake_id: String,
    pub latest_quake_place: String,
    pub latest_quake_mag: f32,
    pub latest_quake_lat: f32,
    pub latest_quake_lon: f32,
    // CelesTrak NORAD 35315 (Lunar Reconnaissance Orbiter)
    pub lro_connected: bool,
    pub lro_mean_motion_rev_day: f64,
    pub lro_inclination_deg: f64,
    pub lro_eccentricity: f64,
    pub lro_raan_deg: f64,
    pub lro_argp_deg: f64,
    pub lro_mean_anom_deg: f64,
    pub lro_elevation_deg: f32,
    pub lro_range_km: f32,
    pub lro_aos_active: bool,
    pub status_line: String,
}

impl Default for LiveFeedSnapshot {
    fn default() -> Self {
        Self {
            connected: false,
            spacecraft: "SIMULATED".into(),
            proton_density_cm3: 6.5,
            solar_wind_kms: 410.0,
            imf_bz_nt: -1.2,
            imf_bt_nt: 4.8,
            latest_quake_id: String::new(),
            latest_quake_place: String::new(),
            latest_quake_mag: 0.0,
            latest_quake_lat: 0.0,
            latest_quake_lon: 0.0,
            lro_connected: false,
            lro_mean_motion_rev_day: 12.68, // ~113.5 min lunar polar orbit
            lro_inclination_deg: 89.8,
            lro_eccentricity: 0.012,
            lro_raan_deg: 42.0,
            lro_argp_deg: 90.0,
            lro_mean_anom_deg: 0.0,
            lro_elevation_deg: 28.0,
            lro_range_km: 1840.0,
            lro_aos_active: true,
            status_line: "POLLING NOAA SWPC, USGS & CELESTRAK LRO...".into(),
        }
    }
}

impl LiveFeedSnapshot {
    /// Propagates LRO selenocentric position relative to Crater Daedalus (5.9°S, 179.4°E)
    pub fn propagate_lro_pass(&mut self) {
        let now_sec = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs_f64())
            .unwrap_or(0.0);

        let rev_per_sec = self.lro_mean_motion_rev_day / 86_400.0;
        let phase_rad =
            2.0 * PI * ((now_sec * rev_per_sec) + (self.lro_mean_anom_deg / 360.0)).fract();

        // Moon sidereal rotation modulation (~27.32 days) relative to orbital plane
        let moon_rot_rad = 2.0 * PI * ((now_sec / (27.32166 * 86_400.0)) + (self.lro_raan_deg / 360.0));
        let daedalus_lat = (-5.9_f64).to_radians();
        let daedalus_lon = (179.4_f64).to_radians();

        let inc = self.lro_inclination_deg.to_radians();
        let u = phase_rad + self.lro_argp_deg.to_radians();

        let sub_lat = (inc.sin() * u.sin()).asin();
        let sub_lon = moon_rot_rad + (u.cos()).atan2(inc.cos() * u.sin());

        // Central angle psi between Crater Daedalus and LRO sub-satellite point
        let cos_psi = (daedalus_lat.sin() * sub_lat.sin()
            + daedalus_lat.cos() * sub_lat.cos() * (sub_lon - daedalus_lon).cos())
        .clamp(-1.0, 1.0);
        let psi = cos_psi.acos();

        let r_moon_km = 1737.4_f64;
        let semi_major_km = 1787.4_f64; // ~50 km mean lunar altitude
        let r_sat = semi_major_km * (1.0 - self.lro_eccentricity * phase_rad.cos());

        let slant_range =
            (r_moon_km * r_moon_km + r_sat * r_sat - 2.0 * r_moon_km * r_sat * cos_psi).sqrt();
        let sin_el = ((r_sat * cos_psi - r_moon_km) / slant_range.max(1.0)).clamp(-1.0, 1.0);
        let el_deg = sin_el.asin().to_degrees() as f32;

        // Blend LRO direct S-band pass with L2 halo relay window
        self.lro_elevation_deg = el_deg;
        self.lro_range_km = slant_range as f32;
        self.lro_aos_active = el_deg > 0.0 || psi < 1.15;
    }
}

/// Newest active row that has a value for `field`. Rows are chosen by `time_tag` because NOAA
/// lists them newest first and the last row is a day old.
fn newest_active_row<'a>(rows: &'a [Value], field: &str) -> Option<&'a Value> {
    rows.iter()
        .filter(|r| r.get("active").and_then(|v| v.as_bool()).unwrap_or(true))
        .filter(|r| r.get(field).is_some_and(|v| v.is_number()))
        .max_by_key(|r| r.get("time_tag").and_then(|v| v.as_str()).unwrap_or(""))
}

/// CelesTrak refreshes orbit data every couple of hours and blocks clients that poll faster.
const CELESTRAK_INTERVAL: Duration = Duration::from_secs(2 * 3600);
const CELESTRAK_OFFLINE_RETRY: Duration = Duration::from_secs(15 * 60);

pub fn spawn_live_feed_poller() -> Arc<Mutex<LiveFeedSnapshot>> {
    let state = Arc::new(Mutex::new(LiveFeedSnapshot::default()));
    let worker_state = state.clone();

    thread::spawn(move || {
        let agent = ureq::AgentBuilder::new()
            .timeout_connect(Duration::from_secs(6))
            .timeout_read(Duration::from_secs(8))
            .build();
        // When to query CelesTrak next; None once it has refused us.
        let mut celestrak_due = Some(Instant::now());

        loop {
            let mut next = worker_state.lock().unwrap().clone();
            let mut any_ok = false;

            // 1. NOAA SWPC Real-Time Solar Wind Plasma (1m)
            if let Ok(resp) = agent
                .get("https://services.swpc.noaa.gov/json/rtsw/rtsw_wind_1m.json")
                .call()
            {
                if let Ok(Value::Array(rows)) = resp.into_json::<Value>() {
                    if let Some(latest) = newest_active_row(&rows, "proton_density") {
                        if let Some(d) = latest.get("proton_density").and_then(|v| v.as_f64()) {
                            next.proton_density_cm3 = d as f32;
                            any_ok = true;
                        }
                        if let Some(s) = latest.get("proton_speed").and_then(|v| v.as_f64()) {
                            next.solar_wind_kms = s as f32;
                        }
                        if let Some(sc) = latest.get("source").and_then(|v| v.as_str()) {
                            next.spacecraft = sc.to_uppercase();
                        }
                    }
                }
            }

            // 2. NOAA SWPC Real-Time Magnetometer IMF (1m)
            if let Ok(resp) = agent
                .get("https://services.swpc.noaa.gov/json/rtsw/rtsw_mag_1m.json")
                .call()
            {
                if let Ok(Value::Array(rows)) = resp.into_json::<Value>() {
                    if let Some(latest) = newest_active_row(&rows, "bz_gsm") {
                        if let Some(bz) = latest.get("bz_gsm").and_then(|v| v.as_f64()) {
                            next.imf_bz_nt = bz as f32;
                            any_ok = true;
                        }
                        if let Some(bt) = latest.get("bt").and_then(|v| v.as_f64()) {
                            next.imf_bt_nt = bt as f32;
                        }
                    }
                }
            }

            // 3. USGS Live Earthquakes Past Hour
            if let Ok(resp) = agent
                .get("https://earthquake.usgs.gov/earthquakes/feed/v1.0/summary/all_hour.geojson")
                .call()
            {
                if let Ok(json) = resp.into_json::<Value>() {
                    if let Some(feat) = json
                        .get("features")
                        .and_then(|f| f.as_array())
                        .and_then(|arr| arr.first())
                    {
                        if let Some(id) = feat.get("id").and_then(|v| v.as_str()) {
                            next.latest_quake_id = id.to_string();
                            any_ok = true;
                        }
                        if let Some(props) = feat.get("properties") {
                            if let Some(mag) = props.get("mag").and_then(|v| v.as_f64()) {
                                next.latest_quake_mag = mag as f32;
                            }
                            if let Some(place) = props.get("place").and_then(|v| v.as_str()) {
                                next.latest_quake_place = place.to_string();
                            }
                        }
                        if let Some(coords) = feat
                            .get("geometry")
                            .and_then(|g| g.get("coordinates"))
                            .and_then(|c| c.as_array())
                        {
                            if coords.len() >= 2 {
                                next.latest_quake_lon = coords[0].as_f64().unwrap_or(0.0) as f32;
                                next.latest_quake_lat = coords[1].as_f64().unwrap_or(0.0) as f32;
                            }
                        }
                    }
                }
            }

            // 4. CelesTrak NORAD 35315 (Lunar Reconnaissance Orbiter GP JSON)
            if celestrak_due.is_some_and(|due| Instant::now() >= due) {
                let result = agent
                    .get("https://celestrak.org/NORAD/elements/gp.php?CATNR=35315&FORMAT=json")
                    .call();
                celestrak_due = match &result {
                    Ok(_) => Some(Instant::now() + CELESTRAK_INTERVAL),
                    // An HTTP refusal (e.g. 403): stop asking for the rest of this session.
                    Err(ureq::Error::Status(..)) => None,
                    Err(_) => Some(Instant::now() + CELESTRAK_OFFLINE_RETRY),
                };
                if let Ok(resp) = result {
                if let Ok(Value::Array(rows)) = resp.into_json::<Value>() {
                    if let Some(gp) = rows.first() {
                        if let Some(mm) = gp.get("MEAN_MOTION").and_then(|v| v.as_f64()) {
                            next.lro_mean_motion_rev_day = mm;
                            next.lro_connected = true;
                            any_ok = true;
                        }
                        if let Some(inc) = gp.get("INCLINATION").and_then(|v| v.as_f64()) {
                            next.lro_inclination_deg = inc;
                        }
                        if let Some(ecc) = gp.get("ECCENTRICITY").and_then(|v| v.as_f64()) {
                            next.lro_eccentricity = ecc;
                        }
                        if let Some(raan) = gp.get("RA_OF_ASC_NODE").and_then(|v| v.as_f64()) {
                            next.lro_raan_deg = raan;
                        }
                        if let Some(argp) = gp.get("ARG_OF_PERICENTER").and_then(|v| v.as_f64()) {
                            next.lro_argp_deg = argp;
                        }
                        if let Some(ma) = gp.get("MEAN_ANOMALY").and_then(|v| v.as_f64()) {
                            next.lro_mean_anom_deg = ma;
                        }
                    }
                }
            }
            }

            next.propagate_lro_pass();
            next.connected = any_ok;
            next.status_line = if any_ok {
                format!(
                    "LIVE [{}] // Vsw:{:.0}km/s Np:{:.1}/cm³ Bz:{:+.1}nT | LRO EL:{:+.1}°",
                    next.spacecraft,
                    next.solar_wind_kms,
                    next.proton_density_cm3,
                    next.imf_bz_nt,
                    next.lro_elevation_deg
                )
            } else {
                "OFFLINE // SYNTHETIC EPHEMERIS".into()
            };

            *worker_state.lock().unwrap() = next;
            thread::sleep(Duration::from_secs(60));
        }
    });

    state
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn newest_row_wins_whatever_the_order() {
        let rows = [
            json!({"time_tag": "2026-12-13T08:23:00", "active": true, "bt": null}),
            json!({"time_tag": "2026-12-13T08:22:30", "active": false, "bt": 9.0}),
            json!({"time_tag": "2026-12-13T08:22:00", "active": true, "bt": 3.5}),
            json!({"time_tag": "2026-12-12T08:26:00", "active": true, "bt": 1.0}),
        ];
        assert_eq!(newest_active_row(&rows, "bt").unwrap()["bt"], 3.5);
        assert!(newest_active_row(&rows, "missing").is_none());
    }
}
