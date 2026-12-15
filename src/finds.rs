//! Things lying around in the crater for the rover to find.

pub struct Find {
    pub id: &'static str,
    pub name: &'static str,
    pub at_m: [f32; 2],
    pub text: &'static [&'static str],
}

/// How far the rover's ground radar reaches.
pub const RADAR_M: f32 = 260.0;
/// How close it has to get.
pub const REACH_M: f32 = 24.0;

pub const FINDS: [Find; 9] = [
    Find {
        id: "mug",
        name: "The other mug",
        at_m: [170.0, 300.0],
        text: &[
            "A station mug, handle up, half full of dust. On the side, in big letters: SHHH.",
            "Marit's handover note lists two mugs in the kitchen. There is one. The vacuum has kept this one perfectly clean on the outside.",
        ],
    },
    Find {
        id: "spanner",
        name: "Dov's 14 mm spanner",
        at_m: [-235.0, -60.0],
        text: &[
            "Lost during construction. Dov Kessler filed four reports about it. The last one reads, in full: 'It is out there. It is laughing.'",
            "Perdix carries it home without being asked.",
        ],
    },
    Find {
        id: "cairn",
        name: "Eleven stones",
        at_m: [-130.0, -330.0],
        text: &[
            "Eleven stones, stacked. Nothing on the Moon stacks stones.",
            "Under the lowest is a strip of tape with Marit's handwriting: 'One for each time I moved the dish away, and it waited for me to come back.'",
        ],
    },
    Find {
        id: "footing",
        name: "A sixth footing",
        at_m: [110.0, -500.0],
        text: &[
            "Bolt holes drilled in bedrock, ready for a mast. The station has five masts. There is no sixth on any plan.",
            "Perdix measures the plate: twenty-three holes one way, seventeen the other.",
        ],
    },
    Find {
        id: "tracks",
        name: "One way",
        at_m: [-480.0, 70.0],
        text: &[
            "Wheel tracks, six abreast, the same width as Perdix's own. They come in a straight line from the west and stop.",
            "There is no turn and no rover. Perdix has been here four years and has no record of this place. It parks exactly at the end of the tracks, and then backs away.",
        ],
    },
    Find {
        id: "glass",
        name: "A round of glass",
        at_m: [480.0, -130.0],
        text: &[
            "A disc of dust melted to black glass, as wide as two hands. The edge is a perfect circle. The powder around it hasn't been touched.",
            "It is eleven degrees warmer than the ground. When you tell Perdix to move on, its motors wait a moment first. You check the log later. It waited 0.7145 seconds.",
        ],
    },
    Find {
        id: "tape",
        name: "A reel of tape",
        at_m: [330.0, 430.0],
        text: &[
            "A data reel in a sample bag, weighted down with a rock so it would stay. The label says: COMMISSIONING. DO NOT ARCHIVE. T.W.",
            "The station's records say commissioning produced no data, and they list no one with those initials. Perdix brings it in. The decoder desk has a slot that fits it.",
        ],
    },
    Find {
        id: "chair",
        name: "A folding chair",
        at_m: [-60.0, 520.0],
        text: &[
            "A folding chair, its feet sunk a hand deep in the dust. Somebody sat here often, in a suit, for hours.",
            "It doesn't face a mast, or the rim, or where the Earth would be. Perdix works out the bearing. It is a patch of sky with nothing in it.",
        ],
    },
    Find {
        id: "sheet",
        name: "One page of a logbook",
        at_m: [360.0, -250.0],
        text: &[
            "One sheet, sealed in plastic and pinned under a bolt. A column of numbers in pencil: 12, 13, 14, on down to 22. Each one is crossed out.",
            "The last line reads '23 tomorrow.' Below it the page is blank.",
        ],
    },
];

/// The three things left by whoever had the desk before Marit.
pub const WREN: [&str; 3] = ["tape", "chair", "sheet"];

pub fn distance(a: [f32; 2], b: [f32; 2]) -> f32 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

/// Strength of the nearest thing not found yet: 0 out of range, 1 on top of it.
pub fn radar(rover_m: [f32; 2], found: &[String]) -> f32 {
    FINDS
        .iter()
        .filter(|f| !found.iter().any(|id| id == f.id))
        .map(|f| (1.0 - distance(f.at_m, rover_m) / RADAR_M).max(0.0))
        .fold(0.0, f32::max)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::instruments::InterferometerSystem;

    #[test]
    fn finds_are_reachable_but_not_on_the_usual_routes() {
        let masts = InterferometerSystem::new().node_xy_m;
        for f in FINDS {
            assert!(f.at_m.iter().all(|v| v.abs() <= 550.0), "{} is off the map", f.id);
            for m in masts {
                assert!(distance(f.at_m, m) > REACH_M * 2.0, "{} is at a mast", f.id);
                // Driving straight from the pad to a mast should not trip over it
                let near = (0..=100)
                    .map(|k| distance(f.at_m, [m[0] * k as f32 / 100.0, m[1] * k as f32 / 100.0]))
                    .fold(f32::MAX, f32::min);
                assert!(near > REACH_M, "{} is on the way to a mast", f.id);
            }
            assert!(radar(f.at_m, &[]) > 0.99);
        }
        let all: Vec<String> = FINDS.iter().map(|f| f.id.to_string()).collect();
        assert_eq!(radar(FINDS[0].at_m, &all), 0.0);
    }
}
