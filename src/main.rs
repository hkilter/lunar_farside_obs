// No console window behind the game on Windows.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod academy;
mod air;
mod anomaly;
mod app;
mod apu;
mod audio;
mod bursts;
mod campaign;
mod commands;
mod covers;
mod creaks;
mod deck;
mod earthquakes;
mod echoes;
mod eclipse;
mod faces;
mod finds;
mod heart;
mod hints;
mod incidents;
mod instruments;
mod jupiter;
mod known;
mod letters;
mod live_feeds;
mod live_view;
mod logbook;
mod longlook;
mod message;
mod nightly;
mod ninth;
mod observatory;
mod pulsars;
mod recorder;
mod rest;
mod ripples;
mod screens;
mod seventh;
mod shelf;
mod shell;
mod shields;
mod shock;
#[cfg(test)]
mod shots;
mod sixth;
mod soundings;
mod station;
mod story;
mod stranger;
mod theme;
mod timing;
mod title;
mod transit;
mod truth;
mod tube;
mod tutorial;
mod types;
mod watch;
mod weather;

use app::LunarTerminalApp;
use eframe::egui;

fn main() -> eframe::Result<()> {
    let native_options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(story::GAME_NAME)
            .with_inner_size([2560.0, 1440.0])
            .with_min_inner_size([1280.0, 760.0]),
        ..Default::default()
    };

    eframe::run_native(
        story::GAME_NAME,
        native_options,
        Box::new(|cc| Ok(Box::new(LunarTerminalApp::new(cc)))),
    )
}