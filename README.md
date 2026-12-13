# A Hole in the Noise

You are the new operator of Daedalus-01, a radio observatory on the far side of the Moon, the quietest place
people can reach. Something out there is keeping very good time.

A desktop game in Rust (egui), about an hour long, with real astronomy in it.

## Start

```
cargo run --release
```

The title screen has **Continue**, **New game** and the settings. **Esc** brings it back at any
time. The game saves itself every minute and when you quit. The first chapter has a step-by-step
guide; after that, the goals are listed under the tabs and **HINT** tells you what to do next.

## Screens

| Key | Screen | What it is for |
| --- | --- | --- |
| F1 | Radio | Waterfall, spectrum, and the pulse folded at the period you set |
| F2 | Seismic | Moonquakes, and real earthquakes played through the vaults |
| F3 | Planets | Measure six real planets from the shadows they cast |
| F4 | Polar | Polarisation of the radio waves |
| F5 | Search | Every period and dispersion at once; AUTOLOCK tunes to the best |
| F6 | Image | Five masts combined into one picture |
| F7 | 21-cm | Subtract the Galaxy to find the first hydrogen |
| F8 | Rover | Perdix: repairs, cleaning, and things lost in the crater |
| F9 | Frames | Spot data that the station did not write |
| F10 | Clock | Clock and star tracker |
| F11 | Comms | Orders from Earth |
| F12 | Live | The Sun, Earth and space weather right now |
| Shift+F1 | Atlas | Thirteen real pulsars to find and lock on to |
| Shift+F2 | Decoder | Where messages are folded into pictures |
| Shift+F3 | Archive | Notes, letters and commendations |

Every screen can also be opened by clicking its tab. Cmd and + or - (Ctrl on other systems) make
everything larger or smaller.

## Commands

Everything can also be typed. Tab completes, the arrow keys recall, `HELP` lists them all. Some to
start with: `SLEW 53.24 54.57`, `AUTOLOCK`, `SURVEY B1919+21`, `MEASURE`, `ROVER CLEAN`,
`SUN NIGHT`, `HINT`, `DEBRIEF`.

## What is real

- Positions, periods and dispersions of the pulsars, and the star and planet sizes. A day for a
  planet is 20 seconds here, and all atlas pulsars are tuned at 18 MHz.
- The height of the Sun at Daedalus crater, so day and night last two weeks each. `SUN NIGHT` and
  `SUN DAY` are for the impatient.
- With **LIVE DATA** switched on: solar images, space weather, earthquakes, spacecraft contacts and
  satellite positions.

The people, the signal and the station are invented.

## Network

LIVE DATA is the only thing that uses the network. It only downloads public data, from NASA (SDO,
SVS, Worldview, Eyes), NOAA SWPC, USGS, CelesTrak and wheretheiss.at. Nothing about you or your
game is sent. The game is complete without it.

## Files

Saves and reports are written to the folder you start the game from: `daedalus_autosave.json`,
`daedalus_autosave_previous.json` (the game before the last **New game**; `LOAD PREVIOUS` brings it back), `daedalus_state.json`
(the SAVE button), `daedalus_debrief.txt` and `daedalus_mission_log.txt`.

## Tests

```
cargo test
```

One of them plays the whole story, by day and by night.
