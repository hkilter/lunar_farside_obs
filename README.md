# A Hole in the Noise

You are the new operator of Daedalus-01, a radio observatory on the far side of the Moon, the quietest place
people can reach. Something out there is keeping very good time.

A desktop game in Rust (egui), two hours long or more, with real astronomy in it.

![The Radio screen: a green waterfall of the radio sky, a spectrum, and a pulsar's folded pulse, set in the station's control panel](assets/screenshot.jpg)

![The title screen: five radio dishes on a cratered horizon under the Milky Way](assets/title.jpg)

`STORY.md` is a short story that goes through the whole game, with the steps at the end. It gives
everything away.

## Start

The [releases page](https://github.com/hkilter/lunar_farside_obs/releases) has the game for Mac,
Windows and Linux, with nothing to install. Or, with Rust:

```
cargo run --release
```

The title screen has **Continue**, **Save**, **Load**, **New game**, **Academy** and the settings for sound, picture
and live data. **Esc** or the **MENU** key brings it back at any time. The game saves itself every minute and when you quit. The first chapter has a step-by-step
guide; after that, the goals are listed under the tabs and **HINT** helps with what to do next: first
where to look, then what to look for, and the third time what to type.

The **Academy** (or `ACADEMY`) is a short course on the instruments, written by the operator before you. It is
optional and can be taken at any time, also halfway through a game. Six classes, a few minutes each: aiming the
array, finding a beat, how long to wait, reading a graph, placing a quake from three vaults, and turning an echo into a depth. In each one the game first points at things, and then you
do it alone with a different star. A finished part stays on screen until you press NEXT. Classes run on a practice station with made-up stars. Your own game
waits untouched, and nothing in a class counts in it. Finished classes are kept in `daedalus_academy.json`,
beside the saves.

A new game starts with most of the screen keys under clear plastic dust covers. The story takes them off a few at a time,
and nothing is locked: click a cover, or press its key, and it comes off.

After each of the first four chapters comes a **quiet watch**: Earth has no orders for you. Four things
to try are listed under the tabs. Do any two different ones, or anything else that can be measured or
found, and the next chapter begins soon after.

## Screens

The keys along the top are in three groups: **Receivers** (F1 to F7), **Station** (F8 to F11) and
**Library** (F12 to Shift+F3).

In a window at least 1680 wide the station has three columns. On the left are the controls that are always
there: aim, tuning, power, masts and radiators, data, clock and rover. The instrument is in the middle. Orders
from Earth and the terminal are on the right; drag the terminal's edge to change the width of both sides. A strip
along the bottom shows the fold, the clock, the data store and the rover. In a smaller window the terminal
is along the bottom instead, and the controls on the left are fewer.

| Key | Screen | What it is for |
| --- | --- | --- |
| F1 | Radio | Waterfall, spectrum, and the pulse folded at the period you set. Fast radio bursts are caught and measured here, and the Earth when it shows |
| F2 | Seismic | Moonquakes, near and deep, real earthquakes played through the vaults, and what there is for air |
| F3 | Planets | Measure six real planets from the shadows they cast |
| F4 | Polar | Polarisation of the radio waves, and the magnetic fields of the planets from F3 |
| F5 | Search | Every period and dispersion at once; AUTOLOCK tunes to the best |
| F6 | Image | Five masts combined into one picture |
| F7 | 21-cm | Subtract the Galaxy to find the first hydrogen |
| F8 | Rover | Perdix: repairs, cleaning, nine things lost in the crater, and what is under the ground |
| F9 | Frames | Spot data that the station did not write |
| F10 | Clock | Clock and star tracker |
| F11 | Comms | Orders from Earth |
| F12 | Live | The real Sun, Moon, Earth, deep space and space weather right now |
| Shift+F1 | Atlas | Thirteen real pulsars to find, lock on to, and time, and Jupiter's radio storms |
| Shift+F2 | Decoder | Where messages are folded into pictures |
| Shift+F3 | Archive | Notes, commendations, chart strips, the logbook, letters from home, and the station's own records |

Every screen can also be opened by clicking its key. Cmd and + or - (Ctrl on other systems) make
everything larger or smaller.

## Commands

Everything can also be typed. Tab completes, the arrow keys recall, `HELP` lists them all. Some to
start with: `SLEW 53.24 54.57`, `AUTOLOCK`, `SURVEY B1919+21`, `MEASURE`, `ROVER CLEAN`,
`SUN NIGHT`, `HINT`, `DEBRIEF`, `PRINT`.

## Beyond the story

- **Fast radio bursts.** Now and then one sweep crosses the whole band, high notes first. Type
  `CAPTURE` within a few seconds to freeze it, then bend the curve on F1 until it lies on the
  sweep. Seven to record. They are easiest to see at night.
- **Pulsar timing.** Lock on to a pulsar and type `TIME` (or press TIME IT in the atlas). Six
  sessions show what the star is doing. It works on the calibration star and the anomaly too.
  The station clock must be close: `CALIBRATE CLOCK`.
- **Gravitational waves.** Time eight pulsars to the end and `COMPARE` them (ALL TOGETHER in the
  atlas). Take out the errors of the station clock and of the Moon's orbit, and see whether the
  pairs that are left follow the curve a gravitational wave would draw.
- **Worlds with shields.** Once a planet's size is measured on F3, `LISTEN` to it on F4. A magnetic
  field turns its radio waves one way, up to a frequency that gives the strength of the field. Tune
  upward, an orbit at a time, find the edge and divide by 2.8. Or say that you can't tell, which is
  sometimes the right answer.
- **Under the ground.** RUN A LINE on F8 (`ROVER LINE`) and Perdix drives 24 m with his radar
  pointing down. A buried stone draws an arch. Bend the curve onto it to get the speed of radio in the
  soil, and work out the depth: half the time, times the speed. There is something else down there,
  everywhere, that draws no arch. Once the story is over, try the place where the sixth mast stood.
- **The heart of the Moon.** After chapter 2 there is a drawer on F2 (`DEEP`) with seven dated quakes from
  a nest 900 km down, kept by those who were here before you. The eighth comes after ten minutes. Line up
  the loud waves, leave out what comes from somewhere else, and look in the sum for a faint echo. Its
  delay gives the size of the Moon's core. The ninth comes a month later, a real one, also while the game
  is closed. Write something on it (`DEEP NOTE`).
- **The Moon's breath.** After chapter 3 a sniffer hangs outside, and `SNIFF` on F2 sorts the
  almost-nothing above the ground by weight. It works at night, a sweep for every minute at the desk and
  eight for a night's sleep. Name the peaks (`SNIFF 4 HELIUM`), see which gases come after the kettle or the
  rover's door, and add up what is left: the Moon's own air (`AIR` and the sum). Once the story is over,
  look at the water again.
- **Power that looks after itself.** By night the station uses more than it makes. The auxiliary unit, a
  fuel cell, starts when the battery is at 35% and stops when it is nearly full. `APU OFF` gives you the
  battery to watch yourself.
- **Sleep.** After ten minutes at the desk there is a REST key beside STATUS, or type `REST`. Eight hours pass
  in a quarter of a minute, or in a click. The station's clock and the Sun move on, the battery is looked
  after, and the ground recorder leaves the whole night on paper in the archive. The story, storms and
  everything else that is due wait until you are up, and nothing ever needs you to sleep. After chapter 6,
  look closely at the paper.
- **Time passing.** Nobody announces it. While the light is out, look at the shelf by the bunk and at the
  wall. The dust on the covers gets thicker, and Ilse's daughter gets older.
- **Long looks.** Some things take longer than a shift. Before you sleep, leave the array on a pulsar you
  have found and the photometer on a planet you have measured: LISTEN ALL NIGHT in the atlas, WATCH IT ALL
  NIGHT on F3, or `OVERNIGHT` with a name. Each night is laid on the ones before. Count the peaks in the
  pulsar's beat (`PEAKS 2`), which no other star shares. Find out how hot the planet is from the small dip
  when it goes behind its star (`HEAT 280`), or say that there is no dip (`HEAT NONE`). Twice as clear takes
  four nights.
- **Storms on Jupiter.** After chapter 1, pick Jupiter in the atlas. It storms when the right side of
  the planet and its moon Io are both in the right place. Slide the ring to where that next
  happens, `FORECAST` it, and have the array on Jupiter (`JUPITER`) when it starts. Three kinds
  to record.
- **What I know.** `KNOWN`, or its place in the archive, has everything you have measured: your number, the one
  in the books, how close you came, and how you got it. Where nobody else has measured a thing, it says so.
  Games from before this page keep their finds, but not the numbers.
- **The chart recorder.** `PRINT`, or the key beside HINT, puts the trace on the screen on paper: the
  fold, the last 90 seconds of the ground, a planet's orbit and more. The archive keeps eight
  strips. Pin up to three and drag them sideways to compare them.
- **The Earth over the rim.** From chapter 4, the Moon's rocking lifts the Earth's edge over the
  crater rim for about a minute at a time. Its shortwave stations appear in the band and
  everything is noisier. The EARTH reading says when it is due.
- **The Earth as a stranger.** The recorder tapes the Earth each time it shows. After two showings,
  type `EARTH` and measure the place as if you had never heard of it: cut the tape into turns of the
  right length and its land stands straight. Something else on the tape keeps a different day. The
  report ends with a question.
- **Proton storms.** By day, a storm gives 25 seconds of warning. `MASTS STOW` keeps the masts
  safe and leaves you deaf until it passes. Stay up and the masts wear; a mast worn too far
  switches off until Perdix repairs it, and fewer masts means more noise. With LIVE DATA on, an
  X-class flare on the real Sun brings one.
- **Racing a storm.** After chapter 2, a shock leaves the Sun ahead of most proton storms, and hums its way
  down the band. `SHOCK` shows the roll. Lay the curve on the hum to get the speed, divide 150 million km
  by it, and record the hours (`SHOCK 28`): the time you worked out counts down under the tabs. `MASTS TIMER` folds the
  masts at that time, so a wrong sum costs you. Leave it alone and storms come as they always did.
- **Whoever was here before.** Three of Perdix's finds belong to somebody the records leave out.
  One of them goes in the decoder.
- **Quiet nights.** After chapter 2, keep an eye on the log at night.
- **A second letter.** If you answered, keep listening. If you didn't, it comes after chapter 6.
- **A sixth chapter.** It begins some minutes after the story has ended, whichever way it ended, in
  old saves too. The station is a little different afterwards, and on a quiet night you can `KNOCK`.
- **Chapters seven and eight.** Read the second letter, then `KNOCK` on quiet nights and count the
  seconds until the answer.
- **Chapters nine and ten.** They begin half a minute after chapter 8, and in old saves that had
  finished it. The station has to stay switched off for them; `HINT` says what is still running.
  After the last chapter `WAKE ALL`, and there is post.
- **Letters from home.** Your sister Ilse writes after chapter 1, and seven times in all. There are
  three things to write back each time, and her next letter remembers which you chose. She also hears about
  some of what you measure. `LETTERS`
  opens them.
- **The logbook.** It writes a line whenever something happens. Add your own with `LOG` and some
  words, and read it with `LOG` alone. `EXPORT LOGBOOK` copies it out to a file.
- **The station's records.** `STATION` opens the roster, the upkeep list, the stores and the airlock
  log. They keep themselves up to date, also with what you measure, and nobody announces it when a line
  changes.
- **Sunrise.** After chapter 2, look at F2 when the Sun comes up. `SUN NIGHT` and then `SUN DAY` brings
  a sunrise at once.
- **Six calls from 1928.** After chapter 6, read the stores list carefully.
- **An eclipse.** From the far side you can't see one, but the relay loses its sunlight and the
  ground cracks as the near side cools. `SUN ECLIPSE` moves the Sun to the next real total eclipse;
  a real one begins by itself if you are playing at the time. `PRINT` the ground on F2 while it is
  total.
- **Tonight's list.** After the story there are three small things to observe each day, the same
  for everyone, new at midnight UTC. `TONIGHT` says how. Finishing lists on consecutive days is
  a run.

## What is real

- Positions, periods and dispersions of the pulsars, and the star and planet sizes. A day for a
  planet is 20 seconds here, and all atlas pulsars are tuned at 18 MHz.
- The names, dispersions and distances of the fast radio bursts, and the kind of thing each
  pulsar's timing shows. The bursts' arrival here, and how long they take to cross the band, are
  the game's.
- That a planet's magnetic field shows in its radio, at 2.8 MHz for every gauss, and that the air
  boiling off a hot giant can keep the radio in, so that silence proves nothing. Nobody has surely
  heard a planet of another star yet. The four fields measured here are invented, and an orbit takes
  20 seconds.
- That the average of thousands of a pulsar's beats keeps one shape, that a planet going behind its star
  gives away its heat, and that noise falls only as the square root of the time. The number of peaks follows
  published profiles, simplified. The day side of GJ 1214 b is as the Webb telescope measured it, and the
  other two hot planets are roughly right. For the three cool ones, no dip is what one would expect. The
  noise is made up, and the dips are worked out from the temperatures.
- The shortwave broadcast bands the Earth leaks at.
- That the Earth's land comes round every 24 hours and 50 minutes, seen from the Moon, while anything
  that goes by the Sun repeats after 24. That a strip along the Earth's edge could be heard over the
  crater's rim, and the times of the four broadcasts, are the game's, and 59 days take 400 seconds here.
- That a buried stone draws an arch on a ground radar, that the arch gives the speed of radio in the
  soil (15 to 19 cm in a nanosecond, when it is as dry as on the Moon), and that lunar soil deepens by
  about a metre in a billion years. China's Yutu-2 rover has looked under the far side this way. What is
  buried here is invented.
- That deep moonquakes come from the same nests over and over, about once a month, and that the Moon's
  core, about 330 km in radius and liquid on the outside, was found in 2011 by laying old Apollo
  recordings of them on top of each other. Here the nest is straight below, and the recordings are
  made up, but the wait for the ninth is as long as it would be.
- That a shock from the Sun makes the gas it passes hum, on a note that falls as the gas gets thinner, and
  that the fall gives its speed. The gas is thinned out as measured in 1998 (Leblanc, Dulk and Bougeret),
  and the speeds are those of real shocks. Below about 10 MHz none of this can be heard from the ground on
  Earth. Real shocks slow down on the way, often hum on two notes at once, and don't always bring a
  storm. Here the trip runs 600 times faster than it would, and the roll 30 times.
- That the Moon has a trace of air, mostly helium, neon and argon at night, and that the argon settles on
  the cold ground and rises again before the Sun does. The sniffer Apollo 17 left behind found this, and was
  no use by day, when everything warm gave off gas. The helium is about as it was measured. The neon is
  a guess, and the argon's lowest point is higher here than it really is, so that it can be read. The
  water and the nitrogen are the station's.
- That a moonquake takes the best part of an hour to die away, because the Moon's rock is cold, dry and
  cracked. The quakes on the night's paper are made up.
- That the first leaves on the far side were a cotton plant's, in January 2019, in a sealed can on the
  Chang'e 4 lander, and that they died in the cold of the lunar night. The bean by the bunk is invented,
  and grows faster than beans do.
- That a fuel cell makes power and drinking water out of hydrogen and oxygen, as on the Apollo ships.
- The curve for gravitational waves (Hellings and Downs, 1983), and that a bad clock or a bad orbit
  has to be told apart from it. Real searches use much faster, steadier pulsars and take fifteen
  years or more. The measurements here are made up to follow the curve.
- Why Jupiter storms, roughly where its three regions are, and how its day compares with Io's
  month. They run 240 times faster here, they don't follow today's real storms, and Jupiter keeps
  one place in the sky.
- That pulsars slow down, so that a beat can stand for a date. Real ones slow far too little for it
  to show in twenty-three days; chapter 7 exaggerates it.
- The height of the Sun at Daedalus crater, so day and night last two weeks each. `SUN NIGHT` and
  `SUN DAY` are for the impatient. `REST` puts the Sun eight hours ahead, and loading a game puts it
  back where it really is; the station's clock keeps the hours you slept.
- The dates of the total lunar eclipses, up to 2051, that they fall at midnight at Daedalus, and that
  a satellite there loses its sunlight. An eclipse takes four minutes here instead of hours. Whether
  the cracking could be felt through the whole Moon is the game's guess.
- That a lunar lander ticks as the Sun warms it: the seismometers Apollo 17 left behind heard its base
  do so every morning.
- That radio signals were reported in 1927 and 1928 to come back three to fifteen seconds late, that
  nobody has settled why, and Bracewell's idea about it. The evening on the paper in the game, and
  the woman who recorded it, are invented.
- With **LIVE DATA** switched on: solar images, space weather, earthquakes, spacecraft contacts and
  satellite positions.

The people, the signal and the station are invented.

## Network

LIVE DATA is the only thing that uses the network. It only downloads public data, from NASA (SDO,
SVS, Dial-A-Moon, Worldview, Eyes), NOAA SWPC, USGS, CelesTrak and wheretheiss.at. Nothing about you or your
game is sent. The game is complete without it.

## Files

Saves and reports are written to the folder you start the game from: `daedalus_autosave.json`,
`daedalus_autosave_previous.json` (the game before the last **New game**; `LOAD PREVIOUS` brings it back), `daedalus_state.json`
(SAVE on the title screen; LOAD brings it back), `daedalus_debrief.txt`, `daedalus_mission_log.txt` and
`daedalus_logbook.txt`. The Mac app keeps them in `~/Library/Application Support/A Hole in the Noise`.

## Making a release

Set the version in `Cargo.toml` and run `cargo build`, so that `Cargo.lock` follows. Say what is new in
`packaging/release-notes.md`, which becomes the text of the release page. Commit, and push `main` and a tag
with the same number, such as `v0.2.0`. GitHub
tests the game, builds it for all three systems and publishes the files. Pushing to a branch called
`build` does the same without publishing.

## Tests

```
cargo test
```

One of them plays the whole story, by day and by night, quiet watches and all. Others catch a burst, time a pulsar, sit
through a storm, say when one will come, read the second letter, finish a night's list,
forecast a storm on Jupiter, play the sixth to the tenth chapters, measure the calls from 1928, trace the ticking at sunrise, find gravitational waves, listen to a planet, measure the Earth, look under the ground, find the Moon's core, count the Moon's air, sleep through a night, watch a bean come up, leave the instruments running for several, answer
every kind of letter and sit through an eclipse.

## The look

The station is drawn as a real instrument: a painted metal body with keys, slide switches, faders and lamps, and a green picture tube set into it for the instrument screens. The mission is on a strip of liquid crystal, and story cards are sheets of paper. Bright writing and traces on the tube glow a little, as phosphor does, and the moving traces on Seismic and Polar fade slowly. The TUBE key makes the phosphor green, amber or white. The tube warms up when a game starts, blinks between screens, and tears and fills with static in a proton storm or on a dying battery. SCAN LINES and GLOW can be switched off, and STEADY PICTURE stops everything that moves or flickers; the switches are on the title screen. What the tube does by itself is in `src/tube.rs`. The colours, fonts and hardware parts are all in `src/theme.rs`. Every instrument screen also has the small details of real instruments, such as ruled scales, a needle meter, real bright stars and label tape on the casing; those are in `src/faces.rs`.

The fonts are in `assets/fonts` and are built into the program: Michroma for titles, IBM Plex Mono for instruments and IBM Plex Sans for prose. All three are under the SIL Open Font License; the licence texts are beside them.

The look before this one is kept at the git tag `classic-interface`.

To see every screen without opening a window, this writes one picture per screen:

    SHOTS_DIR=/some/folder cargo test screens_to_pictures -- --ignored

`SHOTS_SIZE=2560x1440` draws them in a window of that size; without it they are 1680x960.

## Licence

The code and the story are under the MIT licence, in `LICENSE`. The fonts have their own, as above.
