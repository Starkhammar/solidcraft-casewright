//! The manual's topics: each a title and a page (a picture drawn from a case as the plugin makes
//! it, at most four lines of explanation, related topics). The order is the Topic list's.

use case_math::case::{BACK, FRONT, LEFT, RIGHT};
use case_math::catalogue::{Board, NO_BOARD};
use case_math::{Opening, Shape, Wall};
use serde_json::{json, Value};

use super::draw::{callout, case, plan, section, wall_spot, Plan, Section};
use super::page::{Item, Page, P};

pub struct Topic {
    pub id: &'static str,
    pub title: &'static str,
    pub page: fn() -> Page,
}

pub static TOPICS: &[Topic] = &[
    Topic { id: "start_here", title: "Start here", page: start_here },
    Topic { id: "from_board", title: "A case for a board", page: from_board },
    Topic { id: "custom", title: "Custom: your own board", page: custom },
    Topic { id: "no_board", title: "No board", page: no_board },
    Topic { id: "openings", title: "Openings", page: openings },
    Topic { id: "vents", title: "Vents", page: vents },
    Topic { id: "extra_room", title: "Extra room", page: extra_room },
    Topic { id: "addons", title: "Add-ons", page: addons },
    Topic { id: "headers", title: "Headers", page: headers },
    Topic { id: "held", title: "How the board is held", page: held },
    Topic { id: "printing", title: "Printing (0.4 mm nozzle)", page: printing },
    Topic { id: "screws", title: "Screws to buy", page: screws },
    Topic { id: "notes", title: "What the notes mean", page: notes },
    Topic { id: "limits", title: "Limits", page: limits },
];

pub fn find(id: &str) -> Option<&'static Topic> {
    TOPICS.iter().find(|t| t.id == id)
}

/// Where the drawing goes (left) and where the callouts' texts start (right).
const ROOM: [P; 2] = [[-165.0, -42.0], [60.0, 82.0]];
const TEXT_X: f64 = 82.0;
/// The callouts' rows, top down.
const ROWS: [f64; 5] = [74.0, 52.0, 30.0, 8.0, -14.0];

fn board(id: &str) -> String {
    Board::find(id).unwrap_or_else(|| panic!("no board {id}")).choice()
}

fn page(picture: Vec<Item>, explanation: &[&str], see_also: &[&'static str]) -> Page {
    Page { picture, explanation: explanation.iter().map(|s| s.to_string()).collect(), see_also: see_also.to_vec() }
}

/// A plan of the case from `params` with `extra` openings, and callouts: (text, spot by plan).
/// The callouts of a plan: (text, spot), from the case, its openings and where it is drawn.
type PlanSpots = dyn Fn(&case_math::CaseSpec, &[Opening], &Plan) -> Vec<(&'static str, P)>;
/// The callouts of a section; a part the section does not show has no spot.
type SectionCallouts = dyn Fn(&super::draw::SectionSpots) -> Vec<(&'static str, Option<P>)>;

fn plan_page(params: Value, extra: &[Opening], spots: &PlanSpots) -> Vec<Item> {
    let (spec, all) = case(&params, extra);
    let p = Plan::fit(&spec, ROOM);
    let mut items = plan(&spec, &all, &p);
    for ((text, spot), y) in spots(&spec, &all, &p).into_iter().zip(ROWS) {
        items.extend(callout(text, [TEXT_X, y], spot));
    }
    items
}

fn section_page(params: Value, spots: &SectionCallouts) -> Vec<Item> {
    let (spec, _) = case(&params, &[]);
    let s = Section::fit(&spec, ROOM);
    let (mut items, at) = section(&spec, &s);
    let named: Vec<(&str, P)> = spots(&at).into_iter().filter_map(|(t, p)| Some((t, p?))).collect();
    for ((text, spot), y) in named.into_iter().zip(ROWS) {
        items.extend(callout(text, [TEXT_X, y], spot));
    }
    items
}

fn hole_spot(spec: &case_math::CaseSpec, p: &Plan) -> P {
    let hole = spec.holes()[0];
    let (x, y) = spec.hole_centre(&hole);
    p.at(x, y)
}

fn opening_spot(spec: &case_math::CaseSpec, o: &Opening, p: &Plan) -> P {
    let f = spec.footprint();
    let (bx, by) = spec.board_corner();
    let [u0, u1, v0, v1] = o.extent();
    let u = (u0 + u1) / 2.0;
    match o.wall {
        Wall::Front => p.at(bx + u, f.y0),
        Wall::Back => p.at(bx + u, f.y1),
        Wall::Left => p.at(f.x0, by + u),
        Wall::Right => p.at(f.x1, by + u),
        Wall::Top => p.at(bx + u, by + (v0 + v1) / 2.0),
    }
}

fn start_here() -> Page {
    let picture = section_page(json!({}), &|s| {
        vec![("Cover", Some(s.cover)), ("Screw column", s.column), ("Board", Some(s.board)), ("Standoff", Some(s.standoff)), ("Base", Some(s.base))]
    });
    page(
        picture,
        &[
            "Casewright makes a printable case round a board: a base and a cover that screw together.",
            "Create Case makes one; Add Opening cuts a hole for a connector; Edit Case changes a value.",
            "Remove Opening takes an opening away; List Cases lists the cases. Choose a topic, press Run.",
            "Close the manual removes this page. Each picture is a case as the plugin makes it.",
        ],
        &["from_board", "openings", "printing"],
    )
}

fn from_board() -> Page {
    let picture = plan_page(json!({"board": board("raspberry-pi-4b")}), &[], &|spec, all, p| {
        vec![
            ("Its connectors' openings", opening_spot(spec, &all[0], p)),
            ("A standoff at each hole", hole_spot(spec, p)),
            ("Front wall", wall_spot(spec, p, FRONT)),
        ]
    });
    page(
        picture,
        &[
            "Choose your board in Board: the case takes its outline, holes and thickness, and cuts an",
            "opening for each of its connectors in the same run. The dialog greys what the board sets",
            "and offers only the screws, headers and add-ons that work with it. Complete, size and holes",
            "or typical: how good its numbers are. Here a Raspberry Pi 4 Model B, seen from above.",
        ],
        &["custom", "openings", "headers"],
    )
}

fn custom() -> Page {
    let picture = plan_page(json!({}), &[], &|spec, _, p| {
        let (bx, by) = spec.board_corner();
        vec![
            ("Board's corner", p.at(bx, by)),
            ("First hole", hole_spot(spec, p)),
            ("Clearance and wall", wall_spot(spec, p, LEFT)),
        ]
    });
    page(
        picture,
        &[
            "Custom keeps every field free: the board's length, width and thickness, and its holes:",
            "four on a rectangle (spacing, first hole from the corner), a list of up to eight, or none.",
            "Custom (from a board) starts from a board of the catalogue and leaves its values yours.",
            "Holes are measured from the board's corner: the lower left, seen from above.",
        ],
        &["from_board", "no_board", "held"],
    )
}

fn no_board() -> Page {
    let picture = plan_page(json!({"board": NO_BOARD, "board_length": 70, "board_width": 40}), &[], &|spec, _, p| {
        let corner = spec.pillar_rects()[0].1;
        vec![("Corner column", p.at((corner.x0 + corner.x1) / 2.0, (corner.y0 + corner.y1) / 2.0)), ("Wall", wall_spot(spec, p, BACK))]
    });
    page(
        picture,
        &[
            "No board (inside size only) makes a box round an inside of Board length x Board width.",
            "The standoff height is the base's rim and the room above the space over it. Corner",
            "columns hold the cover; there are no standoffs, ledges or clearance.",
            "Openings and vents work as usual.",
        ],
        &["custom", "openings", "vents"],
    )
}

fn openings() -> Page {
    let usb = Opening { number: 1, wall: Wall::Front, shape: Shape::Rounded, width: 12.0, height: 6.0, position: 30.0, above: 1.0, ..Opening::default() };
    let round = Opening { number: 2, wall: Wall::Right, shape: Shape::Round, width: 8.0, height: 8.0, position: 28.0, above: 5.0, ..Opening::default() };
    let picture = plan_page(json!({}), &[usb, round], &|spec, all, p| {
        vec![
            ("Back", wall_spot(spec, p, BACK)),
            ("Right", opening_spot(spec, &all[1], p)),
            ("Left", wall_spot(spec, p, LEFT)),
            ("Front", opening_spot(spec, &all[0], p)),
        ]
    });
    page(
        picture,
        &[
            "Add Opening cuts a hole in a wall or the Top. Seen from above, Front is the long wall at",
            "the board's corner, Back the one opposite, Left the short wall there, Right the far end.",
            "Position runs from the board's corner to the opening's centre. Under 4 mm above the board",
            "an opening is a notch open at the cover's edge. Remove Opening takes one away by number.",
        ],
        &["vents", "from_board", "notes"],
    )
}

fn vents() -> Page {
    let picture = plan_page(json!({"vents": "Top"}), &[], &|spec, _, p| {
        let (bx, by) = spec.board_corner();
        vec![("Slots in the Top", p.at(bx + spec.board_length() / 2.0, by + spec.board_width() / 2.0))]
    });
    page(
        picture,
        &[
            "Vents cuts a row of slots 2 mm wide and 2 mm apart in the Top or up a wall, from the middle",
            "outwards, at most 12. They keep clear of the columns, pressers, the lip and your openings.",
            "Vents offers only the places with room for at least three slots.",
        ],
        &["openings", "extra_room"],
    )
}

fn extra_room() -> Page {
    let picture = plan_page(json!({"extra_left": 20}), &[], &|spec, _, p| {
        let stop = spec.stop_rects().into_iter().find(|(w, _)| *w == LEFT).map(|(_, r)| r).expect("a stop in the extra room");
        let f = spec.footprint();
        vec![
            ("Extra room at the Left", p.at(f.x0 + spec.wall() + 10.0, (f.y0 + f.y1) / 2.0 + 12.0)),
            ("Stop", p.at((stop.x0 + stop.x1) / 2.0, (stop.y0 + stop.y1) / 2.0)),
        ]
    });
    page(
        picture,
        &[
            "Extra room at a side moves the board that far from the wall; extra room above raises the",
            "cover. A stop in the base fills the strip, so the board still slides no more than the",
            "clearance. Use it for cables, a battery or a part beside the board.",
        ],
        &["vents", "held"],
    )
}

fn addons() -> Page {
    let picture = section_page(json!({"board": board("raspberry-pi-4b"), "addon": "HAT"}), &|s| {
        vec![("HAT", s.addon), ("Column ends on the HAT", s.column), ("Board", Some(s.board)), ("Screw from below", s.screw)]
    });
    page(
        picture,
        &[
            "Add-on makes room for a board on yours: a HAT, shield, FeatherWing or your own board stands",
            "on spacers at the holes and the columns end on it; the reply gives spacer and screw lengths.",
            "An Active Cooler, fan or heatsink only needs the room. Spacing is between the boards,",
            "height the add-on's tallest part. Only the add-ons that fit the board are offered.",
        ],
        &["screws", "headers"],
    )
}

fn headers() -> Page {
    let picture = section_page(json!({"headers": "down"}), &|s| {
        vec![("Board", Some(s.board)), ("Standoff over the pins", Some(s.standoff)), ("Base", Some(s.base))]
    });
    page(
        picture,
        &[
            "Headers says which way the board's pin headers point: up, down or none. Pointing down,",
            "the standoffs rise so that the pins clear the floor. No presser or ledge comes down on a",
            "header row. A board whose maker solders its headers on top offers up only.",
        ],
        &["held", "from_board"],
    )
}

fn held() -> Page {
    let picture = plan_page(json!({"board": board("esp32-devkitc-v4")}), &[], &|spec, _, p| {
        let mut spots = Vec::new();
        if let Some((wall, u)) = spec.supports().first().copied() {
            let r = spec.support_rect(wall, u, spec.support_reach_at(wall));
            spots.push(("Ledge", p.at((r.x0 + r.x1) / 2.0, (r.y0 + r.y1) / 2.0)));
        }
        if let Some((_, r)) = spec.pillar_rects().first().copied() {
            spots.push(("Corner column", p.at((r.x0 + r.x1) / 2.0, (r.y0 + r.y1) / 2.0)));
        }
        if let Some((pad, _, _)) = spec.press_rects().first().copied() {
            spots.push(("Pad from the cover", p.at((pad.x0 + pad.x1) / 2.0, (pad.y0 + pad.y1) / 2.0)));
        }
        spots
    });
    page(
        picture,
        &[
            "A hole near a wall gets a column from the cover and a screw from below through base and",
            "board; one far from the walls a short screw from above. Holes under 2 mm take a pin.",
            "A board with fewer than two screws rests on ledges at its ends, held down by pressers.",
            "Corner columns hold the cover where the holes cannot. Here an ESP32-DevKitC.",
        ],
        &["headers", "screws", "notes"],
    )
}

fn printing() -> Page {
    let picture = section_page(json!({}), &|s| vec![("Cover: print on its top", Some(s.cover)), ("Base: print on its underside", Some(s.base))]);
    page(
        picture,
        &[
            "Print the base on its underside and the cover upside down on its top: both faces are marked.",
            "For a 0.4 mm nozzle: 0.2 mm layers, PLA or PETG; a 2 mm wall is five lines. No supports: an",
            "opening's top edge prints as a bridge. Tight lip? Raise Joint gap (0.2 mm) by 0.05 mm and",
            "rebuild; loose, lower it.",
        ],
        &["screws", "limits"],
    )
}

fn screws() -> Page {
    let picture = section_page(json!({}), &|s| {
        vec![("Pilot hole in the column", s.column), ("Board", Some(s.board)), ("Countersunk screw from below", s.screw)]
    });
    page(
        picture,
        &[
            "The dialog's live line lists the screws: how many, the size and the lengths sold that leave",
            "at least 3 mm of thread in the pilot hole and stop 0.5 mm short of its end. The reply gives",
            "them only for a board on spacers, in its note. Countersunk screws go in from below, heads",
            "flush; a hole far from the walls takes a short pan head screw from above, a locating pin none.",
        ],
        &["held", "printing"],
    )
}

fn notes() -> Page {
    let picture = plan_page(json!({"board": board("lolin-d1-mini")}), &[], &|spec, _, p| {
        let mut spots = vec![("Its two holes", hole_spot(spec, p))];
        if let Some((_, r)) = spec.pillar_rects().last().copied() {
            spots.push(("Corner column added", p.at((r.x0 + r.x1) / 2.0, (r.y0 + r.y1) / 2.0)));
        }
        spots
    });
    page(
        picture,
        &[
            "The notes say what the plugin chose for you: a corner column added and the wall the case",
            "grew at (here a D1 mini, two holes at one end), pressers moved, openings cut as one notch,",
            "a value raised to what the board needs, the case moved clear of another. A refusal names",
            "the field, the value and the range that works, and nothing is built.",
        ],
        &["held", "openings", "limits"],
    )
}

fn limits() -> Page {
    let picture = plan_page(json!({}), &[], &|spec, _, p| vec![("Base and cover", wall_spot(spec, p, RIGHT))]);
    page(
        picture,
        &[
            "Boards 10 to 400 mm; up to 8 listed holes; M2, M2.5 and M3 screws; at most 12 vent slots.",
            "A rebuild loses what you added to a base or cover: the plugin names it and refuses unless",
            "Rebuild anyway is ticked. This page is placed clear of the cases, not of bodies of your own.",
            "The screw hole sizes are starting values, not yet checked against a standard.",
        ],
        &["printing", "notes"],
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_topic_has_a_unique_id_and_its_related_topics_exist() {
        let mut ids: Vec<&str> = TOPICS.iter().map(|t| t.id).collect();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), TOPICS.len());
        for t in TOPICS {
            for id in (t.page)().see_also {
                assert!(find(id).is_some() && id != t.id, "{}: {id}", t.id);
            }
        }
    }
}
