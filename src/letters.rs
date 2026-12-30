//! Letters from the operator's sister, and the three things there are to write back each time.
//! Later letters remember what was said.

use crate::app::LunarTerminalApp;
use crate::audio::UiSoundCue;
use crate::message::Ending;
use crate::screens::ArchiveTab;
use crate::theme::*;
use crate::types::InstrumentMode;
use crate::weather::Phase;
use eframe::egui::{self, Rect, Vec2};
use serde::{Deserialize, Serialize};

/// Seconds of play between the reason for a letter and the letter.
const POST_SEC: f64 = 45.0;
/// From a reply to the next letter, and from a letter that gets no reply.
const AFTER_REPLY_SEC: f64 = 150.0;
const NO_REPLY_SEC: f64 = 600.0;

struct Letter {
    subject: &'static str,
    due: fn(&LunarTerminalApp) -> bool,
    replies: [&'static str; 3],
    /// Shown under it, when it is about something the player can do.
    note: &'static str,
}

const LETTERS: [Letter; 7] = [
    Letter {
        subject: "Is this on",
        due: |a| a.campaign.chapter_completed[0],
        replies: [
            "It hisses, all night. After a day you stop hearing it, like the sea.",
            "It sounds like nothing. That's what the place is for.",
            "Mostly it sounds like the kettle.",
        ],
        note: "",
    },
    Letter {
        subject: "Dad and the dent",
        due: |a| a.campaign.chapter_completed[1],
        replies: [
            "Tell him it's the oldest thing I've ever looked at. It was dark, and then there were stars, and that's the dark part.",
            "Tell him it's a good dent.",
            "Tell him I miss him. The dent can wait.",
        ],
        note: "",
    },
    Letter {
        subject: "The greenhouse",
        due: |a| a.anomaly.stage >= 1,
        replies: [
            "There's something ticking. I'm not supposed to tell you. It doesn't frighten me.",
            "I can't say. If I could, you'd like it.",
            "I'm fine. The nights are long, that's all.",
        ],
        note: "",
    },
    Letter {
        subject: "A game for not sleeping",
        due: |a| a.progress.message.read[0],
        replies: [
            "Yes. Straight away.",
            "I'd listen for a while first.",
            "I'd go and fetch everybody.",
        ],
        note: "",
    },
    Letter {
        subject: "The plant is asking",
        due: |a| a.progress.message.ending.is_some(),
        replies: [
            "When there's somebody patient to take the chair.",
            "Not yet. I'd be leaving somebody on their own.",
            "Soon. Keep the plant alive.",
        ],
        note: "",
    },
    Letter {
        subject: "Folding chairs",
        due: |a| a.progress.message.ending.is_some(),
        replies: [
            "Nothing. I'm on the other side. I'll be the only person who can't see it.",
            "I'll hear it. When the light goes, the ground ticks.",
            "Tell Pia to wave. I'll put the kettle on at the same moment.",
        ],
        note: "SUN ECLIPSE brings the next eclipse round.",
    },
    Letter {
        subject: "Whoever's in",
        due: |a| a.progress.eclipse.seen > a.progress.letters.eclipses_then,
        replies: [
            "I felt it. Tell her thank you.",
            "Come and see for yourself, one day. There's a second mug.",
            "Tell her to knock, and then count to thirteen.",
        ],
        note: "",
    },
];

/// The last post before the relay goes off. It comes all at once, whatever else has been written.
struct Post {
    from: &'static str,
    subject: &'static str,
    body: &'static str,
    replies: &'static [&'static str],
    /// What the logbook calls the sender.
    who: &'static str,
}

/// How many come together before the relay goes off. The others wait for chapters 9 and 10.
const TOGETHER: usize = 2;
const WREN: usize = 2;
const RUZA: usize = 3;

const LAST_POST: [Post; 4] = [
    Post {
        from: "Your sister, Earth",
        subject: "How to leave a light on",
        body: "The office rang. It was a different man, less polite, and I liked him better. He says there's one more post, and then nothing for twenty-three days, and that it was your idea.\n\nI won't ask.\n\nPia will, though. She wants to know how you leave a light on for somebody, if you haven't got any windows.\n\nIlse",
        replies: &[
            "You switch everything off. Up here it comes to the same thing.",
            "You put out a second mug.",
            "You sit still, and you don't make them ask twice.",
        ],
        who: "Ilse",
    },
    Post {
        from: "Dov Kessler, engineering, with a page enclosed",
        subject: "He wasn't lost",
        body: "I found Tomas. He hadn't been lost. He's eighty-one and lives beside an estuary, and in all this time nobody had thought to ask him anything. He wrote you two pages at the kitchen table while I did the washing up. I've put the second in its own envelope. He says that you'll know when.\n\nD.K.\n\n\nThey'll have told you I sat out there with my radio off because I was odd.\n\nA suit radio hisses. I thought, if I can hear it, so can they.\n\nT.W.",
        replies: &[],
        who: "Dov, with a page of Wren's",
    },
    Post {
        from: "Tomas Wren, in an envelope of its own",
        subject: "The second page",
        body: "You'll have found my mast. I cut the bolts for it, and I'm still proud of them.\n\nI didn't cut the plate. It was there when I went looking for level ground, under a finger's depth of dust, and you'll know by now how long dust takes. I put it in my report. It came back marked DEBRIS, and not long after that so did I.\n\nI left my chart underneath because that is where one leaves a key.\n\nI counted the holes along the short side once, and got seventeen. I never troubled to count the long side. You may laugh.\n\nT.W.\n\n\nYou don't laugh. You are thinking of what is standing on that plate now.",
        replies: &[],
        who: "Tomas Wren",
    },
    Post {
        from: "Ruza Tamm, Earth. On top of twenty-three days of post",
        subject: "Well?",
        body: "Well? Who was it?\n\nR.T.",
        replies: &["Somebody patient.", "I can't say. If I could, you'd like it.", "Whoever's step it is. They wiped their feet."],
        who: "Ruza Tamm",
    },
];

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Received {
    pub read: bool,
    pub reply: Option<u8>,
    /// It came long after it was written.
    pub late: bool,
    /// Which of `ASIDES` is in it, if any.
    pub aside: String,
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Letters {
    pub received: Vec<Received>,
    /// The last post, once it has come.
    posts: Vec<Received>,
    /// Play time when the next one had its reason, and when the last one was read or answered.
    due_since: Option<f64>,
    last_at: f64,
    /// Eclipses already seen when the invitation came.
    eclipses_then: u32,
}

impl Letters {
    pub fn unread(&self) -> bool {
        self.received.iter().any(|r| !r.read) || self.last_post_unread()
    }

    pub fn replies_sent(&self) -> u32 {
        self.received.iter().chain(&self.posts).filter(|r| r.reply.is_some()).count() as u32
    }

    pub fn count(&self) -> usize {
        self.received.len() + self.posts.len()
    }

    pub fn last_post_unread(&self) -> bool {
        self.posts.iter().any(|r| !r.read)
    }

    /// The letter with the tooth in it.
    pub fn tooth_read(&self) -> bool {
        self.received.get(2).is_some_and(|r| r.read)
    }

    pub fn second_page_read(&self) -> bool {
        self.posts.get(WREN).is_some_and(|r| r.read)
    }

    pub fn ruza_answered(&self) -> bool {
        self.posts.get(RUZA).is_some_and(|r| r.reply.is_some())
    }

    /// Letters are numbered in order, with the last post after all of them.
    fn get_mut(&mut self, n: usize) -> Option<&mut Received> {
        if n < LETTERS.len() { self.received.get_mut(n) } else { self.posts.get_mut(n - LETTERS.len()) }
    }

    fn reply_to(&self, n: usize) -> Option<u8> {
        self.received.get(n).and_then(|r| r.reply)
    }

    /// Number, sender and subject, and reply of each letter so far.
    pub fn for_the_log(&self) -> impl Iterator<Item = (usize, String, Option<&'static str>)> + '_ {
        let posts = self.posts.iter().zip(&LAST_POST).enumerate().map(|(k, (r, p))| {
            (LETTERS.len() + k, format!("{}: {}", p.who, p.subject), r.reply.and_then(|i| p.replies.get(i as usize).copied()))
        });
        self.received
            .iter()
            .zip(&LETTERS)
            .enumerate()
            .map(|(n, (r, l))| (n, format!("Ilse: {}", l.subject), r.reply.and_then(|k| l.replies.get(k as usize).copied())))
            .chain(posts)
    }
}

/// Something Ilse has heard about: what the player measured, for its own sake.
struct Aside {
    id: &'static str,
    heard: fn(&LunarTerminalApp) -> bool,
    text: &'static str,
}

/// Each is mentioned once, at most one to a letter, the first of these first.
const ASIDES: &[Aside] = &[
    Aside {
        id: "silent",
        heard: |a| !a.progress.shields.silent.is_empty(),
        text: "You were in the paper, by the way. A small piece, near the crossword: OPERATOR HEARS NOTHING FROM DISTANT WORLD. Pia thinks that's rude of it. I said perhaps it was talking the whole time, with the door shut.",
    },
    Aside {
        id: "stranger",
        heard: |a| a.progress.stranger.answer.is_some(),
        text: "The office let us see your report on the Earth. Dad has checked it, and says it's fair. Pia read the last line out loud, IS ANYBODY HOME, and then went to the window and shouted that we were.",
    },
    Aside {
        id: "jupiter",
        heard: |a| !a.progress.jupiter.recorded.is_empty(),
        text: "Dad has read that you can say when there'll be a storm on Jupiter. He'd like you to do Saturday, for the washing.",
    },
    Aside {
        id: "shock",
        heard: |a| a.progress.shock.called > 0,
        text: "They told us that you knew when the storm would come, to the hour, because you'd heard it leave. Dad says his knee does that. Pia has asked for the knee to be tested.",
    },
    Aside {
        id: "burst",
        heard: |a| !a.progress.bursts.caught.is_empty(),
        text: "The office played us that flash you caught. It's over before you've noticed. Pia asked how long it had been on its way, and I told her, and she made us all stand up and hear it again properly.",
    },
    Aside {
        id: "field",
        heard: |a| !a.progress.shields.measured.is_empty(),
        text: "Pia has found out that one of your planets has a north. She wants to know who told it.",
    },
    Aside {
        id: "core",
        heard: |a| a.progress.core.found,
        text: "Dad says that you've found the Moon's heart, and that it's small, and still warm. He told it to the whole bus. He's been very gentle with everybody since.",
    },
    Aside {
        id: "air",
        heard: |a| a.progress.air.total_k.is_some(),
        text: "They say that you've counted the air, and that there is hardly any, and that some of it was your tea. Pia has asked me to ask you to open a window.",
    },
    Aside {
        id: "farside",
        heard: |a| a.progress.looks.warm.len() + a.progress.looks.cool.len() > 0,
        text: "You wrote that you tell how warm a world is by what goes missing when it's out of sight. I read that twice. Then I went and turned the heating down in your room, and then I went and turned it up again.",
    },
    Aside {
        id: "fingerprint",
        heard: |a| !a.progress.looks.shapes.is_empty(),
        text: "Pia has inked all our thumbs, on account of your star having a fingerprint. Dad's won't come off. He says that he has no plans to commit anything.",
    },
    Aside {
        id: "rest",
        heard: |a| a.progress.rest.nights > 0,
        text: "Dad asks every time whether you're sleeping. There was a line in your log this week that only said that you had, and he read it out at breakfast as if it were the best thing you've found up there.",
    },
    Aside {
        id: "under",
        heard: |a| a.progress.soundings.count() > 0,
        text: "Pia hears that you've found a stone nobody has ever seen, and left it where it was. She has buried one in the garden to even things up. She won't say where.",
    },
    Aside {
        id: "planet",
        heard: |a| !a.progress.planets.is_empty(),
        text: "I hear you've measured a planet by its shadow. Pia has been round the garden with a ruler. The shed is bigger than we thought.",
    },
    Aside {
        id: "timing",
        heard: |a| a.progress.timing.stars_finished() > 0,
        text: "Pia asked how anybody can tell that a star is running late. I said you look at it, and write it down, and look again. She has started on the kitchen clock. It's losing.",
    },
    Aside {
        id: "pulsar",
        heard: |a| !a.progress.pulsars.is_empty(),
        text: "I looked up one of those lighthouse stars of yours. You can't see it from here, not without a dish. I went out and looked at where it is anyway.",
    },
];

/// What letter `n` says, given what has been written back so far.
pub(crate) fn body(a: &LunarTerminalApp, n: usize) -> String {
    let text = letter(a, n);
    let told = a.progress.letters.received.get(n).map_or("", |r| r.aside.as_str());
    match (ASIDES.iter().find(|x| x.id == told), text.strip_suffix("\n\nIlse")) {
        (Some(aside), Some(rest)) => format!("{rest}\n\n{}\n\nIlse", aside.text),
        _ => text,
    }
}

fn letter(a: &LunarTerminalApp, n: usize) -> String {
    let before = |k: usize| a.progress.letters.reply_to(k);
    // One of four openings: for each reply to the letter before, and for none
    let pick = |k: usize, by: [&'static str; 3], none: &'static str| before(k).and_then(|r| by.get(r as usize).copied()).unwrap_or(none);
    match n {
        0 => "They gave me an address that is mostly numbers, and said letters go up when the satellite does. So: hello. Is this on?\n\nI've moved into your flat, as agreed. The plant by the window is alive. The other plant we don't discuss.\n\nPia turned seven, and you missed it by four days. She told her class that you live on the back of the Moon, and they didn't believe her. So she has a question, and she wants the answer in writing. What does it sound like up there?\n\nIlse".into(),
        1 => format!(
            "{}\n\nIt was on the news that the far side had found something from before there were stars. They showed a line with a dent in it. Dad rang to ask whether it was a good dent, and I said I'd find out.\n\nHe's very proud. He'd like to know what of.\n\nIlse",
            pick(
                0,
                [
                    "Pia held a shell to her ear all through dinner. She says she can hear you.",
                    "Pia wrote NOTHING in her book, in capitals, and it came home from school with a question mark on it. She says her teacher has obviously never been anywhere.",
                    "Pia has told everyone that you look after the kettle, and the telescope looks after itself.",
                ],
                "You didn't answer the last one. I told Pia the satellite ate it. She's cross with the satellite.",
            )
        ),
        2 => format!(
            "{}\n\nI can tell when you're leaving something out. You did it the summer you broke the greenhouse. You were so polite for a week that Mum took your temperature.\n\nYou've gone polite again. Is there something up there? If you can't say, you can say that you can't say.\n\nPia has lost a tooth. She'd like it put in your log, because she has heard that it's an official document.\n\nIlse",
            pick(
                1,
                [
                    "Dad has explained the dark to the man at the garage, the dentist, and the dentist's next patient. He's got it nearly right.",
                    "Dad says 'good dent' about everything now. Mainly the car.",
                    "Dad read your letter standing up. Then he went to look for something in the shed, and was gone an hour.",
                ],
                "Dad has decided by himself that it was a good dent. He'd still like to hear it from you.",
            )
        ),
        3 => format!(
            "{}\n\nPia can't sleep, so we've made up a game. One of us knocks on the wall between our rooms, and the other one knocks back. That's all. That's the whole game. She's usually asleep by the fourth.\n\nLast night I lay there afterwards with my hand on the wall, and I thought: what if I didn't know who it was? If something knocked, and you had no idea who, would you knock back?\n\nIlse",
            pick(
                2,
                [
                    "I haven't told anyone, and I'd like that noted. I've been going about for days like somebody carrying a very full bowl of soup. Pia asked me why I was tapping on the table.",
                    "'If I could, you'd like it.' I've been living off that for a week.",
                    "You said you were fine, so I rang the office, and a very polite man told me you were fine. So now I'm worried.",
                ],
                "You haven't written. A very polite man at the office says that you're busy. He said it as if it were good news.",
            )
        ),
        4 => format!(
            "{}\n\n{}\n\nWhen are you coming home? I'm not asking for Dad. I'm asking because of the plant. And Pia's new tooth is in. It's too big for her, and she's growing up to it as fast as she can.\n\nIlse",
            match a.progress.message.ending {
                Some(Ending::Share) => "You told EVERYONE. It was on every channel there is. We all went and stood in the car park behind the supermarket, because it's dark there, and looked at a piece of sky with nothing in it. Then somebody started counting out loud. Two, three, five, seven. It was Pia. I didn't know she knew them. By thirteen there were strangers doing it too.",
                Some(Ending::Listen) => "You're in the newsletter! Page four, 'Equipment fault, Node 2'. Dad has cut it out. I read it twice. I know what you look like when you've decided to leave something alone. You looked like that all through my wedding. So I'll leave it alone too.",
                _ => "Nothing's been on the news. But your last few letters came through all at once, and under them there was a line of static that the office says is nothing. Pia held it up to the window. She says it's a picture, if you fold it right. I said it was a smudge. It isn't a smudge, is it?",
            },
            pick(
                3,
                [
                    "You said you'd knock back straight away. I've thought about that more than you'd expect.",
                    "You said you'd listen for a while first. I've thought about that more than you'd expect.",
                    "You said you'd go and fetch everybody. I've thought about that more than you'd expect.",
                ],
                "You never told me whether you'd knock back. I've decided that was an answer.",
            )
        ),
        5 => format!(
            "{}\n\nThere's an eclipse coming. A proper one, the whole Moon. Pia has worked out that it's our shadow that does it, everybody's, all of us at once, and that it will go right over you. She wants to stand on a box so that hers gets there first. Dad's bringing the folding chairs. (She's seven and a half now, and I'm to tell you that it isn't the same as seven.)\n\nWhat will you see?\n\nIlse",
            pick(
                4,
                [
                    "I've written 'somebody patient' on the fridge, in case one comes by.",
                    "'Somebody.' You wrote 'somebody'. I read it to Dad, and he put the kettle on and didn't say anything, which is how you know.",
                    "I told the plant 'soon'. It has put out a new leaf. It's the kind of plant that holds you to things.",
                ],
                "You didn't say when. That's all right. The plant can wait, and so can I.",
            )
        ),
        _ => format!(
            "{}\n\nIt went the colour of a flowerpot. The whole street was out. For about a minute nobody said anything at all, not even Dad.\n\nThen Pia got down off her box, which she hardly needs any more, and knocked on it. I asked her who that was for. She said, 'Whoever's in.'\n\n{}\n\nIlse",
            pick(
                5,
                [
                    "You said you'd be the only one who couldn't see it, so we described it to you. Out loud, in the direction of the Moon.",
                    "You said the ground would tick, so Pia lay down on the lawn with her ear to it. She says it was the wrong ground.",
                    "She waved. We put the kettle on when you said. I don't know which of us that was for.",
                ],
                "I don't know if you got my last one. We went out and looked anyway.",
            ),
            if a.progress.eclipse.recorded {
                "The copy of your strip came, the one with the ground on it. It's on the wall by her bed. She has drawn a ring round the tick that she says is hers."
            } else {
                "She'd like to know whether you felt it."
            }
        ),
    }
}

impl LunarTerminalApp {
    /// There is a letter to answer, or one on its way.
    pub(crate) fn can_write_home(&self) -> bool {
        let received = &self.progress.letters.received;
        received.last().is_some_and(|r| r.reply.is_none()) || LETTERS.get(received.len()).is_some_and(|l| (l.due)(self))
    }

    pub(crate) fn update_letters(&mut self) {
        let n = self.progress.letters.received.len();
        let Some(next) = LETTERS.get(n) else { return };
        if !(next.due)(self) {
            return;
        }
        let now = self.progress.played_sec;
        let due_since = *self.progress.letters.due_since.get_or_insert(now);
        let rested = match self.progress.letters.received.last() {
            None => true,
            // They don't pile up.
            Some(last) => last.read && now > self.progress.letters.last_at + if last.reply.is_some() { AFTER_REPLY_SEC } else { NO_REPLY_SEC },
        };
        let can_arrive = self.truth.l2_relay_elevation_deg > 4.0
            && self.card.is_none()
            && self.progress.storm.phase == Phase::Clear
            && !self.progress.eclipse.running();
        if now < due_since + POST_SEC || !rested || !can_arrive {
            return;
        }
        let late = n < 4 && self.progress.message.ending.is_some();
        // Not in the first, which is only to see whether this is on, nor in one written long ago.
        let told = |id: &str| self.progress.letters.received.iter().any(|r| r.aside == id);
        let aside = ASIDES.iter().find(|x| n > 0 && !late && !told(x.id) && (x.heard)(self)).map_or("", |x| x.id);
        let l = &mut self.progress.letters;
        l.received.push(Received { late, aside: aside.into(), ..Default::default() });
        l.due_since = None;
        l.eclipses_then = self.progress.eclipse.seen;
        // Not out of the hands of somebody reading another.
        if self.inst.mode != InstrumentMode::Archive || self.archive_tab != ArchiveTab::Letters {
            self.letter_open = n;
        }
        self.audio_bridge.trigger_cue(UiSoundCue::ConfirmAck);
        self.notify("A LETTER FROM HOME", "Ilse has written. It is in the archive", BLUE);
        if late && n == 0 {
            self.push_log("COMMS [PERSONAL]: YOUR MAIL HAS BEEN SITTING AT THE OFFICE. IT COMES IN ORDER, A LITTLE AT A TIME");
        }
        self.push_log("COMMS [PERSONAL]: A LETTER FROM YOUR SISTER. TYPE 'LETTERS' TO READ IT");
    }

    /// Everything that is coming before the relay is switched off.
    pub(crate) fn last_post(&mut self) {
        self.progress.letters.posts = vec![Received::default(); TOGETHER];
        self.letter_open = LETTERS.len();
        self.audio_bridge.trigger_cue(UiSoundCue::ConfirmAck);
        self.notify("THE LAST POST", "Two letters. They are in the archive", BLUE);
        self.push_log("COMMS [PERSONAL]: THE LAST POST IS IN, TWO LETTERS. TYPE 'LETTERS' TO READ THEM");
    }

    /// Puts number `k` of `LAST_POST` on the desk, after those before it.
    fn deliver(&mut self, k: usize) {
        let posts = &mut self.progress.letters.posts;
        posts.resize(k, Received { read: true, ..Default::default() });
        posts.push(Received::default());
        self.letter_open = LETTERS.len() + k;
        self.audio_bridge.trigger_cue(UiSoundCue::ConfirmAck);
    }

    /// Wren's second page, which has been here all the time.
    pub(crate) fn second_envelope(&mut self) {
        self.deliver(WREN);
        self.push_log("DESK: WREN'S SECOND ENVELOPE. TYPE 'LETTERS' TO OPEN IT");
    }

    pub(crate) fn post_after_the_silence(&mut self) {
        self.deliver(RUZA);
        self.notify("THE POST", "Twenty-three days of it. The one on top is from Ruza Tamm", BLUE);
        self.push_log("COMMS [PERSONAL]: TWENTY-THREE DAYS OF POST. THE ONE ON TOP IS FROM RUZA TAMM. TYPE 'LETTERS'");
    }

    pub(crate) fn open_letters(&mut self) {
        self.open_archive(ArchiveTab::Letters);
    }

    fn reply_to_letter(&mut self, n: usize, reply: u8) {
        if let Some(r) = self.progress.letters.get_mut(n) {
            r.reply = Some(reply);
        }
        self.progress.letters.last_at = self.progress.played_sec;
        self.audio_bridge.trigger_cue(UiSoundCue::Keystroke);
        self.push_log("COMMS [PERSONAL]: YOUR LETTER GOES WITH THE NEXT RELAY PASS");
    }

    pub(crate) fn draw_letters(&mut self, ui: &mut egui::Ui, list: Rect, page: Rect) {
        let mut l = ui.new_child(egui::UiBuilder::new().max_rect(list));
        self.draw_archive_switch(&mut l);
        l.label(mono("LETTERS", 11.0, AMBER));
        let count = self.progress.letters.received.len().min(LETTERS.len());
        let posts = self.progress.letters.posts.len().min(LAST_POST.len());
        if count + posts == 0 {
            l.label(prose("Nothing yet. Post comes up with the relay.", 14.0, TEXT));
        }
        let here = (0..count).chain(LETTERS.len()..LETTERS.len() + posts);
        if !here.clone().any(|n| n == self.letter_open) {
            self.letter_open = here.clone().last().unwrap_or(0);
        }
        for n in here {
            let read = self.progress.letters.get_mut(n).is_some_and(|r| r.read);
            let subject = if n < LETTERS.len() { LETTERS[n].subject } else { LAST_POST[n - LETTERS.len()].subject };
            let text = mono(format!("{} {subject}", if read { " " } else { "●" }), 12.0, if read { TEXT } else { AMBER });
            if l.selectable_label(self.letter_open == n, text).clicked() {
                self.letter_open = n;
            }
        }

        let mut r = reading_desk(ui, page);
        let n = self.letter_open;
        let now = self.progress.played_sec;
        let letters = &mut self.progress.letters;
        let Some(open) = letters.get_mut(n) else { return };
        let first_time = !std::mem::replace(&mut open.read, true);
        let letter = open.clone();
        if first_time {
            // The time there is to answer starts now.
            letters.last_at = now;
        }
        let (from, subject, text, replies, note): (_, _, String, &[&str], _) = if n < LETTERS.len() {
            let from = if letter.late { "Your sister, Earth. Held at the office for some weeks" } else { "Your sister, Earth" };
            (from, LETTERS[n].subject, body(self, n), &LETTERS[n].replies, LETTERS[n].note)
        } else {
            let p = &LAST_POST[n - LETTERS.len()];
            (p.from, p.subject, p.body.into(), p.replies, "")
        };
        let too_late = n + 1 < count;
        let mut chosen = None;
        // The replies stay in sight however long the letter is.
        egui::TopBottomPanel::bottom("letter_reply").frame(egui::Frame::none().inner_margin(1.0)).show_separator_line(false).show_inside(&mut r, |ui| {
            let width = ui.available_width().min(640.0);
            ui.add_space(8.0);
            match letter.reply {
                _ if replies.is_empty() => {}
                Some(k) => {
                    ui.label(mono("YOU WROTE BACK", 10.5, DIM));
                    ui.label(prose(replies.get(k as usize).copied().unwrap_or(""), 16.5, AMBER));
                }
                None if too_late => {
                    ui.label(mono("YOU DIDN'T ANSWER THIS ONE", 10.5, DIM));
                }
                None => {
                    ui.label(mono("WRITE BACK", 10.5, DIM));
                    for (k, text) in replies.iter().enumerate() {
                        let picked = ui
                            .scope(|ui| {
                                ui.set_max_width(width);
                                ui.add(egui::Button::new(prose(*text, 15.0, TEXT)).wrap().min_size(Vec2::new(width, 28.0)))
                            })
                            .inner;
                        if picked.clicked() {
                            chosen = Some(k as u8);
                        }
                    }
                }
            }
        });
        egui::ScrollArea::vertical().id_salt(("letter", n)).auto_shrink(false).show(&mut r, |ui| {
            ui.set_max_width(ui.available_width().min(640.0));
            ui.label(mono(from, 11.0, DIM));
            ui.label(prose(subject, 27.0, TEXT));
            ui.add_space(6.0);
            ui.label(prose(text, 16.5, TEXT));
            if !note.is_empty() {
                ui.label(mono(note, 11.0, BLUE));
            }
        });
        if let Some(k) = chosen {
            self.reply_to_letter(n, k);
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub const COUNT: usize = LETTERS.len();

    pub fn first_reply(n: usize) -> &'static str {
        LETTERS[n].replies[0]
    }

    pub fn asides() -> Vec<(&'static str, &'static str)> {
        ASIDES.iter().map(|x| (x.id, x.text)).collect()
    }

    /// Every opening each letter can have.
    pub fn all_versions(a: &mut LunarTerminalApp) -> Vec<String> {
        let mut out = Vec::new();
        for n in 0..COUNT {
            for reply in [None, Some(0), Some(1), Some(2), Some(9)] {
                a.progress.letters.received = vec![Received { read: true, reply, ..Default::default() }; COUNT];
                out.push(body(a, n));
            }
        }
        out
    }
}
