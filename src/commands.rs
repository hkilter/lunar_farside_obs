//! Console command list, used to explain mistakes instead of just rejecting them.

pub struct CommandInfo {
    pub name: &'static str,
    pub usage: &'static str,
    /// How many leading arguments must be numbers.
    numeric_args: usize,
}

const fn cmd(name: &'static str, usage: &'static str, numeric_args: usize) -> CommandInfo {
    CommandInfo { name, usage, numeric_args }
}

pub const COMMANDS: &[CommandInfo] = &[
    cmd("HELP", "HELP", 0),
    cmd("GUIDE", "GUIDE [OFF]", 0),
    cmd("ACADEMY", "ACADEMY", 0),
    cmd("ANSWER", "ANSWER <NAME>", 0),
    cmd("NEXT", "NEXT", 0),
    cmd("CIRCLE", "CIRCLE <NORTH|WEST|RIM> <KM>", 0),
    cmd("HINT", "HINT", 0),
    cmd("SURVEY", "SURVEY <PULSAR NAME>", 0),
    cmd("MEASURE", "MEASURE", 0),
    cmd("MENU", "MENU", 0),
    cmd("LIVE", "LIVE <ON|OFF>", 0),
    cmd("SUN", "SUN <REAL|DAY|NIGHT|ECLIPSE>", 0),
    cmd("CLEAN", "CLEAN <ON|OFF|ITERATIONS>", 0),
    cmd("CALIBRATE", "CALIBRATE <CLOCK|TRACKER>", 0),
    cmd("DEBRIEF", "DEBRIEF", 0),
    cmd("LISTEN", "LISTEN [PLANET]", 0),
    cmd("FIELD", "FIELD <GAUSS|UNKNOWN>", 0),
    cmd("EARTH", "EARTH [FOLD <HOURS>|GAP <HOURS>|ANSWER <YES|UNKNOWN|KNOCK>]", 0),
    cmd("DEPTH", "DEPTH <METRES>", 1),
    cmd("REST", "REST", 0),
    cmd("OVERNIGHT", "OVERNIGHT [PULSAR|PLANET|OFF]", 0),
    cmd("PEAKS", "PEAKS <COUNT>", 1),
    cmd("HEAT", "HEAT <DEGREES C|NONE>", 0),
    cmd("APU", "APU <ON|OFF>", 0),
    cmd("DEEP", "DEEP [SLIDE <NUMBER> <SECONDS>|LEAVE <NUMBER>|NOTE <WORDS>]", 0),
    cmd("CORE", "CORE <KM>", 1),
    cmd("SNIFF", "SNIFF [<WEIGHT> <GAS>|WATER]", 0),
    cmd("AIR", "AIR <THOUSANDS OF ATOMS>", 1),
    cmd("SAVE", "SAVE [FILE]", 0),
    cmd("LOAD", "LOAD [FILE|PREVIOUS]", 0),
    cmd("EXPORT", "EXPORT [FILE|LOGBOOK]", 0),
    cmd("ROVER", "ROVER <GOTO X Y|REPAIR|CLEAN|LINE|LIFT>", 0),
    cmd("AUDIT", "AUDIT", 0),
    cmd("QUARANTINE", "QUARANTINE <FRAME ID>", 1),
    cmd("AUTOLOCK", "AUTOLOCK", 0),
    cmd("NODE", "NODE <0-4> <ON|OFF>", 1),
    cmd("EPICENTER", "EPICENTER <X> <Y>", 2),
    cmd("DIRECTIVES", "DIRECTIVES", 0),
    cmd("DECRYPT", "DECRYPT", 0),
    cmd("REPLY", "REPLY <CODE>", 0),
    cmd("STATUS", "STATUS", 0),
    cmd("SLEW", "SLEW <RA> <DEC>", 2),
    cmd("BFO", "BFO <MHZ>", 1),
    cmd("DM", "DM <VALUE>", 1),
    cmd("FOLD", "FOLD <SECONDS>", 1),
    cmd("GAIN", "GAIN <DB>", 1),
    cmd("LIBCOMP", "LIBCOMP <ON|OFF>", 0),
    cmd("RADIATOR", "RADIATOR <DEPLOY|RETRACT>", 0),
    cmd("TX", "TX", 0),
    cmd("CAPTURE", "CAPTURE", 0),
    cmd("BURSTS", "BURSTS", 0),
    cmd("TIME", "TIME", 0),
    cmd("MASTS", "MASTS <STOW|RAISE|TIMER>", 0),
    cmd("SHOCK", "SHOCK [SPEED <KM/S>|<HOURS>]", 0),
    cmd("TONIGHT", "TONIGHT", 0),
    cmd("PRINT", "PRINT", 0),
    cmd("KNOCK", "KNOCK", 0),
    cmd("OPEN", "OPEN", 0),
    cmd("COMPARE", "COMPARE", 0),
    cmd("LOG", "LOG [SOMETHING TO WRITE DOWN]", 0),
    cmd("LETTERS", "LETTERS", 0),
    cmd("KNOWN", "KNOWN", 0),
    cmd("STATION", "STATION [ROSTER|UPKEEP|STORES|AIRLOCK]", 0),
    cmd("STANDBY", "STANDBY <WHAT TO SWITCH OFF>", 0),
    cmd("WAKE", "WAKE <WHAT|ALL>", 0),
    cmd("JUPITER", "JUPITER", 0),
    cmd("FORECAST", "FORECAST <SECONDS>", 1),
];

/// Usage text if a known command was given something other than numbers where it needs them.
pub fn bad_number_usage(parts: &[&str]) -> Option<&'static str> {
    let info = find(parts.first()?)?;
    parts[1..]
        .iter()
        .take(info.numeric_args)
        .any(|a| !a.parse::<f32>().is_ok_and(f32::is_finite))
        .then_some(info.usage)
}

/// Explains a command that didn't run. `open_codes` are reply codes the player has already read.
pub fn explain_failure(parts: &[&str], open_codes: &[&str]) -> String {
    let clean = |s: &str| {
        s.trim_matches(|c: char| !c.is_ascii_alphanumeric())
            .to_uppercase()
    };
    // "AUTH: ALPHA-09", "REPLY AUTH: ALPHA-09" or a bare code
    if let Some(code) = parts
        .iter()
        .find_map(|p| open_codes.iter().find(|c| **c == clean(p)))
    {
        return format!("ERR: TO SEND A REPLY CODE, TYPE 'REPLY {code}'");
    }
    let word = clean(parts.first().copied().unwrap_or(""));
    if let Some(info) = find(&word) {
        return format!("ERR: USAGE IS '{}'", info.usage);
    }
    match closest(&word) {
        Some(info) => format!("ERR: UNKNOWN COMMAND '{word}' — DID YOU MEAN '{}'?", info.usage),
        None => format!("ERR: UNKNOWN COMMAND '{word}' — TYPE 'HELP' FOR THE LIST"),
    }
}

fn find(word: &str) -> Option<&'static CommandInfo> {
    COMMANDS.iter().find(|c| c.name.eq_ignore_ascii_case(word))
}

fn closest(word: &str) -> Option<&'static CommandInfo> {
    let len = word.chars().count();
    if len < 2 {
        return None;
    }
    if len >= 3 {
        let mut by_prefix = COMMANDS.iter().filter(|c| c.name.starts_with(word));
        if let (Some(only), None) = (by_prefix.next(), by_prefix.next()) {
            return Some(only);
        }
    }
    let allowed = match len {
        0..=2 => 0,
        3..=4 => 1,
        _ => 2,
    };
    COMMANDS
        .iter()
        .map(|c| (edit_distance(word, c.name), c))
        .filter(|(d, _)| *d <= allowed)
        .min_by_key(|(d, _)| *d)
        .map(|(_, c)| c)
}

/// Edits needed to turn `a` into `b`, counting a swap of neighbouring letters as one.
fn edit_distance(a: &str, b: &str) -> usize {
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    let mut d = vec![vec![0; b.len() + 1]; a.len() + 1];
    for i in 0..=a.len() {
        for j in 0..=b.len() {
            d[i][j] = if i == 0 || j == 0 {
                i + j
            } else {
                let cost = usize::from(a[i - 1] != b[j - 1]);
                let mut best = (d[i - 1][j] + 1)
                    .min(d[i][j - 1] + 1)
                    .min(d[i - 1][j - 1] + cost);
                if i > 1 && j > 1 && a[i - 1] == b[j - 2] && a[i - 2] == b[j - 1] {
                    best = best.min(d[i - 2][j - 2] + 1);
                }
                best
            };
        }
    }
    d[a.len()][b.len()]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn explain(input: &str) -> String {
        explain_failure(&input.split_whitespace().collect::<Vec<_>>(), &["ALPHA-09"])
    }

    #[test]
    fn real_player_mistakes_get_the_right_answer() {
        for input in ["REPLY AUTH: ALPHA-09", "AUTH: ALPHA-09", "alpha-09"] {
            assert!(explain(input).contains("'REPLY ALPHA-09'"), "{input}");
        }
        assert!(explain("comms/io").contains("HELP"));
        assert!(explain("io").contains("HELP"));
    }

    #[test]
    fn typos_and_wrong_arguments_are_explained() {
        assert!(explain("SELW 1 2").contains("SLEW <RA> <DEC>"));
        assert!(explain("calib").contains("CALIBRATE <CLOCK|TRACKER>"));
        assert!(explain("HLEP").contains("'HELP'"));
        assert!(explain("SLEW 12").contains("USAGE IS 'SLEW <RA> <DEC>'"));
        assert_eq!(bad_number_usage(&["slew", "12", "abc"]), Some("SLEW <RA> <DEC>"));
        assert_eq!(bad_number_usage(&["FOLD", "NaN"]), Some("FOLD <SECONDS>"));
        assert_eq!(bad_number_usage(&["FOLD", "0.7145"]), None);
        assert_eq!(bad_number_usage(&["NODE", "2", "ON"]), None);
    }

    #[test]
    fn unread_codes_are_not_given_away() {
        assert!(!explain("SIGMA-42").contains("REPLY"));
    }
}
