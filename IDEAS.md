# Ideas

Nothing here is built yet, except where it says so. Check the science figures before they go into the game; they were written from memory.

## New measurements

Each one ends in a number the player works out by hand, and fits on a screen that already exists. Two need a new instrument.

### 1. Worlds with shields (built, in `src/shields.rs`)

- Listen on F4 to a planet measured on F3, find where its one-sided radio stops, and divide by 2.8 for the field in gauss.
- The two hot giants are silent, and the right answer is "can't tell". A field doesn't show whether a world keeps its air, so the game doesn't say so.
- Marit has a note about it, and Ilse's next letter mentions the silence. It is offered in the quiet watches after chapters 3 and 4.

### 2. Ground radar line (built, in `src/soundings.rs`)

- `ROVER LINE` drives 24 m wherever Perdix is. Bend a curve onto the arch for the speed of radio in the soil, then half the time times the speed is the depth.
- Every place has its own stone. Under all of them, 3.6 m down, is an old surface, more than three billion years old.
- The plate throws everything back until chapter 10 is over. After that, a line across it shows one more step down, and then another.

### 3. Racing a solar storm (built, in `src/shock.rs`)

- After chapter 2, by day, a shock leaves the Sun ahead of a proton storm and hums down the band. `SHOCK` opens the roll on F1.
- A curve gives its speed, and 150 million km divided by that gives the hours. A slip in the sum is pointed out, but a wrong curve isn't: the storm shows it.
- The player's time counts down on the strip, and `MASTS TIMER` folds the masts at it, right or wrong.
- Storms come when they would have come anyway, with the same 25 seconds of warning for whoever doesn't measure.

### 4. The heart of the Moon (built, in `src/heart.rs`)

- Seven dated deep quakes are in the drawer after chapter 2, from Wren's time and Marit's. The eighth comes after ten minutes of play, and the ninth after a real month; the player writes on it for whoever is next. `DEEP` opens the drawer on F2. Two are from another nest and have to be left out; the others are dragged into line until an echo shows in the sum.
- The echo comes 225 seconds late: times 4.5 km a second, halved, taken from 837 km, leaves a core of 330 km.
- A note sets the nest beside the anomaly: something that says the same thing every time may have more underneath.

### 5. One-flash particles (F6)

- **Do:** line up a billionth-of-a-second flash across the five masts.
- **Measure:** where in the sky a cosmic ray came from.
- **Why:** the story never sends anyone to F6.
- **Doubt:** the least certain fit, because a 30 MHz band is low for these flashes.

### 6. Earth as a stranger (built, in `src/stranger.rs`)

- The recorder tapes the Earth by itself each time it shows over the rim, from chapter 4. Two showings are enough to measure. `EARTH` opens the tape on F1.
- Fold it at 24.84 hours and the land stands straight; at 24.00 and the broadcasts do. The widest silence is the Pacific.
- The last line of the report asks whether anybody is home, and any answer is right. A note after chapter 6 says who else must have this report.

### 7. The Moon's breath (built, in `src/air.rs`)

- After chapter 3 a sniffer hangs outside. `SNIFF` opens it on F2. It works at night, and a night's sleep is worth eight sweeps.
- Name the peaks by weight, then add up the Moon's own: helium, neon and argon, about 65 thousand atoms to the cubic centimetre. Water follows the kettle and nitrogen the rover's door, so they are left out.
- Marit's roll of a whole night shows the argon rising before the Sun does, and the peak grows as the real sunrise comes nearer.
- After chapter 10 there is water once a day with the kettle off. Which gases come from quakes was left out.

### 8. A thermometer in the ground (new instrument: heat probe, placed by Perdix)

- **Do:** drill, then read the temperature at several depths by day and by night. Find where day and night stop mattering.
- **Measure:** the heat leaking out of the Moon: slope times conductivity.
- **Story:** a hole beside the plate gives the wrong slope. Pairs with idea 2.
- **Real:** Apollo 15 and 17 did this.

### 9. Twinkling (F1 or the Atlas)

- **Do:** a small source flickers through the wind from the Sun and a wide one doesn't. Slide two masts' traces until the flickers line up.
- **Measure:** solar wind speed, distance over delay.
- **Real:** the telescope that found the first pulsar was built to study this twinkling. Real stations stand far further apart than five masts in a crater.

### 10. Lightning on Saturn (Atlas)

- **Do:** catch crackles that come and go as one storm turns in and out of view, and fold them.
- **Measure:** the length of Saturn's day, and when the storm is next in view.
- **Real:** Voyager and Cassini heard these from close by.
- **Doubt:** close to Jupiter's storms in how it plays.

### 11. Holes in the Milky Way (F6)

- **Do:** at these low frequencies, clouds of hot gas block the glow behind them. Image one and compare inside the hole with outside.
- **Measure:** how much of the glow comes from in front of the cloud, and how much from behind.
- **Story:** a round hole in the noise, and this one is only a cloud.

### 12. Weighing what you can't see (F10)

- **Do:** follow the relay's tone as it passes over. Take out its orbit, and a small wobble is left.
- **Measure:** extra mass buried under a basin.
- **Real:** the far side's gravity was first mapped properly with a relay satellite.

### 13. Jupiter's echo (Atlas + recorder)

- **Do:** hear a Jupiter storm twice, straight from the sky and again off a layer below the ground. Slide one copy over the other.
- **Measure:** the depth of the layer, with no transmitter.
- **Story:** works while the station is silent, in chapters 8 to 10.
- **Real:** proposed for looking under the ice of Jupiter's moons.

### 14. A pulsar that isn't alone (F1 + Atlas)

- **Do:** fold a beat that runs fast, then slow, as the pulsar swings round something unseen. Plot its speed through a whole orbit and lay a curve on the points.
- **Measure:** its speed towards and away from us, the length of the orbit, how stretched it is, and a lower limit on the companion's mass.
- **Story:** something unseen, known only by its pull.
- **Real:** the first was found in 1974 (B1913+16). It goes round every 7.75 hours, and its orbit is shrinking as gravitational waves carry energy away.
- **Doubt:** that one is faint and quick, and may be out of reach of five masts at 30 MHz. Perhaps a made-up one.

### 15. What a planet's air is made of (F3)

- **Do:** measure the same dip in several colours. In some of them the planet looks slightly bigger.
- **Measure:** which gas blocks that colour. The length of the planet's year and its distance from the star could come from the same light.
- **Real:** the Webb telescope found carbon dioxide this way at WASP-39 b, which is already on F3.
- **Doubt:** F3 would need colour filters.

### 16. How far away a star is (parallax)

- **Do:** lay two plates of the same stars on top of each other, taken half a year apart, and find the one that has moved.
- **Measure:** its distance, from the size of the shift.
- **Story:** the first plate could be one of Marit's.
- **Doubt:** it has no screen yet, and the station has no telescope that takes plates.

### 17. A star goes behind the rim (F1)

- **Do:** follow a radio source as it sinks behind the crater rim, and catch the second it vanishes.
- **Measure:** exactly where it is, from the time and the known shape of the rim.
- **Real:** in 1962 the Moon passed in front of 3C 273, and the timing gave a place good enough to find it with a telescope. That led to the first quasar being recognised.
- **Doubt:** the sky turns slowly here, about half a degree an hour, so it needs its own clock.

### 18. The speed of light (Atlas)

- **Do:** forecast Jupiter's storms over many months. They run early when Jupiter is near and late when it is far.
- **Measure:** how fast light travels: the change in distance over the change in time.
- **Real:** Rømer noticed it in 1676, from the eclipses of Io.
- **Doubt:** Jupiter's storms run 240 times faster here than real ones, so the delay of some minutes needs care.

### 19. The Galaxy's magnetic field (F4)

- **Do:** measure the twist of a pulsar's waves at several frequencies. The lower the note, the more they have been turned.
- **Measure:** the strength of the field on the way, from the twist and the pulsar's dispersion.
- **Real:** long waves are turned the most, so this is where it shows best.

### 20. How old is the ground? (F8)

- **Do:** count the craters on a patch, large and small, and compare two patches.
- **Measure:** the age of the ground: the more craters, the older.
- **Real:** most of the Moon has been dated this way, set against the rocks that Apollo and Luna brought home.

### 21. How big is it? (F6)

- **Do:** compare the signal between masts that stand close together and masts that stand further apart. It fades for a wide source and doesn't for a small one.
- **Measure:** the width of the source.
- **Doubt:** five masts in one crater may be too close together for anything but the widest.

### 22. A star that stumbles (Atlas)

- **Do:** notice, one day, that a pulsar already timed is ahead of its line. Nothing announces it.
- **Measure:** when it happened and how much faster it turns.
- **Real:** some pulsars do this, probably because of a fluid inside them.

## Slowing down

Before the quiet watches, chapters 1 to 5 ran straight into each other, and pulsars, planets, Jupiter, bursts and Perdix's finds competed with an order that was always waiting.

### A. Quiet watches between chapters (built, in `src/watch.rs`)

- After a chapter, Earth has nothing for you. The goals strip offers four things to look at, chosen from what the player hasn't tried.
- Any two of them end the watch, and the next order comes. Never a bare timer. A way to skip a watch (`TURN IN`) was left out for now.
- After chapter 1: a pulsar, a drive, a planet, a letter. After 2: sunrise on F2, a planet, Jupiter, a letter. After 3: timing, a burst, a line on F8, a planet's field or a drive. After 4: a print of F4, the Earth over the rim, the station's records, Jupiter.
- Chapters 8 to 10 stay as they are: that silence is already slow. Saves already past a chapter skip its watch.

### B. Instruments wake up one at a time (built, in `src/covers.rs`)

- New games start with F1, F11 and the archive. The other screens are under dust covers, and each watch uncovers two or three, with one line from Marit about each.
- Nothing is locked: clicking a cover takes it off.

### C. Exploring pays in story (built, in `src/letters.rs`, `src/story.rs` and `src/station.rs`)

- Each kind of side measurement gives a line of Marit's log, a remark in Ilse's next letter or a change at the station, as well as a tally. A new kind should too: `ASIDES`, `ENTRIES` and `rows` are the places.
- The story never needs them, but it notices them.

### D. Hints that wait (built, in `src/hints.rs`)

- `HINT` first says where to look, then what to look for, and only the third time what to type.

### E. Time you can feel (built)

- The clock runs at a minute of play to an hour, but the player should feel the hours and not count them.
- Built: dated recordings by earlier operators, and one that takes a real month (`src/heart.rs`). Sleep, with `REST`: eight hours pass, and there is paper to read on waking (`src/rest.rs`). Sleep is never needed, and nothing in the story is slept through.
- Built: observations that outlast a shift (`src/longlook.rs`). The array on a pulsar and the photometer on a planet get clearer every night you sleep. The patch can't be left running, because chapter 6 needs its fold.
- Built: small signs that time has passed (`src/shelf.rs`). A bean in a tin grows, flowers and sets pods on the shelf by the bunk, mugs leave rings, and the player's tally starts under Marit's. The covers gather dust. Pia loses a tooth, gets the new one, and is eight by the time the player is home.
- Ten hours at the desk count as a day, and so does a night in the bunk (`days_here`).

### F. The academy (built, in `src/academy.rs`)

- A course by Marit on the menu, on a practice station with made-up stars, quakes and stones. The player's game waits in a box and is put back as it was. Nothing in a class counts in the story, the logbook or the commendations.
- Every class has a worked example, where the game puts a frame around the right thing, and then the same job alone with another answer. A finished part waits for NEXT.
- Six classes: 1 Aim, 2 Tune and fold, 3 Noise and patience, 4 Reading a graph, 5 Three clocks, one place, 6 From picture to number.
- The old floor under the crater isn't in class 6, so it is still there to find. A class on something the story reveals later should stay shut until the player has met it.

## Keeping what was found

### G. What I know (built, in `src/known.rs`)

- `KNOWN` opens a page of the archive with everything the player has measured: their number, the one in the books, how close it was, and how they got it.
- Real things are compared with the real value. Made-up ones say that nobody else has measured them.
- A new measurement belongs here too: `known.note(...)` where it is accepted, and a line in `known_parts`.

### H. A second opinion

- Marit measured the same thing years ago and got another answer. The player works out who made the mistake, and it isn't always Marit.

## The look

Dystopian, futuristic-retro terminal interface. References:

- https://redhg.com/ypsilon14/
- https://github.com/redhg/phosphor/tree/main
- https://serotoninronin.github.io/bloom/

## Unlabelled

- `438d872b-594c-81ab-a417-003768327005`: an ID from the first ideas file, with nothing to say what it points to.
