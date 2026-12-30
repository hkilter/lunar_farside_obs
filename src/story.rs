//! The story: chapter cards, the station archive, commendations and endings.

use crate::app::LunarTerminalApp;
use crate::message::{Ending, MessageState};
use crate::finds::FINDS;
use crate::pulsars::ATLAS;
use crate::transit::{PlanetHunt, STARS};
use serde::{Deserialize, Serialize};

/// Everything the player has collected. Saved with the game.
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Progress {
    pub entries: Vec<String>,
    pub unread: Vec<String>,
    pub medals: Vec<String>,
    pub pulsars: Vec<String>,
    /// The atlas pulsar the receiver is set up for.
    pub survey: Option<String>,
    pub planets: Vec<String>,
    pub hunt: PlanetHunt,
    pub message: MessageState,
    /// The last chapter whose opening card was shown.
    pub cards_seen: u8,
    pub played_sec: f64,
    pub finds: Vec<String>,
    pub felt_the_hush: bool,
    pub slept_through_night: bool,
    pub heard_earthquake: bool,
    pub bursts: crate::bursts::BurstLog,
    pub timing: crate::timing::TimingLog,
    pub storm: crate::weather::Storm,
    pub shock: crate::shock::Shocks,
    pub nightly: crate::nightly::Nightly,
    pub incidents: crate::incidents::Incidents,
    pub jupiter: crate::jupiter::Jupiter,
    pub strips: Vec<crate::recorder::Strip>,
    /// Something has been put on paper.
    pub printed: bool,
    pub sixth: crate::sixth::Sixth,
    pub ripples: crate::ripples::Ripples,
    /// The Earth has shown over the rim at least once.
    pub rim_seen: bool,
    pub logbook: crate::logbook::Logbook,
    pub letters: crate::letters::Letters,
    pub eclipse: crate::eclipse::Eclipse,
    pub seventh: crate::seventh::Seventh,
    pub ninth: crate::ninth::Ninth,
    pub echoes: crate::echoes::Echoes,
    pub creaks: crate::creaks::Creaks,
    pub records: crate::station::Records,
    pub watch: crate::watch::Watch,
    pub shields: crate::shields::Shields,
    pub stranger: crate::stranger::Stranger,
    pub soundings: crate::soundings::Soundings,
    pub core: crate::heart::Core,
    pub air: crate::air::Air,
    pub apu: crate::apu::Apu,
    pub rest: crate::rest::Rest,
    pub looks: crate::longlook::Looks,
    pub known: crate::known::Known,
    /// Screens still under a dust cover. None in games begun before there were any.
    pub covers: Vec<crate::types::InstrumentMode>,
}

impl Progress {
    /// The chapter being played after the first five, if one is.
    pub fn late_chapter(&self) -> Option<u8> {
        if self.sixth.running() { Some(6) } else { self.seventh.chapter().or(self.ninth.chapter()) }
    }

    pub fn late_chapters_done(&self) -> u8 {
        use crate::seventh::Stage;
        (self.sixth.stage == crate::sixth::Stage::Done) as u8
            + (self.seventh.stage >= Stage::Dated) as u8
            + (self.seventh.stage == Stage::Quiet) as u8
            + self.ninth.chapters_done()
    }

    /// How many segments the mission strip has.
    pub fn chapters_shown(&self) -> u8 {
        let sixth = if self.sixth.stage > crate::sixth::Stage::Waiting { 6 } else { 5 };
        self.seventh.reached().max(sixth).max(self.ninth.reached())
    }
}

pub struct Card {
    pub kicker: String,
    pub title: String,
    pub body: Vec<String>,
    pub button: &'static str,
}

impl Card {
    pub fn new(kicker: &str, title: &str, body: &[&str], button: &'static str) -> Self {
        Self {
            kicker: kicker.into(),
            title: title.into(),
            body: body.iter().map(|s| s.to_string()).collect(),
            button,
        }
    }
}

/// What the window and the title screen call the game.
pub const GAME_NAME: &str = "A Hole in the Noise";

/// Every nine minutes of play the hiss is smoother for a while. Nothing announces it.
/// Returns how much of the noise is left.
pub fn hush(played_sec: f64) -> f32 {
    const EVERY: f64 = 540.0;
    const LASTS: f64 = 25.0;
    let into = played_sec.rem_euclid(EVERY) - (EVERY - LASTS);
    if into <= 0.0 {
        return 1.0;
    }
    1.0 - 0.7 * (into / LASTS * std::f64::consts::PI).sin().max(0.0) as f32
}

pub fn chapter_name(chapter: u8) -> &'static str {
    match chapter {
        1 => "First Light",
        2 => "Before the Stars",
        3 => "Something Is Ticking",
        4 => "The Wrong Frames",
        6 => "Company",
        7 => "Eleven",
        8 => "Everything Off",
        9 => "The Step",
        10 => "Somebody Patient",
        _ => "The Hole in the Noise",
    }
}

pub fn chapter_card(chapter: u8) -> Card {
    let body: &[&str] = match chapter {
        1 => &[
            "You are the new operator at Daedalus, a radio observatory on the far side of the Moon. The Earth never rises here. Three thousand kilometres of rock keep its noise away, and that is why we built here.",
            "The last operator, Marit Oyelaran, left on yesterday's lander. The kettle is still warm, in a manner of speaking.",
            "First, prove the array works. There is a dead star that ticks every 0.7145 seconds. Find it, and tell Earth you can hear it.",
        ],
        2 => &[
            "Good. The array hears what it should. Now the work it was built for.",
            "Long ago, before any star had lit, the universe was dark and full of cold hydrogen. That gas left a faint dip in the radio sky. It is tens of thousands of times weaker than the Galaxy shining in front of it.",
            "Take the Galaxy away, keep the relay satellite from spoiling the data, and see what is left.",
        ],
        3 => &[
            "Earth has sent you something odd: a patch of sky, and a request not to discuss it on the open channel.",
            "Marit's log mentions it too. She wrote, 'Not a pulsar. Pulsars slow down.'",
            "Find it. Then find out how fast it ticks.",
        ],
        4 => &[
            "Since you locked on, some of the station's own data frames have been arriving damaged. They carry our format, our headers, our counters. But we did not write them.",
            "And Node 2 has gone quiet, out on the north-west arm.",
            "Set one of the false frames aside, and send Perdix, the rover, to look at that mast.",
        ],
        _ => &[
            "The false frames were not an attack. Set end to end, they are an invitation to keep listening.",
            "Under the ticking there is a second layer: long strings of ones and zeros, repeating. Stay locked on the source and the decoder will write them down.",
            "Then the strings have to be folded into pictures. Nobody on Earth can do this for you. The relay is too slow, and, for once, so are they.",
        ],
    };
    Card::new(
        &format!("CHAPTER {chapter}"),
        chapter_name(chapter),
        body,
        if chapter == 1 { "TAKE THE CHAIR" } else { "CONTINUE" },
    )
}

pub fn echo_card() -> Card {
    Card::new(
        "SEVENTY-FIVE SECONDS LATER",
        "It starts again",
        &[
            "At 0.7145 seconds. That is the beat of your calibration star, from your first day here. They have been listening that long.",
            "Between the beats there are three hundred and ninety-one bits. One solid line, then your own picture, come home.",
            "They have added something.",
        ],
        "LOOK",
    )
}

pub fn second_letter_card() -> Card {
    Card::new(
        "FOUR MINUTES LATER",
        "It has more to say",
        &[
            "The ticking is back in its old place, at its old beat, as if nothing had been said.",
            "But the strings under it are new, and they are twice as long as any page so far.",
            "Lock on again. The decoder will write it down.",
        ],
        "LISTEN",
    )
}

/// For a game in which nothing was sent back: the second letter comes all the same, after chapter 6.
pub fn unasked_letter_card() -> Card {
    Card::new(
        "THE PATCH AGAIN",
        "It has more to say",
        &[
            "You never sent it a picture. But you knocked, and it seems that counts.",
            "The strings under the ticking are new, and they are twice as long as any page so far.",
            "Lock on again. The decoder will write it down.",
        ],
        "LISTEN",
    )
}

pub fn ending_card(ending: Ending) -> Card {
    match ending {
        Ending::Answer => Card::new(
            "ENDING: THE ANSWER",
            "You drew them a picture",
            &[
                "Three hundred and ninety-one bits: one solid line, and under it the picture you drew by hand.",
                "The transmitter runs for forty seconds. It is the first deliberate sound ever made from the quietest place we know.",
                "The ticking stops. For the first time since Marit noticed it, that patch of sky is only hiss. You leave the receiver on.",
            ],
            "KEEP OBSERVING",
        ),
        Ending::Listen => Card::new(
            "ENDING: THE LISTENER",
            "You left the silence as it was",
            &[
                "You write a careful report, mark it 'equipment fault, Node 2', and put it in the drawer with Marit's. Hers says the same thing.",
                "There is no reply, because nobody asked a question. But the next night the ticking is a little slower, and a little softer, the way you would speak to someone who has not yet decided to come to the door.",
                "You pour two cups. It is a long night, and the hearing is good.",
            ],
            "KEEP OBSERVING",
        ),
        Ending::Share => Card::new(
            "ENDING: THE OPEN CHANNEL",
            "You told everyone",
            &[
                "Not to one office. To all of them: every dish, every school, every ham radio in every shed. Raw data, three pictures, and how to fold them.",
                "For one evening a great many people stand outside and look at a patch of sky with nothing in it. Somebody in a car park starts counting aloud in primes, and strangers join in.",
                "From the far side you can't see any of it. But on the night side of the Earth, just for an hour, the radio noise drops. They have all stopped to listen.",
            ],
            "KEEP OBSERVING",
        ),
    }
}

pub struct Entry {
    pub id: &'static str,
    pub title: &'static str,
    pub from: &'static str,
    pub body: &'static str,
    pub how: &'static str,
    pub unlocked: fn(&LunarTerminalApp) -> bool,
}

const fn entry(
    id: &'static str,
    title: &'static str,
    from: &'static str,
    how: &'static str,
    body: &'static str,
    unlocked: fn(&LunarTerminalApp) -> bool,
) -> Entry {
    Entry { id, title, from, body, how, unlocked }
}

fn read_page(a: &LunarTerminalApp, page: usize) -> bool {
    a.progress.message.read[page]
}

fn has_find(a: &LunarTerminalApp, id: &str) -> bool {
    a.progress.finds.iter().any(|f| f == id)
}

fn found(a: &LunarTerminalApp, name: &str) -> bool {
    a.progress.pulsars.iter().any(|p| p == name)
}

pub const ENTRIES: &[Entry] = &[
    entry("handover", "Handover note", "Marit Oyelaran, outgoing operator", "Start the game",
        "Welcome. A few things the manual leaves out.\n\nThe array drifts, so turn libration compensation on first thing and don't argue with it. If the detector gets warm, look at the radiators before you look at anything else. Perdix, the rover, will clean them if you ask.\n\nThe relay satellite comes and goes every few minutes. Write your messages while it's down and they'll go out by themselves.\n\nAnd don't play music the first night. Listen to the hiss for a while. You will want to know what it sounds like when it's only hiss.\n\nM.",
        |_| true),
    entry("quiet", "Why it is quiet here", "Station manual, section 1", "Finish chapter 1",
        "Earth is the loudest radio source in this part of the sky: television, radar, phones, power lines, and aurorae that crackle at just the wavelengths we care about.\n\nThe Moon always keeps the same face toward the Earth. From the other face, the Earth never rises. The rock in between blocks everything.\n\nBy agreement between nations this is a protected zone. Nobody transmits here without a reason. It is, as far as anyone can tell, the quietest place humans can reach.",
        |a| a.campaign.chapter_completed[0]),
    entry("perdix", "On the name of the rover", "Dov Kessler, engineering", "Send the rover somewhere",
        "People ask. In the story, Daedalus had a nephew, Perdix, who was cleverer than he was. He invented the saw and the compass. Daedalus threw him off a tower out of jealousy, and a goddess turned him into a partridge on the way down.\n\nA partridge never flies high and never nests in trees. It remembers the fall.\n\nSo: a clever little machine that keeps close to the ground. Be kind to him. He's only got the one set of wheels.\n\nD.K.",
        |a| (a.rover.pos_m[0] - 40.0).abs() > 5.0 || (a.rover.pos_m[1] + 40.0).abs() > 5.0),
    entry("hiss", "Log: the hiss", "Marit Oyelaran, night 3", "Reach chapter 2",
        "You stop hearing it after a day, like the sea. Then one night you hear that you're hearing it.\n\nTonight it was smoother than it should be, for about a minute, right over the array. As if somebody had put a hand on it.\n\nInstrument fault, probably. Logged as instrument fault.",
        |a| a.campaign.chapter >= 2),
    entry("night", "Fourteen days of dark", "Station manual, section 6", "See the Sun set, or try SUN NIGHT",
        "Sunset here takes about an hour, and then it is night for two weeks. The ground falls to minus 170 degrees. The solar panels give nothing, and you live on the isotope generator and whatever is in the batteries. When they run low the auxiliary unit in the porch starts by itself. It burns nothing: it puts hydrogen and oxygen together, and what comes out is power and drinking water.\n\nNew operators dread it. Old ones ask for it. With the Sun below the horizon, its radio bursts are blocked too, and the sky is as still as it will ever be.\n\nYou don't have to count watts. Open your ears.",
        |a| a.progress.slept_through_night),
    entry("darkages", "What the dip means", "Note to the operator from Ruza Tamm, Earth", "Finish chapter 2",
        "You found it. I have shown the plot to four people, and three of them had to sit down.\n\nThat little trough is hydrogen, about a hundred million years after the beginning, cooling in the dark. No stars had formed yet. There was no light of any kind except the fading glow of the start itself.\n\nEverything that ever happened came after that dip. I thought you should know what you were looking at before we bury you in error bars.\n\nR.T.",
        |a| a.campaign.chapter_completed[1]),
    entry("node2", "Log: Node 2", "Marit Oyelaran, night 19", "Detect the anomaly",
        "Node 2 dropped out again. I had Dov's manual open and was about to blame the preamp when I noticed the time.\n\nIt fails every time I point at that empty patch. Not when the dish moves. When it arrives.\n\nI moved off. Node 2 came back. I moved on. It went.\n\nI did this eleven times, like a child with a light switch. Then I had the strong feeling that I was the light switch.",
        |a| a.anomaly.stage >= 1),
    entry("steady", "Log: too steady", "Marit Oyelaran, night 26", "Lock on to the anomaly",
        "Pulsars slow down. Every one of them, always. They're spinning, and they're losing energy, and you can measure it in a week if you are careful.\n\nThis one does not slow down. I've been careful for a month.\n\nThere are two kinds of clock that keep perfect time. One is a clock that nobody has ever built. The other is a clock that someone keeps correcting.",
        |a| a.anomaly.stage >= 2),
    entry("memo", "Not for the open channel", "Ruza Tamm, Earth", "Reach chapter 4",
        "You will have worked out by now that we knew.\n\nMarit reported it as a fault in Node 2. She reported it nine times, very politely, until somebody here read the attachments. By then her rotation was over.\n\nWe sent you because we needed someone to find it who hadn't been told it was there. If you found the same thing, it was real. I'm sorry. It was the only clean experiment we had.\n\nShe asked us to send someone patient.",
        |a| a.campaign.chapter >= 4),
    entry("page1", "Somebody is counting", "Your notes", "Read the first page",
        "2, 3, 5, 7, 11.\n\nIt isn't information. Whoever sent it knows I know this. It's what you do when you knock on a door: you don't say anything with a knock except that a hand did it.",
        |a| read_page(a, 0)),
    entry("page2", "A drawing of my house", "Your notes", "Read the second page",
        "I checked it against the survey map. The arms are the right lengths. The mast they crossed out is the one that is broken.\n\nYou can't see the station from anywhere but straight above, and nothing passes straight above except our own relay.\n\nSo either they are very close, or they can do something with our silence that we do with noise: use it to see by.",
        |a| read_page(a, 1)),
    entry("page3", "The hole in the noise", "Your notes", "Read the third page",
        "We always assumed that if anyone found us it would be because of the racket. A century of radio, leaking out in all directions.\n\nBut everyone must make a racket. The sky is full of it. Think what it looks like from far away: a whole system hissing and crackling, and on one small moon a single round patch where it has been switched off. On purpose.\n\nNothing in nature goes quiet on purpose. We put up a sign that says WE ARE LISTENING, and we wrote it in the only ink that stands out.",
        |a| read_page(a, 2)),
    entry("lgm", "Little Green Men", "Station library", "Find pulsar B1919+21",
        "In 1967 a graduate student, Jocelyn Bell Burnell, was reading a hundred metres of paper chart a week by eye. She found a quarter inch of 'scruff' that came back at the same star time each day. When she ran the recorder fast, it ticked.\n\nFor some weeks nobody could rule out that it was a message. Then she found a second one, in another part of the sky, and that was that: it's unlikely that two lots of little green men would choose the same strange way to call the same planet.\n\nSomebody has underlined the last sentence. In the margin, in Marit's hand: 'Unless.'",
        |a| found(a, "B1919+21")),
    entry("earth", "Home shakes", "Marit Oyelaran, night 8", "Play a real earthquake on F2",
        "They patched the Earth's seismic feed into our vaults, to give us something to calibrate on. The ground here doesn't move with it, of course. It's just a line drawn on a line.\n\nStill. There was a big one tonight, and I watched it roll across all three traces, slow as breathing, and I thought: that is the actual floor of the actual place where everybody is.\n\nI've never felt so far away, or so fond of it.",
        |a| a.progress.heard_earthquake),
    entry("worlds", "Other people's suns", "Station library", "Measure a planet on F3",
        "You never see the planet. You see the star, and then very slightly less of the star, for an hour or two, on a schedule.\n\nFrom that shadow you can get the size of a world. If you are lucky, the thin ring of sunlight that comes through its air will tell you what the air is made of.\n\nWorth remembering which way round it goes. From out there, once a year, somebody could watch the Sun dim by one part in twelve thousand. That's us. That's everyone.",
        |a| !a.progress.planets.is_empty()),
    entry("lighthouses", "The map on the plaque", "Station library", "Find every pulsar in the atlas",
        "In 1972 we bolted a small metal plate to a spacecraft and threw it out of the Solar System. On it is a map to our home, for anyone who finds it. The map has no stars on it, because stars all look alike.\n\nIt has fourteen pulsars, with the beat of each scratched beside it in binary. Anyone who knows those beats can find the one place where they all line up.\n\nYou have now listened to thirteen, and your calibration star makes fourteen. You could find your own way home.",
        |a| a.progress.pulsars.len() == ATLAS.len()),
    entry("hand", "The hand on the hiss", "Your notes", "Type LISTEN when the radio noise falls for no reason",
        "It was there for me, too.\n\nThe noise went down, all of it, evenly, on every channel. Nothing in the station had changed. It stayed like that for about as long as it takes to look in on someone who is asleep. Then it lifted.\n\nI've been trying to write this without the word 'gently', and I can't.\n\nNot logged as an instrument fault.",
        |a| a.progress.felt_the_hush),
    entry("after", "Re: equipment fault", "Marit Oyelaran, Earth", "Finish the story",
        "They let me read your report. It's a good report. Mine were longer and said less.\n\nI go out to the garden most evenings. You can't see the far side from here, obviously. I look at the near side and think, right behind that.\n\nI hope you turned the music on eventually. I hope you turned it off again.\n\nTell me one thing, when the relay's up and nobody is listening. The hand on the hiss. Was it there for you, too?\n\nM.",
        |a| a.progress.message.ending.is_some()),
    entry("scruff", "A second of scruff", "Station library", "Record a fast radio burst",
        "In 2007 Duncan Lorimer gave a student, David Narkevic, six-year-old survey tapes to look through. On one of them was a single flash, a few thousandths of a second long, so bright that it had swamped the receiver.\n\nIts low notes came in late, by exactly the amount that cold gas causes, and by far too much for anything in our Galaxy. Whatever made it had put out in a blink what the Sun does in days, from a place no one could name.\n\nFor years it was the only one, and people wondered about the telescope's microwave oven. Now thousands are known. Most are seen once and never again.",
        |a| !a.progress.bursts.caught.is_empty()),
    entry("rim", "The rim", "Station manual, section 9", "Reach chapter 4 and wait for the Earth",
        "The Moon keeps one face to the Earth, but not perfectly. It nods and shakes its head a little each month. From here the Earth stays hidden, except that at the worst of the rocking its upper edge clears the crater rim by a hair.\n\nThat hair is enough. Shortwave stations bend round the horizon and show up in the band as thin bright lines, always at the same frequencies, and everything else gets noisier for about a minute.\n\nYou can't do anything about it. The readings bar tells you when it is due. Plan the delicate work for between times: timing a pulsar, or waiting for a burst.",
        |a| a.progress.rim_seen),
    entry("protons", "Protons", "Station manual, section 7", "Be warned of a proton storm",
        "A big flare throws out protons that reach the Moon in minutes. By night the whole Moon is in the way. By day there is nothing in the way at all.\n\nThe masts are thin wire and bare electronics. In a storm each one that is up wears out as you watch, and one that wears too far switches itself off until the rover has been to see it.\n\nYou may fold them flat: MASTS STOW. Then they are safe, and you are deaf. The storm does not care which you choose. Whatever you were listening to might.",
        |a| a.progress.storm.seen),
    entry("shock", "The slow part", "Marit Oyelaran, on the back of a storm log", "Say when a proton storm will come, and be right",
        "The manual says minutes, and it's true of the first few. They run ahead. The worst of them ride with the shock, and that takes a day or two, and it hums as it comes.\n\nIn August 1972 one crossed in 14.6 hours. Nobody has seen a faster one. It fell between two Apollo crews: one had been home since April, and the other was still packing for December. People here don't like to do that sum, so I've done it for you. They were lucky.\n\nMy guesses so far: 31 (it was 38). 22 (it was 29). 40 (it was 27, and I was in the bath). After that I stopped guessing and learned to draw the curve.\n\nM.",
        |a| a.progress.shock.called > 0),
    entry("roster", "Commissioning roster", "Station records", "Find the reel of tape",
        "DAEDALUS-01, COMMISSIONING CREW\n\nKessler, D. Engineering.\nTamm, R. Science.\nWren, T. Operations.\n\nThe third line has been struck through, in a different pen. Beside it: 'Reassigned before first light. No handover required.'\n\nThe first operator of record is Oyelaran, M., two years later.",
        |a| has_find(a, "tape")),
    entry("desk", "The other side of the label", "T. Wren", "Fold the old tape the right way",
        "If you can read the picture, you got further than I did. I had it on the desk for nine nights, and I was taken off the roster on the tenth.\n\nThey will tell you nobody asked for the decoder. I asked for it. I drew it on the plans myself the night after the first tick, before I'd told anyone why, and by the time they'd stopped listening to me it was already poured into the floor.\n\nThey could cross out a name. Nobody thought to cross out a desk.\n\nI was going to try twenty-three in the morning.\n\nT.W.",
        |a| a.progress.message.tape_solved),
    entry("wren", "Re: a chair", "Dov Kessler, engineering", "Find everything Wren left behind",
        "So you found Tomas's chair.\n\nHe sat out there six hours a night with the suit radio off. He said the hiss was different in person. It isn't. It can't be, radio doesn't work like that, and I told him so, and then I carried the chair out for him because his hands were full.\n\nThe sixth footing was his as well. He wanted one mast that never moved, pointed at one place. He told me he'd found level ground and that the plate was in, so I never drilled one. I took it that he had.\n\nWhen they sent him home I asked what he'd been waiting for. He said, 'I wasn't waiting. I was keeping it company.'\n\nI should have left the chair where it was. Put it back if you can.\n\nD.K.",
        |a| crate::finds::WREN.iter().all(|id| has_find(a, id))),
    entry("line", "A straight line", "Your notes", "Time the anomaly six times",
        "I timed thirteen dead stars and every one of them is running down. It is the most reliable thing about them.\n\nThen I timed this, and the points lie on a ruler.\n\nA clock that good is not left alone. Something measures it against a better one and nudges it, again and again, and has been doing so for at least as long as Marit and I have been looking. It is being looked after.\n\nI don't know why that is the part that makes it feel like company.",
        |a| a.progress.timing.finished(crate::timing::ANOMALY)),
    entry("planet", "The planet that comes and goes", "Station library", "Time the calibration pulsar six times",
        "A pulsar is such a good clock that a planet shows. As the planet goes round, the star is pulled a little toward us and a little away, and its ticks come early and then late.\n\nThe first planets ever found beyond the Sun were found exactly so, in 1992, around a pulsar called B1257+12. Three of them, one hardly heavier than the Moon.\n\nYour calibration star has a swing too. It has been called a planet, then called noise, then called a planet again. The swing is real. What it means has outlasted two generations of the people arguing about it.",
        |a| a.progress.timing.finished(crate::timing::REFERENCE)),
    entry("quietnight", "Quiet night", "Your notes", "You haven't written this one yet",
        "Quiet night. Moved the array off the patch at 03:10 and back at 03:12.\n\nIt waited.",
        |a| a.progress.incidents.has("note")),
    entry("page4", "Two people", "Your notes", "Read the second letter",
        "They sent the hole in the noise again, and put a second person in it.\n\nThen a map: fourteen lines from one point, no two the same length. I took it for theirs, the way home, drawn from where they are standing.\n\nSo now I have an address I can't read, from someone who drew me standing next to them. I've put it in a drawer, which is what you do with other people's maps.\n\nNobody on Earth has asked what the second letter says. Nobody on Earth knows there is one.",
        |a| a.progress.message.second.read),
    entry("recorder", "Paper", "Station manual, section 4", "Print a chart strip",
        "The recorder is older than the rest of the station and more use than most of it. PRINT puts whatever trace is on the screen on a strip of paper: the fold on F1, a minute and a half of the ground on F2, a planet's orbit on F3.\n\nThe strips hang in the archive, three at a time. Slide them along each other. A screen shows you one moment. Paper will show you two at once, and most of what anybody has ever discovered was the difference.\n\nPlease don't doodle on them.",
        |a| a.progress.printed),
    entry("jove", "The farmhand's car", "Station library", "Forecast a radio storm on Jupiter, in the atlas",
        "Below forty megahertz Jupiter is sometimes the loudest thing in the sky after the Sun. From the ground you can only just hear it, through the hole the Earth's upper air leaves open. From here there is no upper air.\n\nThe storms aren't random. They come when one of three regions faces us and the moon Io is in the right part of its orbit, dragging its current through the field. Anyone with the two angles and a pencil can say when the next one is due.\n\nMarit has written beside this: 'Lovely to have something out there that is only weather.'",
        |a| !a.progress.jupiter.recorded.is_empty()),
    entry("sparemast", "Re: one mast, scrapped", "Dov Kessler, engineering", "Answer the knocking",
        "All right. It wasn't scrap.\n\nTomas asked for six and the budget said five. I built six. I signed the last one out as damaged in transit and put it at the back of the store behind the drill bits, and for one night, before they came for him, it stood on that footing.\n\nI never asked what he heard. He came in at breakfast and washed two cups.\n\nIf you've got as far as looking for it: the bolts are in the left-hand drawer.\n\nD.K.",
        |a| a.progress.sixth.stage >= crate::sixth::Stage::Footing),
    entry("company", "Operator present: yes", "Your notes", "Finish chapter 6",
        "I have stopped logging it as a fault.\n\nIt comes a little closer on the nights I keep the array quiet, and not at all on the nights I don't. I tested that eleven times, like Marit with the light switch, and then I was ashamed of myself and stopped.\n\nWren wrote that he wasn't waiting, he was keeping it company. I had that the wrong way round for a long time.\n\nIf I want to know whether it's there, I KNOCK. It has to be night, and quiet, and it takes its time.\n\nKettle's on.",
        |a| a.progress.sixth.stage == crate::sixth::Stage::Done),
    entry("closer", "Thirteen seconds", "Your notes", "Knock on a quiet night, after chapter 6",
        "One tap. It counted to thirteen first, the way I did.\n\nI locked on to the patch afterwards and printed the fold. The small peak has moved again. Not much. If I hadn't laid the strips together I would have said it was the same.\n\nI've stopped working out the distance. It isn't a distance I'm measuring. It's how long somebody takes to walk over when you've said the door is open.",
        |a| a.progress.sixth.answers >= 1),
    entry("near", "As near as it comes", "Your notes", "Go on knocking",
        "Seven answers. The small peak stands right behind the tall one and hasn't moved since.\n\nI thought it would come all the way. I had the second mug out. But I think this is where it stops: near enough to hear a knuckle on a floor plate, and not so near that anybody has to be frightened.\n\nThat's manners. I have known people with less.\n\nThat is what I think tonight, anyway.",
        |a| a.progress.sixth.answers >= crate::sixth::CLOSEST),
    entry("ripples", "The slow hum", "Station library", "Compare eight timed stars in the atlas",
        "A gravitational wave squeezes space one way while it stretches it the other. A pulsar's ticks crossing it come early or late by a whisker. One star can't show it: stars wander for reasons of their own. But the wave passes us too, and nudges every star's ticks at once, in a pattern that depends only on the angle between them.\n\nSo you time a whole sky of clocks, for years, and compare them two by two.\n\nThe observatories that did it used much faster and steadier pulsars than these. Marit has written in the margin: 'We borrowed the idea. The sky won't mind.'",
        |a| a.progress.ripples.claimed),
    entry("unmoved", "The one that holds still", "Your notes", "Compare the stars, and time the anomaly",
        "I put the patch in with the others, to see how it rides the waves.\n\nIt doesn't. Every star in the sky shivers as the ripple goes by, and the patch ticks on like a ruler.\n\nA good clock couldn't do that. The best clock there could be would still shiver, because the ripple is in the space between. Somebody is correcting for it before it leaves. And the correction is different for every place you might listen from.\n\nSo they aren't only keeping the time. They're keeping it for here.",
        |a| a.progress.ripples.claimed && a.progress.timing.finished(crate::timing::ANOMALY)),
    entry("almanac", "When the near side goes dark", "Station manual, section 8", "Finish chapter 2",
        "At least twice a year the Moon passes through some part of the Earth's shadow, and now and then it goes all the way in. It happens only at full Moon, which here is midnight. You will see nothing.\n\nYou will notice, all the same. The relay runs on sunlight and shuts itself down until it gets some. Messages wait.\n\nThe near side goes from the heat of noon to deep cold in about an hour. The vaults may pick up the rock complaining. Nobody has yet put this on paper.\n\nTotal eclipses can be years apart. For practice, SUN ECLIPSE moves the Sun to the next one.",
        |a| a.campaign.chapter_completed[1]),
    entry("eclipse", "The far side of an eclipse", "Your notes", "Print the ground while an eclipse is total",
        "Half of the Earth was looking at the Moon, and I was the one person standing on the wrong side of it.\n\nThe relay went first. I hadn't noticed how much I count on it until there was nothing to count on. Then the ground began to tick, like a car that has just been parked.\n\nEverybody I know was looking straight at me, with three thousand kilometres of rock in between. I put my hand on the floor plate. It seemed polite.",
        |a| a.progress.eclipse.recorded),
    entry("gap", "The gap in the strip", "Your notes", "Print an eclipse just after the middle of it, once you know of the anomaly",
        "There is a gap in the middle of the strip. The rock was cracking every second or two, and then it wasn't, and then it was again.\n\nRock doesn't stop. I measured the gap against the rules on the paper. Thirteen seconds.\n\nI think that everyone was holding their breath. I can't say who I mean by everyone.",
        |a| a.progress.eclipse.gap_recorded),
    entry("address", "Fourteen lines", "Your notes", "Find out what the second voice's map is for",
        "I had it in a drawer for weeks. A map, and theirs.\n\nThey know these stars better than we do. They know how fast each one is running down, and they wrote every number as it will be, and not as it is. You can only do that for one night at a time. If you want to tell somebody a date, and you've no calendar in common, and no word for tomorrow, it's a very good way.\n\nAnd then the sky over one spot, so there could be no mistake about where.\n\nI've never had an invitation to my own house before.",
        |a| a.progress.seventh.stage >= crate::seventh::Stage::Dated),
    entry("held", "Without being told", "Ruza Tamm, Earth", "Answer DIR-113",
        "You'll notice I haven't asked.\n\nI can hold the lander. I have told them it's a valve, and it will go on being a valve until I hear from you. You may switch off the relay as well, if it would help, but do think about it. Nobody has been that far from a voice before, not on purpose.\n\nWe were told nine times, politely. I should like to do one thing without being told.\n\nR.T.",
        |a| a.progress.seventh.stage >= crate::seventh::Stage::Hum),
    entry("humming", "Humming", "Your notes", "Switch off everything that can be heard on F5",
        "The relay, the beacons, the radar. Each time a line sank, there was a smaller one behind it that I hadn't been able to see.\n\nThe last one was very thin and very steady and came from no direction at all. I went round with a torch. I looked behind things that haven't been moved since Wren.\n\nThere's a clock in the kettle. It has been telling the whole sky the time, and it's four minutes slow.",
        |a| a.progress.seventh.stage == crate::seventh::Stage::Quiet),
    entry("bean", "One bean", "Marit Oyelaran, on the back of a soup packet", "Look after the tin by the bunk",
        "The first green thing on this side of the Moon was a cotton plant. It came in a sealed can, on a lander with nobody in it, and it put out its leaves in January 2019. Then the Sun went down, and nobody had been able to pack it a heater.\n\nI think about it more than is sensible. It didn't know where it was. It had water and a light, so it came up.\n\nI've kept one bean back from the soup. We have a heater, and a lamp, and somebody to forget to water it. I'd have done it myself, but I go home on Thursday, and it isn't fair to start a thing like that and leave.\n\nM.",
        |a| a.progress.rest.has_told("sprout")),
    entry("cantell", "The page they sent back", "Marit Oyelaran, night 31", "Listen to planets on F4",
        "Eleven nights on that big hot one, and not a note.\n\nI wrote NO FIELD in the book. Then I crossed it out, because I didn't know that. Its air is boiling off, and radio doesn't get out through air like that. It could be shouting in there.\n\nSo I wrote CAN'T TELL. Earth sent the page back and asked for a number. I sent them the same page.\n\nYou'll find most of this job is knowing which kind of quiet you are listening to.\n\nM.",
        |a| !a.progress.shields.silent.is_empty()),
    entry("names", "What I call them", "Marit Oyelaran, night 5", "Find three pulsars in the atlas",
        "They have numbers, which is only right. You couldn't run a sky on nicknames.\n\nBut it's a long night, and there is nobody here to mind. The quick one is the Sewing Machine. The slow one is my uncle, who was always just about to say something. There's one I call the Dripping Tap, because I went and checked the tap.\n\nYou'll have your own by now. You needn't tell anyone.\n\nM.",
        |a| a.progress.pulsars.len() >= 3),
    entry("lateness", "Which of us is late", "Marit Oyelaran, night 14", "Time a pulsar in the atlas six times",
        "I had a star that was running early. I was pleased about it for two nights. Then I put my hand on the station clock, and the clock was warm.\n\nSo now I ask that first. Is it the star, or is it me? I set the clock, and look, and set it again, and look. Six times. By the end the star has usually been telling the truth.\n\nIt's a good question to keep by the kettle. It works on people as well.\n\nM.",
        |a| a.progress.timing.stars_finished() >= 1),
    entry("twist", "The way it turns", "Marit Oyelaran, night 17", "Print F4 while locked on to a pulsar",
        "You can hear a pulsar for a week and think of it as a tick. Then you look at it on F4.\n\nThe waves lean, and as the beam comes past, the lean swings over, all in one go, and always the same way. That's the lamp going by. You are seeing which way round the lighthouse is standing.\n\nI put it on paper and hung it over the desk. It isn't useful. Somebody turned to look at me, that's all, and I wanted a picture of it.\n\nM.",
        |a| a.progress.watch.polar_prints > 0),
    entry("street", "A street at night", "Marit Oyelaran, night 24", "Print F1 while the Earth is over the rim",
        "Earth came over the rim for a minute, and I printed it.\n\nYou can't make out a word. It's thin bright lines, each just where somebody agreed to put it, years ago, so as not to talk over the others. I had always thought of it as the racket we came here to get away from.\n\nOn paper it looks like a street with the lights on, seen from a train.\n\nI should have liked to wave.\n\nM.",
        |a| a.progress.watch.rim_prints > 0),
    entry("neighbour", "Report on a neighbour", "Your notes", "Measure the Earth from its radio, on F1",
        "It turns. Its land is in three crowds with water between, one stretch of it a quarter of the way round. Something there keeps hours, by the Sun, and is never late.\n\nThat's the whole report. I read it through as if it were about somebody else. I couldn't have told you from it that they're kind, or that they're tired, or that there's a plant by a window. Only that they get up at the same time every day.\n\nI've thought better of people on less.",
        |a| a.progress.stranger.answer.is_some()),
    entry("goingby", "What they had to go on", "Your notes", "File the report on the Earth, and finish chapter 6",
        "I took out my report on the Earth again tonight.\n\nIt has struck me that somebody else must have one. They'd have had the turning, and the water, and the hours, long before they had anything else. They would have known for certain that there was somebody in.\n\nThey counted to thirteen and knocked all the same. You don't do that to find out whether anybody's home. You do it so that whoever is can decide.",
        |a| a.progress.stranger.answer.is_some() && a.progress.sixth.stage == crate::sixth::Stage::Done),
    entry("core", "Forty years in a drawer", "Station library", "Find the Moon's core, on F2",
        "The Apollo crews left seismometers behind, and they ran until 1977. The tapes were read, and argued over, and put away. Everybody thought there might be a core. Nobody could see one.\n\nIn 2011 two groups took the old recordings out again. The deep quakes come from the same few nests, over and over, and each nest always makes nearly the same mark. So they laid them on top of each other, and there were the echoes: about 330 kilometres from the middle, and liquid on the outside.\n\nNothing had been missing from the tapes. Marit has written beside this: 'Keep everything.'",
        |a| a.progress.core.found),
    entry("ninth", "The one I didn't need", "Your notes", "Wait for the ninth deep quake, which takes a real month, and write on it",
        "I had what I wanted from the drawer a month ago. I kept listening anyway.\n\nWhoever wrote the first three can't have known what they were for. Marit can't, either. She kept two that weren't even from the right place, in case. They weren't being patient, I think. Patient is when you know what's coming.\n\nI wrote my line on the ninth and shut the drawer. It didn't feel like finishing something. It felt like being in the middle of a queue, with somebody in front and somebody behind, and nobody pushing.",
        |a| !a.progress.core.note.is_empty()),
    entry("air", "The nose", "Marit Oyelaran, on the inside of a steel lid", "Count the Moon's own air, on F2",
        "The last Apollo crew left one of these standing on the ground. It was meant to find out what the Moon breathes. For the first weeks, mostly, it found out what Apollo breathes.\n\nOnly the nights were any good. There was helium, and neon, and argon, and the argon did something nobody had asked it to. It started to rise before the Sun did. The Sun was already on the hills over the horizon, you see, and warming the ground, and the atoms had come on ahead, one hop at a time, to where it was still dark.\n\nI sat up a whole night for that. Fourteen days. I wanted to be there when it got up.\n\nM.",
        |a| a.progress.air.total_k.is_some()),
    entry("secondcup", "About one mug", "Your notes", "Find water that isn't the kettle's, when the story is over",
        "I went to the galley and felt the kettle. It was cold. Both mugs were on their hooks, and one of them was wet.\n\nSo they breathe. Or they don't, and have noticed that we do, and that there's a warm thing first, and then a while of nobody saying anything. I can't tell which from here, and I find that I like it better the second way.\n\nI've left the tea where it can be reached.",
        |a| a.progress.air.second_cup),
    entry("bunk", "What the paper does at night", "Station manual, section 9", "Get some sleep. REST, once you are tired",
        "There is a bunk behind the stores. Use it. The recorders don't need you, and the sky will be there.\n\nLook at the paper when you get up. A small quake on Earth is over in a minute, because the ground there is warm and wet and soaks it up. The Moon is cold, dry and cracked, and a quake wanders about in it for the best part of an hour before it fades. That is what the long tails are.\n\nMarit has written beside this: 'It doesn't let go of things easily. I sympathise.'",
        |a| a.progress.rest.nights > 0),
    entry("fingerprint", "Everybody at once", "Marit Oyelaran, night 22", "Leave the array on a pulsar overnight, and count its peaks",
        "I sat and watched one star beat for an hour. No two alike. Tall, short, split down the middle, not there at all. I began to feel sorry for it.\n\nThen I left the array on it and went to bed. In the morning there were twenty thousand of them, one on top of another, and they made a shape as clean as a key. I did it again the next night and it was the same key.\n\nSo it does know who it is. It just can't do it all at once.\n\nI've thought of telling Earth that about their weekly reports.\n\nM.",
        |a| !a.progress.looks.shapes.is_empty()),
    entry("farside", "What goes missing", "Your notes", "Leave the photometer on a planet overnight, and find out how hot it is",
        "To find out how warm a world is, you wait until it goes behind its star, and see what you miss.\n\nIt's hardly anything. A few parts in a thousand, or none. One evening isn't long enough to notice. You have to let it go and come back, go and come back, dozens of times, and add up all the small absences.\n\nI wrote that down for the log and then crossed it out and wrote the number. I'll put it in the next letter to Ilse, instead.",
        |a| a.progress.looks.warm.len() + a.progress.looks.cool.len() > 0),
    entry("slowly", "So as not to", "Your notes", "Sleep at the station twice, after chapter 6",
        "Six marks on last night's paper, in the quiet part. There were six the night before. I had put them down to the pen.\n\nI've measured them now. Twelve minutes apart, then eighteen, then thirty, forty-two, sixty-six. Divide by six, and I know those numbers.\n\nIt was knocking. It took nearly three hours over it.\n\nI tried to think why anybody would knock as slowly as that. Then I remembered Ilse's hall, when Pia was tiny and had only just gone off, and how long it can take a person to close a door.",
        |a| a.progress.rest.visits >= 2),
    entry("oneover", "One on top of another", "Your notes", "Find the Moon's core, and the anomaly",
        "I have been thinking about the nest.\n\nIt says one thing. It says it again next month, exactly as before. If you only heard it once, you'd take it for noise, and you would be right to. It's only when somebody has kept them all, and lines them up, that there is a second thing underneath, very quiet, that was in every one.\n\nThen I looked at the patch, going tick, tick, tick, the same each time, for years.\n\nI don't think it's saying the same thing over because it has nothing else to say.",
        |a| a.progress.core.found && a.anomaly.stage >= 2),
    entry("under", "Looking down", "Station library", "Measure something under the ground, on F8",
        "The first rover on the far side, Yutu-2, came down with the lander Chang'e 4 in January 2019. It carries a radar that points at the ground. As it drove, the echoes were laid side by side, and they showed forty metres of fine soil and buried boulders, in layers.\n\nIt works best in ground that is quite dry, and nowhere is drier.\n\nMarit has written in the margin: 'We all came here to look up. Somebody ought to do the other thing now and then.'",
        |a| a.progress.soundings.count() > 0),
    entry("stairs", "The top one", "Your notes", "Run a line across the plate, when the story is over",
        "I had thought of it as a doorstep, with the door somewhere up there and them a long way from home.\n\nIt goes down. There's one step under it, and one under that, and I stopped there.\n\nSo they hadn't come back to a place where they once sat for a while. It's possible that they never went very far. It's possible we've been the people upstairs all along, walking about in our boots.\n\nI've asked Perdix to go round.",
        |a| a.progress.soundings.steps),
    entry("creaks", "What Apollo 17 heard", "Station library", "Find out what ticks at sunrise",
        "In 1972 the last crew to walk on the Moon left four small microphones in the ground. For eight months, in 1976 and 1977, they were left listening, and they heard thousands of little moonquakes as the ground warmed and cooled.\n\nWhen people went through the tapes again, nearly fifty years later, they found a second kind, regular as an alarm clock, and only in the mornings. They worked out where it came from. It was the bottom half of the spacecraft, still standing where it had been left, stretching in the Sun.\n\nMarit has written in the margin: 'I should think it was glad to be asked.'",
        |a| a.progress.creaks.found),
    entry("latecalls", "The call that came back", "Station library", "Take down the box on shelf 9",
        "In 1927 Jørgen Hals, a wireless amateur near Oslo, was listening to a Dutch shortwave station when he heard each signal come back about three seconds late. A signal that has been right round the Earth is late by a seventh of a second.\n\nHe wrote to Carl Størmer, who studied the aurora. In 1928 they and the people at the station listened together. The echoes came after anything from three seconds to fifteen, and on many nights they didn't come at all.\n\nThere have been a good many explanations since, and none that everybody accepts. In 1960 Ronald Bracewell pointed out that if you wanted somebody to know you were near, and had no words in common, you might begin by giving them back their own.\n\nMarit has written in the margin: 'Which is only manners.'",
        |a| a.progress.echoes.taken),
    entry("easier", "Edith Wren's evening", "Your notes", "Measure the six calls of 1928",
        "She had it on paper, and they told her it was atmospheric.\n\nI think about that scullery. The dots going out, and somebody with all the time there is holding on to them for three seconds, and then five, and then seven. And after that the wait, which was meant for her, and nobody to tell her so.\n\nHer son carried a chair outside and switched his radio off. I used to wonder where he got it from.\n\nI've put the box back on shelf 9. The list doesn't say EMPTY any more. I didn't change it.",
        |a| a.progress.echoes.done),
    entry("doorstep", "What was under the mast", "Your notes", "Put six strips in order, and read what comes next",
        "I worked out the dust. It comes down at about a millimetre in a thousand years, and it lay a finger deep on that plate.\n\nWe hadn't been found. We had looked for the one place where you could be quiet, and somebody had looked for it before us, for the same reason, and sat here, and gone out. They'd left the step. We came along and put up a house around it, and never noticed.\n\nAnd when they came home and there was a light on, they could have walked straight in. They stood outside, all this time, and knocked.\n\nI think that is the best manners I have ever heard of.",
        |a| a.progress.ninth.stage >= crate::ninth::Stage::Lift),
    entry("ladder", "A ladder across the door", "Your notes", "Finish chapter 9",
        "Without the sixth mast there's no echo. I don't know how near they are now, or whether they have thought better of it.\n\nBut you don't leave a ladder across somebody's front door.",
        |a| a.progress.ninth.stage >= crate::ninth::Stage::Last),
    entry("inside", "Who knocks from the inside", "Your notes", "Finish chapter 10",
        "I had my hand out to knock. It was habit by then.\n\nAll that time I'd thought of myself as the one listening at the wall. I had the kettle, and the chair, and the light on. It never crossed my mind that this made me the one who was in.\n\nI've been asked what they were like. I say they were patient, and people nod, as if I had told them nothing.",
        |a| a.progress.ninth.stage == crate::ninth::Stage::Done),
];

pub struct Medal {
    pub id: &'static str,
    pub name: &'static str,
    pub how: &'static str,
    pub earned: fn(&LunarTerminalApp) -> bool,
}

pub const MEDALS: &[Medal] = &[
    Medal { id: "light", name: "First Light", how: "Finish chapter 1", earned: |a| a.campaign.chapter_completed[0] },
    Medal { id: "dawn", name: "Cosmic Archaeologist", how: "Find the dark-ages dip", earned: |a| a.campaign.chapter_completed[1] },
    Medal { id: "contact", name: "Not a Pulsar", how: "Lock on to the anomaly", earned: |a| a.anomaly.stage >= 2 },
    Medal { id: "folder", name: "Paper Folder", how: "Read all three pages", earned: |a| a.progress.message.all_read() },
    Medal { id: "ears3", name: "Good Ears", how: "Find 3 atlas pulsars", earned: |a| a.progress.pulsars.len() >= 3 },
    Medal { id: "ears", name: "Keeper of Lighthouses", how: "Find every atlas pulsar", earned: |a| a.progress.pulsars.len() == ATLAS.len() },
    Medal { id: "world", name: "Shadow Watcher", how: "Measure a planet", earned: |a| !a.progress.planets.is_empty() },
    Medal { id: "worlds", name: "Surveyor of Worlds", how: "Measure every planet", earned: |a| a.progress.planets.len() == STARS.len() },
    Medal { id: "field", name: "Something Turning", how: "Measure a planet's field", earned: |a| !a.progress.shields.measured.is_empty() },
    Medal { id: "neighbour", name: "Next Door", how: "File a report on the Earth", earned: |a| a.progress.stranger.answer.is_some() },
    Medal { id: "night", name: "Night Owl", how: "Lock on to any pulse at night", earned: |a| !a.truth.is_day() && a.fold.is_locked() },
    Medal { id: "rover", name: "Friend of Perdix", how: "Repair Node 2 with the rover", earned: |a| a.inst.array_node_health[2] >= 95.0 },
    Medal { id: "core", name: "Still Warm", how: "Find the heart of the Moon", earned: |a| a.progress.core.found },
    Medal { id: "air", name: "Thin Air", how: "Count the atoms above the ground", earned: |a| a.progress.air.total_k.is_some() },
    Medal { id: "under", name: "Eyes Down", how: "Measure something under the ground", earned: |a| a.progress.soundings.count() > 0 },
    Medal { id: "stairs", name: "The People Upstairs", how: "Run a line where nobody should look", earned: |a| a.progress.soundings.steps },
    Medal { id: "finds", name: "No Stone Unturned", how: "Find everything out there", earned: |a| a.progress.finds.len() == FINDS.len() },
    Medal { id: "echo", name: "Pen Pal", how: "Get an answer", earned: |a| a.progress.message.echo_heard },
    Medal { id: "shift", name: "Long Shift", how: "Spend an hour at the desk", earned: |a| a.progress.played_sec >= 3600.0 },
    Medal { id: "rest", name: "Eight Hours", how: "Get some sleep", earned: |a| a.progress.rest.nights > 0 },
    Medal { id: "shape", name: "Fingerprints", how: "Count a pulsar's peaks overnight", earned: |a| !a.progress.looks.shapes.is_empty() },
    Medal { id: "heat", name: "What Goes Missing", how: "Find out how hot a planet is, or isn't", earned: |a| a.progress.looks.warm.len() + a.progress.looks.cool.len() > 0 },
    Medal { id: "quake", name: "Homesick", how: "Play a real earthquake", earned: |a| a.progress.heard_earthquake },
    Medal { id: "end", name: "Operator of Record", how: "Finish the story", earned: |a| a.progress.message.ending.is_some() },
    Medal { id: "catch", name: "Quick Hands", how: "Record a fast radio burst", earned: |a| !a.progress.bursts.caught.is_empty() },
    Medal { id: "bursts", name: "Far Callers", how: "Record all seven bursts", earned: |a| a.progress.bursts.caught.len() == crate::bursts::BURSTS.len() },
    Medal { id: "timer", name: "Timekeeper", how: "Time a pulsar six times", earned: |a| a.progress.timing.stars_finished() >= 1 },
    Medal { id: "line", name: "Pulsars Slow Down", how: "Time the anomaly six times", earned: |a| a.progress.timing.finished(crate::timing::ANOMALY) },
    Medal { id: "storm", name: "Storm Rider", how: "Hold a lock through a storm", earned: |a| a.progress.storm.ridden },
    Medal { id: "shock", name: "Right on Time", how: "Say when a proton storm will come", earned: |a| a.progress.shock.called > 0 },
    Medal { id: "tape", name: "One Step Further", how: "Fold the old tape", earned: |a| a.progress.message.tape_solved },
    Medal { id: "voices", name: "Two Voices", how: "Read the second letter", earned: |a| a.progress.message.second.read },
    Medal { id: "jove", name: "Weather Forecaster", how: "Forecast a storm on Jupiter", earned: |a| !a.progress.jupiter.recorded.is_empty() },
    Medal { id: "joves", name: "Io's Timetable", how: "Record all three kinds", earned: |a| a.progress.jupiter.recorded.len() == crate::jupiter::REGIONS.len() },
    Medal { id: "ripples", name: "Slow Ripples", how: "Compare eight timed stars", earned: |a| a.progress.ripples.claimed },
    Medal { id: "company", name: "Company", how: "Finish chapter 6", earned: |a| a.progress.sixth.stage == crate::sixth::Stage::Done },
    Medal { id: "eclipse", name: "Wrong Side of the Moon", how: "Print the ground in an eclipse", earned: |a| a.progress.eclipse.recorded },
    Medal { id: "letters", name: "Good Correspondent", how: "Answer three letters", earned: |a| a.progress.letters.received.iter().filter(|r| r.reply.is_some()).count() >= 3 },
    Medal { id: "date", name: "Save the Date", how: "Finish chapter 7", earned: |a| a.progress.seventh.stage >= crate::seventh::Stage::Dated },
    Medal { id: "hum", name: "Lights Out", how: "Finish chapter 8", earned: |a| a.progress.seventh.stage == crate::seventh::Stage::Quiet },
    Medal { id: "step", name: "Good Manners", how: "Finish chapter 9", earned: |a| a.progress.ninth.stage >= crate::ninth::Stage::Last },
    Medal { id: "door", name: "Somebody Patient", how: "Finish chapter 10", earned: |a| a.progress.ninth.stage == crate::ninth::Stage::Done },
    Medal { id: "creaks", name: "Only the House", how: "Find out what ticks at sunrise", earned: |a| a.progress.creaks.found },
    Medal { id: "calls", name: "One Easier", how: "Measure the echoes of 1928", earned: |a| a.progress.echoes.done },
    Medal { id: "list", name: "Night Shift", how: "Finish a night's list", earned: |a| a.progress.nightly.nights >= 1 },
    Medal { id: "run", name: "Keeper of the Log", how: "Three nights running", earned: |a| a.progress.nightly.best >= 3 },
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_are_unique_and_text_is_complete() {
        let unique = |mut ids: Vec<&str>| {
            let n = ids.len();
            ids.sort_unstable();
            ids.dedup();
            ids.len() == n
        };
        assert!(unique(ENTRIES.iter().map(|e| e.id).collect()));
        assert!(unique(MEDALS.iter().map(|m| m.id).collect()));
        for c in 1..=5 {
            assert!(chapter_card(c).body.len() >= 3);
        }
    }
}
