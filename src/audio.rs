use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use std::f32::consts::PI;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::Arc;

#[derive(Clone, Copy)]
pub enum UiSoundCue {
    Keystroke = 1,
    ModeSwitch = 2,
    AlertChime = 3,
    ConfirmAck = 4,
    Discovery = 5,
}

/// Lock-free atomic state shared with the real-time cpal audio callback thread
pub struct AudioBridge {
    pub enabled: AtomicBool,
    pub mode: AtomicU32,
    pub volume: AtomicU32,
    pub noise_level: AtomicU32,
    pub pulse_freq_hz: AtomicU32,
    pub pulse_period_sec: AtomicU32,
    pub pulse_duty: AtomicU32,
    pub pulse_amp: AtomicU32,
    pub seismic_amp: AtomicU32,
    pub photo_flux: AtomicU32,
    pub ui_cue_trigger: AtomicU32,
}

impl AudioBridge {
    pub fn new() -> Arc<Self> {
        Arc::new(Self {
            enabled: AtomicBool::new(true),
            mode: AtomicU32::new(0),
            volume: AtomicU32::new(0.25_f32.to_bits()),
            noise_level: AtomicU32::new(0.08_f32.to_bits()),
            pulse_freq_hz: AtomicU32::new(520.0_f32.to_bits()),
            pulse_period_sec: AtomicU32::new(0.7145_f32.to_bits()),
            pulse_duty: AtomicU32::new(0.12_f32.to_bits()),
            pulse_amp: AtomicU32::new(0.0_f32.to_bits()),
            seismic_amp: AtomicU32::new(0.0_f32.to_bits()),
            photo_flux: AtomicU32::new(1.0_f32.to_bits()),
            ui_cue_trigger: AtomicU32::new(0),
        })
    }

    pub fn trigger_cue(&self, cue: UiSoundCue) {
        self.ui_cue_trigger.store(cue as u32, Ordering::Relaxed);
    }

    pub fn store_f32(atom: &AtomicU32, val: f32) {
        atom.store(val.to_bits(), Ordering::Relaxed);
    }

    pub fn load_f32(atom: &AtomicU32) -> f32 {
        f32::from_bits(atom.load(Ordering::Relaxed))
    }
}

pub fn spawn_audio_stream(bridge: Arc<AudioBridge>) -> Option<cpal::Stream> {
    let host = cpal::default_host();
    let device = host.default_output_device()?;
    let config = device.default_output_config().ok()?;
    let sample_rate = config.sample_rate().0 as f32;
    let channels = config.channels() as usize;

    let mut phase_carrier = 0.0_f32;
    let mut phase_sub = 0.0_f32;
    let mut phase_ui = 0.0_f32;
    // Counted in f64: adding one sample to an f32 stops changing it after a few minutes.
    let mut clock_sec = 0.0_f64;
    let mut lfsr: u32 = 0xACE1_u32;

    let mut active_cue: u32 = 0;
    let mut cue_timer: f32 = 0.0;

    let err_fn = |err| eprintln!("CPAL STREAM ERR: {}", err);

    let stream = match config.sample_format() {
        cpal::SampleFormat::F32 => device.build_output_stream(
            &config.into(),
            move |data: &mut [f32], _: &cpal::OutputCallbackInfo| {
                let enabled = bridge.enabled.load(Ordering::Relaxed);
                let mode = bridge.mode.load(Ordering::Relaxed);
                let vol = AudioBridge::load_f32(&bridge.volume);
                let noise_lvl = AudioBridge::load_f32(&bridge.noise_level);
                let carrier_hz = AudioBridge::load_f32(&bridge.pulse_freq_hz);
                let period = AudioBridge::load_f32(&bridge.pulse_period_sec).max(0.05);
                let duty = AudioBridge::load_f32(&bridge.pulse_duty).clamp(0.02, 0.95);
                let pulse_amp = AudioBridge::load_f32(&bridge.pulse_amp);
                let seis_amp = AudioBridge::load_f32(&bridge.seismic_amp);
                let photo_flux = AudioBridge::load_f32(&bridge.photo_flux);

                let incoming_cue = bridge.ui_cue_trigger.swap(0, Ordering::Relaxed);
                if incoming_cue != 0 {
                    active_cue = incoming_cue;
                    cue_timer = 0.0;
                    phase_ui = 0.0;
                }

                for frame in data.chunks_mut(channels) {
                    if !enabled {
                        for s in frame.iter_mut() {
                            *s = 0.0;
                        }
                        continue;
                    }

                    let bit = ((lfsr >> 0) ^ (lfsr >> 2) ^ (lfsr >> 3) ^ (lfsr >> 5)) & 1;
                    lfsr = (lfsr >> 1) | (bit << 15);
                    let white = ((lfsr as f32) / 32768.0) - 1.0;

                    let dt_s = 1.0 / sample_rate;
                    clock_sec += 1.0 / sample_rate as f64;
                    // Wrapped, because a large f32 clock turns tones rough
                    if mode == 3 && clock_sec > 7.145 * 8.0 {
                        clock_sec = 0.0;
                    }

                    // 1. Scientific Instrument Sonification
                    let sci_sample = match mode {
                        1 => {
                            let freq = 65.0 + seis_amp.abs() * 420.0;
                            phase_carrier = (phase_carrier + freq * dt_s).fract();
                            let rumble = (phase_carrier * 2.0 * PI).sin() * seis_amp.abs() * 0.85;
                            white * 0.02 + rumble
                        }
                        2 => {
                            let delta = (photo_flux - 1.0) * 18000.0;
                            let freq = (440.0 + delta).clamp(180.0, 880.0);
                            phase_carrier = (phase_carrier + freq * dt_s).fract();
                            (phase_carrier * 2.0 * PI).sin() * 0.22 + white * 0.015
                        }
                        3 => {
                            // Title screen: a low, slowly breathing chord over the beat of B0329+54
                            let t = clock_sec as f32;
                            let voice = |hz: f32, rate: f32| {
                                (t * hz).fract().mul_add(2.0 * PI, 0.0).sin() * (0.6 + 0.4 * (t * rate).sin())
                            };
                            let chord = voice(55.0, 0.21) * 0.30
                                + voice(82.5, 0.17) * 0.20
                                + voice(110.0, 0.13) * 0.12
                                + voice(130.8, 0.11) * 0.08;
                            let beat = (clock_sec / 0.7145).fract() as f32;
                            let tick = (beat * 2.0 * PI * 340.0).sin() * (-beat * 26.0).exp() * 0.16;
                            white * 0.012 + chord * 0.55 + tick
                        }
                        4 => {
                            // The message coming in, one tone for each kind of bit
                            phase_carrier = (phase_carrier + carrier_hz * dt_s).fract();
                            white * 0.03 + (phase_carrier * 2.0 * PI).sin() * 0.16
                        }
                        _ => {
                            let p_phase = (clock_sec / period as f64).fract() as f32;
                            let env = if p_phase < duty {
                                let x = p_phase / duty;
                                (x * PI).sin()
                            } else {
                                0.0
                            };
                            phase_carrier = (phase_carrier + carrier_hz * dt_s).fract();
                            phase_sub = (phase_sub + (carrier_hz * 0.502) * dt_s).fract();
                            let tone = (phase_carrier * 2.0 * PI).sin() * 0.7
                                + (phase_sub * 2.0 * PI).sin() * 0.3;
                            white * noise_lvl * 0.35 + tone * pulse_amp * env
                        }
                    };

                    // 2. Procedural CRT Terminal UI Audio Cues (Keystroke, Relay Click, Alert)
                    let mut ui_sample = 0.0_f32;
                    if active_cue != 0 {
                        cue_timer += dt_s;
                        match active_cue {
                            1 => {
                                // Mechanical keyswitch click (18ms damped transient + 1.9kHz ping)
                                if cue_timer < 0.018 {
                                    let env = (-cue_timer * 240.0).exp();
                                    phase_ui = (phase_ui + 1950.0 * dt_s).fract();
                                    ui_sample =
                                        (white * 0.55 + (phase_ui * 2.0 * PI).sin() * 0.45) * env * 0.55;
                                } else {
                                    active_cue = 0;
                                }
                            }
                            2 => {
                                // CRT Mode Switch relay thunk + degauss sweep (65ms)
                                if cue_timer < 0.065 {
                                    let env = (-cue_timer * 55.0).exp();
                                    let sweep_hz = 220.0 + cue_timer * 4800.0;
                                    phase_ui = (phase_ui + sweep_hz * dt_s).fract();
                                    ui_sample = (phase_ui * 2.0 * PI).sin() * env * 0.45;
                                } else {
                                    active_cue = 0;
                                }
                            }
                            3 => {
                                // Two-tone warning klaxon chime (240ms)
                                if cue_timer < 0.24 {
                                    let freq = if cue_timer < 0.12 { 880.0 } else { 622.25 };
                                    let env = if (cue_timer % 0.12) < 0.10 { 0.42 } else { 0.0 };
                                    phase_ui = (phase_ui + freq * dt_s).fract();
                                    ui_sample = (phase_ui * 2.0 * PI).sin() * env;
                                } else {
                                    active_cue = 0;
                                }
                            }
                            4 => {
                                // Ascending telemetry confirmation chirp (160ms)
                                if cue_timer < 0.16 {
                                    let freq = if cue_timer < 0.08 { 660.0 } else { 990.0 };
                                    phase_ui = (phase_ui + freq * dt_s).fract();
                                    ui_sample = (phase_ui * 2.0 * PI).sin() * 0.35;
                                } else {
                                    active_cue = 0;
                                }
                            }
                            5 => {
                                // Discovery: four rising bell notes (1.5s)
                                if cue_timer < 1.5 {
                                    for (n, hz) in [523.25, 659.25, 783.99, 1046.5].into_iter().enumerate() {
                                        let since = cue_timer - n as f32 * 0.13;
                                        if since > 0.0 {
                                            ui_sample += (since * hz * 2.0 * PI).sin() * (-since * 4.0).exp() * 0.2;
                                        }
                                    }
                                } else {
                                    active_cue = 0;
                                }
                            }
                            _ => active_cue = 0,
                        }
                    }

                    let out = ((sci_sample + ui_sample) * vol).clamp(-0.95, 0.95);
                    for s in frame.iter_mut() {
                        *s = out;
                    }
                }
            },
            err_fn,
            None,
        ),
        _ => return None,
    };

    if let Ok(s) = stream {
        if s.play().is_ok() {
            return Some(s);
        }
    }
    None
}