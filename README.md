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
| F1 | Radio | Waterfall, spectrum, and the pulse folded at the period you set. Fast radio bursts are caught and measured here |
| F2 | Seismic | Moonquakes, and real earthquakes played through the vaults |
| F3 | Planets | Measure six real planets from the shadows they cast |
| F4 | Polar | Polarisation of the radio waves |
| F5 | Search | Every period and dispersion at once; AUTOLOCK tunes to the best |
| F6 | Image | Five masts combined into one picture |
| F7 | 21-cm | Subtract the Galaxy to find the first hydrogen |
| F8 | Rover | Perdix: repairs, cleaning, and nine things lost in the crater |
| F9 | Frames | Spot data that the station did not write |
| F10 | Clock | Clock and star tracker |
| F11 | Comms | Orders from Earth |
| F12 | Live | The Sun, Earth and space weather right now |
| Shift+F1 | Atlas | Thirteen real pulsars to find, lock on to, and time |
| Shift+F2 | Decoder | Where messages are folded into pictures |
| Shift+F3 | Archive | Notes, letters and commendations |

Every screen can also be opened by clicking its tab. Cmd and + or - (Ctrl on other systems) make
everything larger or smaller.

## Commands

Everything can also be typed. Tab completes, the arrow keys recall, `HELP` lists them all. Some to
start with: `SLEW 53.24 54.57`, `AUTOLOCK`, `SURVEY B1919+21`, `MEASURE`, `ROVER CLEAN`,
`SUN NIGHT`, `HINT`, `DEBRIEF`.

## Beyond the story

- **Fast radio bursts.** Now and then one sweep crosses the whole band, high notes first. Type
  `CAPTURE` within a few seconds to freeze it, then bend the curve on F1 until it lies on the
  sweep. Seven to record. They are easiest to see at night.
- **Pulsar timing.** Lock on to a pulsar and type `TIME` (or press TIME IT in the atlas). Six
  sessions show what the star is doing. It works on the calibration star and the anomaly too.
  The station clock must be close: `CALIBRATE CLOCK`.
- **The Earth over the rim.** From chapter 4, the Moon's rocking lifts the Earth's edge over the
  crater rim for about a minute at a time. Its shortwave stations appear in the band and
  everything is noisier. The EARTH reading says when it is due.
- **Proton storms.** By day, a storm gives 25 seconds of warning. `MASTS STOW` keeps the masts
  safe and leaves you deaf until it passes. Stay up and the masts wear; a mast worn too far
  switches off until Perdix repairs it, and fewer masts means more noise. With LIVE DATA on, an
  X-class flare on the real Sun brings one.
- **Whoever was here before.** Three of Perdix's finds belong to somebody the records leave out.
  One of them goes in the decoder.
- **Quiet nights.** After chapter 2, keep an eye on the log at night.
- **A second letter.** If you answered, keep listening.
- **Tonight's list.** After the story there are three small things to observe each day, the same
  for everyone, new at midnight UTC. `TONIGHT` says how. Finishing lists on consecutive days is
  a run.

## What is real

- Positions, periods and dispersions of the pulsars, and the star and planet sizes. A day for a
  planet is 20 seconds here, and all atlas pulsars are tuned at 18 MHz.
- The names, dispersions and distances of the fast radio bursts, and the kind of thing each
  pulsar's timing shows. The bursts' arrival here, and how long they take to cross the band, are
  the game's.
- The shortwave broadcast bands the Earth leaks at.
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

One of them plays the whole story, by day and by night. Others catch a burst, time a pulsar, sit
through a storm, read the second letter and finish a night's list.

## The look

The station is drawn as a real instrument: a painted metal body with keys, slide switches, faders and lamps, and a green picture tube set into it for the instrument screens. The mission is on a strip of liquid crystal, and story cards are sheets of paper. Bright writing and traces on the tube glow a little, as phosphor does. The tube warms up when a game starts, blinks between screens, and tears and fills with static in a proton storm or on a dying battery. SCAN LINES and GLOW can be switched off, and STEADY PICTURE stops everything that moves or flickers; the switches are on the title screen and at the bottom of the left panel. What the tube does by itself is in `src/tube.rs`. The colours, fonts and hardware parts are all in `src/theme.rs`, and the pictures the look was drawn from are in `ideas/`.

The fonts are in `assets/fonts` and are built into the program: Michroma for titles, IBM Plex Mono for instruments and IBM Plex Sans for prose. All three are under the SIL Open Font License; the licence texts are beside them.

The look before this one is kept on the git branch `backup/classic-interface`.

To see every screen without opening a window, this writes one picture per screen:

    SHOTS_DIR=/some/folder cargo test screens_to_pictures -- --ignored
