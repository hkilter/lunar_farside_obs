//! HINT gives its answer in three steps: where to look, what to look for, and only then what to type.

use crate::app::LunarTerminalApp;
use crate::campaign::CampaignManager;
use crate::message::PAGE_COUNT;

/// The two steps before the full answer. `about` tells one problem from another.
pub struct Nudge {
    pub about: String,
    pub place: &'static str,
    pub look: &'static str,
}

fn nudge(about: &str, place: &'static str, look: &'static str) -> Option<Nudge> {
    Some(Nudge { about: about.into(), place, look })
}

impl LunarTerminalApp {
    /// What HINT says now. Asking again about the same thing says more.
    pub(crate) fn next_hint(&mut self) -> String {
        let Some(n) = self.nudge() else { return self.hint() };
        let asked = self.hints_given.entry(n.about).or_insert(0);
        *asked += 1;
        match *asked {
            1 => format!("{}. ('HINT' AGAIN SAYS MORE)", n.place),
            2 => format!("{}. ('HINT' AGAIN GIVES THE ANSWER)", n.look),
            _ => self.hint(),
        }
    }

    /// None where the answer is only 'wait', is a riddle already, or can't wait for three questions.
    fn nudge(&self) -> Option<Nudge> {
        if self.creaks_hint().is_some() {
            return nudge("creaks", "SOMETHING IS TICKING, AND THE MAP ON THIS SCREEN KNOWS ROUGHLY WHERE", "ONE CIRCLE FOR EACH VAULT. IT CAN'T BE IN THREE PLACES AT ONCE");
        }
        if self.eclipse_hint().is_some() {
            return None;
        }
        if self.on_quiet_watch() {
            return self.watch_nudge();
        }
        let CampaignManager { chapter, campaign_complete, .. } = self.campaign;
        if campaign_complete {
            return self.late_nudge();
        }
        let relay_order = |i: usize| self.comms.directives[i].received && !self.comms.directives[i].decrypted;
        match chapter {
            2 => nudge("dip", "F7. THE GALAXY IS IN THE WAY, AND SO IS THE RELAY", "THE TWO GALAXY SETTINGS SHOULD LEAVE A FLAT LINE. WHAT CAME IN WHILE THE RELAY WAS UP IS SPOILT"),
            3 if relay_order(1) => nudge("order1", "F11. EARTH HAS SENT SOMETHING", "THE NEW ORDER IS SEALED. OPEN IT"),
            3 if !self.comms.directives[1].decrypted => None,
            3 if self.anomaly.stage == 0 => nudge("search", "THE ORDER ON F11 SAYS WHICH PART OF THE SKY. F5 SAYS WHEN YOU ARE WARM", "AIM INSIDE THE SEARCH AREA AND MOVE A FEW DEGREES AT A TIME. THE SNR ON F5 RISES AS YOU GET CLOSER"),
            3 if self.anomaly.stage == 1 => nudge("tune", "F1. THE SPECTRUM HAS A LINE IN IT THAT WASN'T THERE BEFORE", "TUNE THE RECEIVER TO THAT LINE, LET THE STATION FIND THE BEAT, AND HOLD STILL"),
            3 => nudge("report1", "F11. EARTH IS WAITING TO HEAR ABOUT THIS", "THE ORDER ENDS WITH A CODE TO SEND BACK"),
            4 if self.inspector.quarantined_count == 0 => nudge("frames", "F9. SOME OF THE STATION'S OWN DATA ISN'T ITS OWN", "A FALSE FRAME HAS A CHECKSUM THAT DOESN'T FIT. SET ONE ASIDE BY ITS NUMBER"),
            4 if self.inst.array_node_health[2] < 95.0 => nudge("node2", "F8. NODE 2 NEEDS A VISIT", "PERDIX HAS TO BE STANDING AT THE MAST, OUT ON THE NORTH-WEST ARM, BEFORE HE CAN MEND IT"),
            4 => nudge("report2", "F11. THERE IS AN ORDER TO READ AND TO ANSWER", "OPEN THE SEALED ORDER. IT ENDS WITH A CODE TO SEND BACK"),
            5 => {
                let m = &self.progress.message;
                match (0..PAGE_COUNT).find(|&i| !m.read[i]) {
                    None => None,
                    Some(i) if !m.is_received(&self.message_pages, i) => {
                        nudge("record", "THE DECODER (SHIFT+F2) WRITES THE MESSAGE DOWN WHILE YOU LISTEN", "THE ARRAY HAS TO BE LOCKED ON TO THE PATCH, AND STAY THERE")
                    }
                    Some(0) => nudge("page1", "THE DECODER (SHIFT+F2). A PAGE IS A LONG STRING UNTIL YOU KNOW HOW WIDE IT IS", "TURN THE WIDTH SLOWLY. THE PICTURE FALLS INTO PLACE ALL AT ONCE"),
                    Some(1) => nudge("page2", "THE DECODER (SHIFT+F2). THIS PAGE DOESN'T BEGIN WHERE THE RECORDING DOES", "FIND THE WIDTH FIRST. THEN THERE IS A SOLID LINE, AND IT BELONGS AT THE TOP"),
                    Some(_) => nudge("page3", "THE DECODER (SHIFT+F2). THIS PAGE IS BACKWARDS IN ONE MORE WAY", "WIDTH, THEN START, AS BEFORE. THEN ASK WHAT IS DARK AND WHAT IS LIGHT"),
                }
            }
            _ => None,
        }
    }

    fn late_nudge(&self) -> Option<Nudge> {
        use crate::{ninth::Stage as N, seventh::Stage as S7, sixth::Stage as S6};
        let p = &self.progress;
        if p.sixth.running() {
            return match p.sixth.stage {
                S6::Footing => nudge("footing", "F8. THERE IS A PLATE IN THE ROCK, AND A SIXTH MAST ON PERDIX'S BACK", "TAKE HIM TO THE PLATE, SOUTH OF THE STATION, AND GIVE HIM TIME"),
                S6::Print => nudge("patch", "THE ARCHIVE, UNDER CHART STRIPS. WREN'S STRIP WANTS ONE OF YOURS BESIDE IT", "HIS IS OF THE PATCH. LOCK ON TO IT AND PUT THE FOLD ON PAPER"),
                S6::Compare => nudge("compare", "THE ARCHIVE, UNDER CHART STRIPS. HIS AND YOURS", "SLIDE ONE ALONG UNTIL THE TALL PEAKS AGREE, AND LOOK AT THE SMALL ONES"),
                _ => None,
            };
        }
        if p.seventh.chapter().is_some() {
            return match p.seventh.stage {
                S7::Map => nudge("map", "THE SECOND VOICE'S MAP. EACH LINE IS A STAR THAT TICKS, AND THREE OF THEM ARE IN THE ATLAS", "FOLD A STAR AT THEIR NUMBER, NOT OURS, AND PRINT IT. IT LEANS. ON SOME DATE IT WOULDN'T"),
                S7::Hum if p.letters.last_post_unread() => None,
                S7::Hum => nudge("hum", "F5. EVERY LINE LEFT ON IT IS YOURS", "FIND WHAT THE STATION HAS RUNNING, AND PUT IT ON STANDBY, ONE THING AT A TIME"),
                _ => None,
            };
        }
        if p.ninth.chapter().is_some() {
            return match p.ninth.stage {
                N::Order => nudge("strips", "THE ARCHIVE, UNDER CHART STRIPS. SIX MASTS, SIX STRIPS", "THEY DIDN'T ALL LOSE THE STAR AT THE SAME MOMENT. PUT THE FIRST TO LOSE IT AT THE TOP"),
                N::Lift if p.ninth.lifting <= 0.0 => nudge("lift", "F8. SOMETHING OF YOURS IS STANDING ON THEIR STEP", "SEND PERDIX TO THE SIXTH MAST AND HAVE HIM TAKE IT AWAY"),
                _ => None,
            };
        }
        let second = &p.message.second;
        if second.announced && !second.read && second.received as usize >= self.duet.stream.len() {
            return nudge("second", "THE DECODER (SHIFT+F2), SECOND LETTER. NO WIDTH FITS IT", "TWO ARE TALKING AT ONCE, A WORD EACH. LISTEN TO ONE AT A TIME");
        }
        None
    }
}
