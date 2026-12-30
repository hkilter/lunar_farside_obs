//! Quiet watches: after each of the first four chapters Earth has nothing for the operator, and the
//! next order comes once they have done two different things of their own choosing.

use crate::app::LunarTerminalApp;
use crate::audio::UiSoundCue;
use crate::bursts::BURSTS;
use crate::campaign::CampaignManager;
use crate::finds::FINDS;
use crate::hints::Nudge;
use crate::jupiter::REGIONS;
use crate::pulsars::ATLAS;
use crate::story::Card;
use crate::theme::BLUE;
use crate::transit::STARS;
use crate::types::InstrumentMode;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// How many different things end a watch.
pub const ENOUGH: usize = 2;
const OFFERED: usize = 4;
/// Seconds between the last of them and the next order.
const REST_SEC: f32 = 20.0;

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Watch {
    /// The chapter the latest watch came after. 0 before the first.
    pub after: u8,
    offers: Vec<String>,
    /// How often each thing had been done when the watch began.
    before: BTreeMap<String, u32>,
    pub done: Vec<String>,
    rested_sec: f32,
    /// Things nothing else keeps count of.
    pub polar_prints: u32,
    pub rim_prints: u32,
    records_read: u32,
    /// Pages of the station's records opened so far, one bit each.
    pages: u8,
}

struct Activity {
    id: &'static str,
    /// For the mission strip.
    label: &'static str,
    /// For the card.
    name: &'static str,
    /// For HINT: where to look, what to look for, and what to type.
    place: &'static str,
    look: &'static str,
    how: &'static str,
    mode: InstrumentMode,
    count: fn(&LunarTerminalApp) -> u32,
    /// Whether it can be done, or done again, now.
    open: fn(&LunarTerminalApp) -> bool,
}

/// Any of these counts, whether or not it is among those offered.
const ACTIVITIES: &[Activity] = &[
    Activity {
        id: "pulsar",
        label: "Find a pulsar (SH F1)",
        name: "find another pulsar in the atlas",
        place: "THE ATLAS (SHIFT+F1). THERE ARE THIRTEEN IN IT",
        look: "PICK ONE YOU HAVEN'T HEARD. THE RECEIVER HAS TO BE AIMED AND SET FOR IT BEFORE THE FOLD CAN LOCK",
        how: "OPEN THE ATLAS (SHIFT+F1), CHOOSE A PULSAR YOU HAVEN'T HEARD, SET THE RECEIVER ON IT AND WAIT FOR THE LOCK",
        mode: InstrumentMode::PulsarAtlas,
        count: |a| a.progress.pulsars.len() as u32,
        open: |a| a.progress.pulsars.len() < ATLAS.len(),
    },
    Activity {
        id: "planet",
        label: "Measure a planet (F3)",
        name: "measure a planet by its shadow",
        place: "F3. A PLANET IS A SMALL SHADOW ON A STAR",
        look: "THE DEPTH OF THE DIP IS THE SIZE OF THE PLANET. WAIT UNTIL IT IS CLEAR ENOUGH TO MEASURE",
        how: "ON F3 LET ONE AND A HALF ORBITS PASS, PUT THE LINE ON THE BOTTOM OF THE DIP AND TYPE 'MEASURE'",
        mode: InstrumentMode::TransitPhotometer,
        count: |a| a.progress.planets.len() as u32,
        open: |a| a.progress.planets.len() < STARS.len(),
    },
    Activity {
        id: "find",
        label: "Go for a drive (F8)",
        name: "drive Perdix until he finds something",
        place: "F8. THERE ARE THINGS LOST IN THE CRATER",
        look: "THE GROUND RADAR ANSWERS MORE STRONGLY THE CLOSER PERDIX GETS",
        how: "ON F8 SEND PERDIX SOMEWHERE NEW AND WATCH THE GROUND RADAR. IT RISES AS HE GETS CLOSER TO SOMETHING",
        mode: InstrumentMode::RoverTelemetry,
        count: |a| a.progress.finds.len() as u32,
        open: |a| a.progress.finds.len() < FINDS.len(),
    },
    Activity {
        id: "letter",
        label: "Write back to Ilse",
        name: "write back to your sister, when her letter comes",
        place: "THE ARCHIVE (SHIFT+F3). YOUR SISTER WRITES",
        look: "A LETTER COMES WHEN THE RELAY IS UP, AND SHE WOULD LIKE ONE BACK",
        how: "HER LETTERS COME UP WITH THE RELAY. TYPE 'LETTERS' TO READ ONE, AND CHOOSE WHAT TO WRITE BACK",
        mode: InstrumentMode::Archive,
        count: |a| a.progress.letters.replies_sent(),
        open: |a| a.can_write_home(),
    },
    Activity {
        id: "sunrise",
        label: "Trace the sunrise (F2)",
        name: "listen to the ground at sunrise, and find what ticks",
        place: "F2, JUST AFTER THE SUN COMES UP",
        look: "SOMETHING TICKS AS THE GROUND WARMS. EACH VAULT KNOWS HOW FAR AWAY IT IS",
        how: "TYPE 'SUN NIGHT', THEN 'SUN DAY', AND OPEN F2. CLICK ON THE MAP WHERE THE THREE AMBER CIRCLES CROSS",
        mode: InstrumentMode::Seismometer,
        count: |a| a.progress.creaks.found as u32,
        open: |a| a.campaign.chapter_completed[1] && !a.progress.creaks.found,
    },
    Activity {
        id: "jupiter",
        label: "Forecast Jupiter (SH F1)",
        name: "say when Jupiter will storm, and be there for it",
        place: "THE ATLAS (SHIFT+F1). JUPITER IS IN IT TOO",
        look: "IT STORMS WHEN THE RIGHT SIDE OF THE PLANET AND ITS MOON IO ARE BOTH IN THE RIGHT PLACE. SAY WHEN THAT WILL BE",
        how: "PICK JUPITER IN THE ATLAS (SHIFT+F1), SLIDE THE RING TO THE NEXT STORM, 'FORECAST' IT, AND TYPE 'JUPITER' BEFORE IT STARTS",
        mode: InstrumentMode::PulsarAtlas,
        count: |a| a.progress.jupiter.recorded.len() as u32,
        open: |a| a.progress.jupiter.recorded.len() < REGIONS.len(),
    },
    Activity {
        id: "timing",
        label: "Time a pulsar (SH F1)",
        name: "time a pulsar against the station clock",
        place: "THE ATLAS (SHIFT+F1), WITH A PULSAR LOCKED",
        look: "A STAR CAN ONLY BE TIMED AGAINST A CLOCK THAT IS RIGHT, AND YOURS DRIFTS",
        how: "LOCK ON TO A PULSAR, TYPE 'CALIBRATE CLOCK' AND THEN 'TIME', AND HOLD STILL",
        mode: InstrumentMode::PulsarAtlas,
        count: |a| a.progress.timing.points.values().map(|p| p.len() as u32).sum(),
        open: |_| true,
    },
    Activity {
        id: "burst",
        label: "Catch a burst (F1)",
        name: "catch one of the sweeps that cross the band",
        place: "F1. NOW AND THEN SOMETHING CROSSES THE WHOLE BAND",
        look: "ONE SWEEP, HIGH NOTES FIRST, OVER IN SECONDS. FREEZE IT WHILE IT IS THERE. NIGHT IS BEST",
        how: "WATCH F1 FOR ONE SWEEP ACROSS THE WHOLE BAND, HIGH NOTES FIRST. TYPE 'CAPTURE' WITHIN A FEW SECONDS AND BEND THE CURVE ONTO IT",
        mode: InstrumentMode::VlfRadioArray,
        count: |a| a.progress.bursts.caught.len() as u32,
        open: |a| a.progress.bursts.caught.len() < BURSTS.len(),
    },
    Activity {
        id: "polar",
        label: "Print the twist (F4)",
        name: "lock on to a pulsar and print the twist of its waves",
        place: "F4. IT ONLY SHOWS SOMETHING WHILE YOU ARE LOCKED ON TO A PULSAR",
        look: "GET A LOCK ON F1 FIRST. THEN PUT WHAT F4 DRAWS ON PAPER",
        how: "LOCK ON TO A PULSAR ('SLEW 53.24 54.57', 'FOLD 0.7145'), OPEN F4 WHILE IT IS LOCKED AND TYPE 'PRINT'",
        mode: InstrumentMode::PolarizationScope,
        count: |a| a.progress.watch.polar_prints,
        open: |_| true,
    },
    Activity {
        id: "shield",
        label: "Hear a world's field (F4)",
        name: "listen to one of the worlds you measured, and see whether it has a field",
        place: "F3 AND F4. YOU KNOW HOW BIG THAT WORLD IS, BUT NOT WHETHER ANYTHING MOVES INSIDE IT",
        look: "A FIELD TURNS THE WAVES ONE WAY, ONCE AN ORBIT, UP TO ONE FREQUENCY AND NO HIGHER. SILENCE IS AN ANSWER TOO",
        how: "ON F3 PICK A PLANET YOU HAVE MEASURED AND PRESS LISTEN. ON F4 TUNE FROM 1 TO 7 MHz, 20 SECONDS AT EACH STEP OF 2. DIVIDE WHERE IT STOPS BY 2.8, OR SAY CAN'T TELL",
        mode: InstrumentMode::PolarizationScope,
        count: |a| a.progress.shields.answered() as u32,
        open: |a| a.world_to_hear().is_some(),
    },
    Activity {
        id: "rim",
        label: "Print the Earth (F1)",
        name: "print the band while the Earth is over the rim",
        place: "THE EARTH READING, AT THE TOP OF THE PANEL",
        look: "FOR ABOUT A MINUTE AT A TIME ITS STATIONS SHOW ON F1. PUT THEM ON PAPER",
        how: "THE EARTH READING SAYS WHEN IT COMES OVER THE RIM. OPEN F1 WHILE IT IS THERE AND TYPE 'PRINT'",
        mode: InstrumentMode::VlfRadioArray,
        count: |a| a.progress.watch.rim_prints,
        open: |a| a.campaign.chapter >= 4,
    },
    Activity {
        id: "stranger",
        label: "Measure the Earth (F1)",
        name: "measure the Earth as if you had never heard of it",
        place: "F1. THE RECORDER HAS TAPED THE EARTH EACH TIME IT SHOWED. 'EARTH' OPENS THE TAPE",
        look: "CUT THE TAPE INTO TURNS OF THE RIGHT LENGTH AND SOMETHING STANDS STRAIGHT. THE WIDE COLUMNS AND THE THIN MARKS DON'T AGREE ON THE LENGTH",
        how: "TYPE 'EARTH' AND SLIDE THE TURN TO 24.84 HOURS, WHERE THE WIDE COLUMNS STAND STRAIGHT, OR TO 24.00, WHERE THE THIN MARKS DO. THEN PRESS IT STANDS STRAIGHT",
        mode: InstrumentMode::VlfRadioArray,
        count: |a| a.progress.stranger.found() as u32,
        open: |a| a.earth_can_be_read(),
    },
    Activity {
        id: "under",
        label: "Look underground (F8)",
        name: "run Perdix along a line, and see what is under the ground",
        place: "F8. THE GROUND RADAR CAN LOOK STRAIGHT DOWN AS WELL",
        look: "HAVE PERDIX RUN A LINE. A BURIED STONE DRAWS AN ARCH, AND THE WIDTH OF THE ARCH GIVES THE SPEED OF RADIO IN THE SOIL",
        how: "ON F8 PRESS RUN A LINE. CLICK ON THE TOP OF THE ARCH, BEND THE CURVE ONTO IT, AND RECORD THE DEPTH: HALF THE TIME, TIMES THE SPEED",
        mode: InstrumentMode::RoverTelemetry,
        count: |a| a.progress.soundings.count() as u32,
        open: |a| !a.is_off(crate::seventh::RADAR),
    },
    Activity {
        id: "core",
        label: "Find the Moon's heart (F2)",
        name: "lay the deep quakes on top of each other, and listen for the Moon's core",
        place: "F2. THERE IS A DRAWER OF DEEP QUAKES. 'DEEP' OPENS IT",
        look: "LINE UP THE LOUD WAVES AND LEAVE OUT WHAT HAS ANOTHER SHAPE. THEN LOOK ALONG THE SUM FOR THE SAME SHAPE, SMALLER",
        how: "TYPE 'DEEP'. LEAVE OUT 4 AND 7, AND DRAG THE REST UNTIL THEIR LOUD WAVES ARE UNDER THE FIRST. THE ECHO COMES 225 SECONDS LATER: TIMES 4.5, HALVED, TAKEN FROM 837. 'CORE 330'",
        mode: InstrumentMode::Seismometer,
        count: |a| a.progress.core.found as u32,
        open: |a| a.progress.core.is_full() && !a.progress.core.found,
    },
    Activity {
        id: "air",
        label: "Sniff the air (F2)",
        name: "find out what the Moon has for air, and how much of it is yours",
        place: "F2, BY NIGHT. THERE IS A SNIFFER OUTSIDE. 'SNIFF' SHOWS WHAT IT HAS CAUGHT",
        look: "EVERY PEAK IS A GAS, AND ITS WEIGHT SAYS WHICH. SOME OF THEM COME AFTER THE KETTLE, OR AFTER THE DOOR",
        how: "TYPE 'SNIFF', BY NIGHT ('SUN NIGHT'). GIVE IT TEN MINUTES OR A NIGHT'S SLEEP. 'SNIFF 4 HELIUM', 'SNIFF 20 NEON', 'SNIFF 40 ARGON'. ADD UP THOSE THREE NUMBERS, LEAVE OUT 18 AND 28, AND TYPE 'AIR' AND THE SUM",
        mode: InstrumentMode::Seismometer,
        count: |a| a.progress.air.total_k.is_some() as u32,
        open: |a| a.progress.air.is_waiting(),
    },
    Activity {
        id: "overnight",
        label: "Listen all night (SH F1)",
        name: "leave an instrument on one star all night, and read what it heard",
        place: "THE ATLAS (SHIFT+F1), OR F3, AND THEN YOUR BUNK",
        look: "SOME THINGS TAKE LONGER THAN A SHIFT. LEAVE THE ARRAY ON ONE OF YOUR PULSARS AND SLEEP",
        how: "TYPE 'OVERNIGHT' WITH THE NAME OF A PULSAR YOU HAVE FOUND, AND THEN 'REST'. IN THE MORNING COUNT THE PEAKS THAT STAND CLEAR OF THE DASHED LINE",
        mode: InstrumentMode::PulsarAtlas,
        count: |a| a.progress.looks.answered() as u32,
        open: |a| a.progress.rest.offered && a.has_a_long_look(),
    },
    Activity {
        id: "records",
        label: "Read STATION",
        name: "read all four pages of the station's records",
        place: "THE ARCHIVE (SHIFT+F3). THE STATION KEEPS ITS OWN RECORDS",
        look: "THERE ARE FOUR PAGES. READ THEM ALL",
        how: "TYPE 'STATION' AND READ ALL FOUR PAGES: ROSTER, UPKEEP, STORES AND AIRLOCK",
        mode: InstrumentMode::Archive,
        count: |a| a.progress.watch.records_read,
        open: |_| true,
    },
    // It may be a long wait for one, so it counts but is never suggested either.
    Activity {
        id: "shock",
        label: "Race a storm (F1)",
        name: "say when a proton storm will come",
        place: "F1, BY DAY, AFTER A FLARE",
        look: "A NOTE FALLS DOWN THE BAND. HOW FAST IT FALLS SAYS HOW FAST THE SHOCK IS",
        how: "BY DAY, WAIT FOR A FLARE. TYPE 'SHOCK', LAY THE CURVE ON THE HUM, AND DIVIDE 150 MILLION km BY THE SPEED AND BY 3600",
        mode: InstrumentMode::VlfRadioArray,
        count: |a| a.progress.shock.called,
        open: |_| false,
    },
    // It takes the relay away for minutes, so it counts but is never the one suggested.
    Activity {
        id: "eclipse",
        label: "Sit through an eclipse",
        name: "sit through an eclipse",
        place: "F2, WHEN THE EARTH'S SHADOW COMES",
        look: "THE GROUND COOLS, AND CRACKS",
        how: "TYPE 'SUN ECLIPSE' AND OPEN F2",
        mode: InstrumentMode::Seismometer,
        count: |a| a.progress.eclipse.seen,
        open: |_| false,
    },
];

/// What suits each watch best, for a player who hasn't done it yet.
fn first_choices(after: u8) -> &'static [&'static str] {
    match after {
        1 => &["pulsar", "find", "planet", "letter"],
        2 => &["sunrise", "planet", "jupiter", "letter"],
        3 => &["timing", "burst", "under", "core", "shield", "find", "polar"],
        _ => &["polar", "core", "air", "shield", "stranger", "rim", "records", "jupiter"],
    }
}

fn activity(id: &str) -> Option<&'static Activity> {
    ACTIVITIES.iter().find(|x| x.id == id)
}

/// The chapter is finished and the next hasn't begun.
fn between(c: &CampaignManager) -> bool {
    !c.campaign_complete && (1..=4).contains(&c.chapter) && c.chapter_completed[c.chapter as usize - 1]
}

/// Older saves can look as if they were between chapters, but have no watch.
pub fn is_on(c: &CampaignManager, w: &Watch) -> bool {
    between(c) && w.after == c.chapter
}

fn card(after: u8, offers: &[String]) -> Card {
    let (title, first, second) = match after {
        1 => (
            "Nobody is asking",
            "Earth has what it wanted, and now it has gone to lunch. There is nothing in the tray.",
            "Marit used to say that the station only starts to talk to you when you stop giving it orders. You have the whole sky, a rover and a kettle.",
        ),
        2 => (
            "After the dip",
            "Somebody on Earth is showing your plot to somebody else. It will take them a while to believe it.",
            "Until they do, the instruments are yours. The work you were sent for is one corner of what they can hear.",
        ),
        3 => (
            "It goes on ticking",
            "You have told them. They haven't said anything back, which isn't like them.",
            "The ticking doesn't need you to watch it. Listen to something that behaves the way it should, for comparison.",
        ),
        _ => (
            "Before you look any closer",
            "Node 2 is back. The false frames are in their folder. No new orders have come, and you begin to think that none will.",
            "Whatever is under the ticking has waited a long time, and it can wait for one more watch. Get to know the place it chose.",
        ),
    };
    let names: Vec<&str> = offers.iter().filter_map(|id| activity(id)).map(|x| x.name).collect();
    let list = format!("You could {}. Any two will do, or anything else you find to measure.", names.join("; or "));
    Card::new("A QUIET WATCH", title, &[first, second, &list], "LOOK AROUND")
}

impl LunarTerminalApp {
    pub fn on_quiet_watch(&self) -> bool {
        is_on(&self.campaign, &self.progress.watch)
    }

    fn choose_offers(&self) -> Vec<String> {
        let first = first_choices(self.campaign.chapter);
        let rest = ACTIVITIES.iter().map(|x| x.id).filter(|id| !first.contains(id));
        let mut open: Vec<_> = first.iter().copied().chain(rest).filter_map(activity).filter(|x| (x.open)(self)).collect();
        // What is new to the player comes first. The sort keeps the order otherwise.
        open.sort_by_key(|x| (x.count)(self) > 0);
        open.iter().take(OFFERED).map(|x| x.id.to_string()).collect()
    }

    pub(crate) fn update_watch(&mut self, dt: f32) {
        if !between(&self.campaign) {
            return;
        }
        if !self.on_quiet_watch() {
            let offers = self.choose_offers();
            let before = ACTIVITIES.iter().map(|x| (x.id.to_string(), (x.count)(self))).collect();
            let mut card = card(self.campaign.chapter, &offers);
            let mut modes = crate::covers::wanted(self.campaign.chapter, true).to_vec();
            // Whatever is suggested has to be in sight.
            modes.extend(offers.iter().filter_map(|id| activity(id)).map(|x| x.mode));
            card.body.extend(self.uncover_all(&modes));
            self.card = Some(card);
            let w = &mut self.progress.watch;
            w.after = self.campaign.chapter;
            (w.offers, w.before) = (offers, before);
            w.done.clear();
            w.rested_sec = 0.0;
            w.pages = 0;
            self.push_log("STATION: A QUIET WATCH. EARTH HAS NOTHING FOR YOU. DO ANY TWO THINGS YOU LIKE");
            self.autosave();
            return;
        }
        for x in ACTIVITIES {
            let w = &self.progress.watch;
            let new = !w.done.iter().any(|d| d == x.id) && (x.count)(self) > w.before.get(x.id).copied().unwrap_or(0);
            if !new {
                continue;
            }
            self.progress.watch.done.push(x.id.into());
            if self.progress.watch.done.len() == ENOUGH {
                self.audio_bridge.trigger_cue(UiSoundCue::ConfirmAck);
                self.notify("QUIET WATCH", "That's two. Something will come before long", BLUE);
            }
        }
        if self.progress.watch.done.len() < ENOUGH {
            return;
        }
        // Not in the middle of something.
        if self.progress.timing.session.is_some() || self.progress.bursts.held.is_some() || self.progress.eclipse.running() {
            return;
        }
        self.progress.watch.rested_sec += dt;
        if self.progress.watch.rested_sec >= REST_SEC {
            self.campaign.chapter += 1;
        }
    }

    pub(crate) fn watch_objectives(&self) -> Vec<(String, bool)> {
        let w = &self.progress.watch;
        let is_done = |id: &str| w.done.iter().any(|d| d == id);
        if w.done.len() >= ENOUGH {
            return w.done.iter().filter_map(|id| activity(id)).map(|x| (x.label.into(), true)).collect();
        }
        let extra = w.done.iter().filter(|d| !w.offers.contains(d));
        w.offers.iter().chain(extra).filter_map(|id| activity(id)).map(|x| (x.label.into(), is_done(x.id))).collect()
    }

    /// The thing to do that is on the screen, if there is one, or else the next.
    fn watch_next(&self) -> Option<&'static Activity> {
        let w = &self.progress.watch;
        if w.done.len() >= ENOUGH {
            return None;
        }
        let left: Vec<_> = w.offers.iter().filter(|id| !w.done.contains(id)).filter_map(|id| activity(id)).collect();
        left.iter().find(|x| x.mode == self.inst.mode).or(left.first()).copied()
    }

    pub(crate) fn watch_hint(&self) -> String {
        self.watch_next().map_or("NOTHING TO DO BUT LISTEN. THE NEXT ORDER IS NOT FAR OFF", |x| x.how).into()
    }

    pub(crate) fn watch_nudge(&self) -> Option<Nudge> {
        let after = self.progress.watch.after;
        self.watch_next().map(|x| Nudge { about: format!("watch {after} {}", x.id), place: x.place, look: x.look })
    }

    /// Something has just been put on paper.
    pub(crate) fn watch_notes_print(&mut self) {
        match self.inst.mode {
            InstrumentMode::PolarizationScope if self.fold.is_locked() => self.progress.watch.polar_prints += 1,
            InstrumentMode::VlfRadioArray if self.earth_leak() > 0.2 => self.progress.watch.rim_prints += 1,
            _ => {}
        }
    }

    /// Page number `page` of the station's records has just been opened.
    pub(crate) fn watch_notes_page(&mut self, page: usize) {
        let w = &mut self.progress.watch;
        w.pages |= 1 << page;
        if w.pages == 0b1111 {
            w.pages = 0;
            w.records_read += 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn everything_offered_exists() {
        for after in 1..=4 {
            assert!(first_choices(after).iter().all(|id| activity(id).is_some()), "watch {after}");
        }
    }
}
