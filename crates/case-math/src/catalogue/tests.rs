use super::*;
use crate::case::{CaseSpec, HoleKind};
use crate::field::{ADDON_HEIGHT, ADDON_SPACING, BOARD_LENGTH, ROOM_ABOVE, STANDOFF_HEIGHT};

/// A new case for a board as the dialog starts it: the board's screw, the least standoff it
/// needs (or the default), the add-on's own numbers.
pub(crate) fn case_for(board: &'static Board, pins: Pins, addon: Addon) -> CaseSpec {
    let spec = CaseSpec { board: Some(board), pins, addon, screw: board.screw(), ..CaseSpec::default() }
        .with(&ADDON_SPACING, addon.spacing())
        .with(&ADDON_HEIGHT, addon.parts())
        .board_applied();
    let standoff = spec.standoff_needed().max(STANDOFF_HEIGHT.default);
    spec.with(&STANDOFF_HEIGHT, standoff)
}

#[test]
fn every_board_has_its_numbers_and_a_quality_in_its_choice() {
    assert!(BOARDS.len() >= 40, "{} boards", BOARDS.len());
    let mut ids: Vec<&str> = BOARDS.iter().map(|b| b.id).collect();
    ids.sort_unstable();
    ids.dedup();
    assert_eq!(ids.len(), BOARDS.len(), "an id twice");
    for b in BOARDS {
        assert!(b.length >= b.width && b.width > 0.0, "{}", b.id);
        assert!(b.choice().ends_with(&format!("({})", b.quality.name())), "{}", b.id);
        assert!(b.holes.len() <= crate::case::MOST_HOLES, "{}", b.id);
        for &(x, y) in b.holes {
            assert!(x > 0.0 && x < b.length && y > 0.0 && y < b.width, "{}: hole {x}, {y}", b.id);
        }
        for c in b.connectors {
            let span = if matches!(c.wall, Wall::Left | Wall::Right) { b.width } else { b.length };
            assert!(c.centre >= 0.0 && c.centre <= span, "{} {}: centre {}", b.id, c.name, c.centre);
        }
        for z in b.rows {
            assert!(z.x0 < z.x1 && z.y0 < z.y1 && z.x0 > -0.05 && z.x1 < b.whole_length() + 0.05 && z.y0 > -0.05 && z.y1 < b.width + 0.05, "{}: {z:?}", b.id);
        }
        assert_eq!(Board::find(&b.choice()), Some(b));
        assert_eq!(Board::find(b.id), Some(b));
    }
    assert_eq!(Board::find(CUSTOM), None);
    assert_eq!(Board::choices()[0], CUSTOM);
    let pi4 = Board::find("raspberry-pi-4b").unwrap();
    assert_eq!(pi4.choice(), "Raspberry Pi 4 Model B (complete)");
    let count = |q: Quality| BOARDS.iter().filter(|b| b.quality == q).count();
    assert_eq!((count(Quality::Complete), count(Quality::SizeAndHoles), count(Quality::Typical)), (11, 31, 2));
}

#[test]
fn a_board_sets_the_fields_it_knows() {
    let pi5 = Board::find("raspberry-pi-5").unwrap();
    let spec = CaseSpec { board: Some(pi5), ..CaseSpec::default() }.with(&BOARD_LENGTH, 200.0).board_applied();
    assert_eq!((spec.board_length(), spec.board_width(), spec.board_thickness()), (85.0, 56.0, 1.34));
    assert_eq!(spec.kind, HoleKind::List);
    // the four corner holes; the two others are the Active Cooler's
    assert_eq!(spec.list.points(), &[(3.5, 3.5), (61.5, 3.5), (3.5, 52.5), (61.5, 52.5)]);
    assert_eq!(spec.hole_diameter(), 2.7);
    let devkit = Board::find("esp32-devkitc-v4").unwrap();
    let spec = CaseSpec { board: Some(devkit), ..CaseSpec::default() }.board_applied();
    assert_eq!((spec.board_length(), spec.overhang(), spec.kind), (54.3, 6.04, HoleKind::None));
    // a thickness the maker does not give stays the person's
    let pi4 = Board::find("raspberry-pi-4b").unwrap();
    let spec = CaseSpec { board: Some(pi4), ..CaseSpec::default() }.with(&crate::field::BOARD_THICKNESS, 1.4).board_applied();
    assert_eq!(spec.board_thickness(), 1.4);
}

#[test]
fn a_plug_s_opening_leaves_room_for_its_moulding() {
    let pi4 = Board::find("raspberry-pi-4b").unwrap();
    let o = pi4.openings(1.6);
    // USB-C 12.5 x 7 round the connector's middle (3.2 high on the board)
    assert_eq!((o[0].wall, o[0].width, o[0].height, o[0].position, o[0].above), (Wall::Front, 12.5, 7.0, 11.2, -1.9));
    // the USB stacks 15.5 wide, the Ethernet socket 17, from just under the board's top
    assert_eq!((o[4].wall, o[4].width, o[4].height, o[4].above), (Wall::Right, 15.5, 17.0, -0.5));
    assert_eq!((o[6].width, o[6].height), (17.01, 14.5));
    // the card under the board: a slot from its underside down
    assert_eq!((o[7].wall, o[7].shape, o[7].width, o[7].height, o[7].above), (Wall::Left, Shape::Rectangle, 14.0, 4.0, -5.6));
    let pico = Board::find("raspberry-pi-pico").unwrap();
    let o = pico.openings(1.0);
    assert_eq!((o[0].width, o[0].height), MICRO_USB_ROOM);
}

/// Every board, every way its headers may point and every add-on it takes, with all its
/// connectors' openings, as a new case starts: settled and laid out without a refusal.
#[test]
fn every_board_takes_all_its_openings_with_every_header_and_add_on() {
    let mut failures = Vec::new();
    for board in BOARDS {
        for pins in board.pins_offered() {
            for addon in Addon::ALL {
                let spec = case_for(board, pins, addon);
                if addon.fits(Some(board), spec.board_screws() >= 2).is_err() {
                    continue;
                }
                let result = spec.settled().and_then(|s| s.layout(&board.openings(s.board_thickness())));
                if let Err(r) = result {
                    failures.push(format!("{} {} {}: {}", board.id, pins.name(), addon.name(), r.message));
                }
            }
        }
    }
    // the ItsyBitsy's pin rows run round three of its edges: with headers it has no end to hold
    // at the far end, and the dialog does not offer them (`dialog`)
    let expected = ["adafruit-itsybitsy up none", "adafruit-itsybitsy up fan or heatsink", "adafruit-itsybitsy down none", "adafruit-itsybitsy down fan or heatsink"];
    failures.retain(|f| !expected.iter().any(|e| f.starts_with(e)));
    assert!(failures.is_empty(), "{} failures:\n{}", failures.len(), failures.join("\n"));
}

#[test]
fn the_devkitc_is_held_at_its_ends_and_on_the_module_s_shield() {
    let devkit = Board::find("esp32-devkitc-v4").unwrap();
    for pins in [Pins::Up, Pins::Down] {
        let spec = case_for(devkit, pins, Addon::None).settled().unwrap();
        let (laid, _) = spec.layout(&devkit.openings(spec.board_thickness())).unwrap();
        // pressers on the Left end wall clear of the pin rows (0.03 to 2.57 and 25.43 to 27.97 across)
        let left: Vec<f64> = laid.layout.supports[0].iter().flatten().copied().collect();
        assert_eq!(left.len(), 2, "{pins:?}");
        assert!(left.iter().all(|u| *u - 1.5 > 2.565 + 0.2 && *u + 1.5 < 25.425 - 0.2), "{left:?}");
        // nothing on the long walls, the Right end held by the pad on the shield
        assert_eq!(laid.layout.sides, [None, None]);
        assert_eq!(laid.layout.press, [false, true]);
        let [(pad, foot, post)] = laid.press_rects()[..] else { panic!("one pad") };
        let (bx, by) = laid.board_corner();
        assert_eq!((crate::rounded(pad.x0 - bx), crate::rounded(pad.y0 - by)), (34.3, 12.44));
        assert_eq!(post, pad);
        assert_eq!(foot, crate::rounded(laid.split() + 3.1 + 0.2));
    }
    // without headers the long walls are free again
    let spec = case_for(devkit, Pins::None, Addon::None).settled().unwrap();
    let (laid, _) = spec.layout(&devkit.openings(spec.board_thickness())).unwrap();
    assert!(laid.layout.press == [false, false] && laid.layout.sides[1].is_some());
}

#[test]
fn headers_that_point_down_need_the_standoff_to_clear_their_pins() {
    // the standoff is raised to the pins' 8.5 and 0.5 of air, as Room above the board is raised
    let pico = Board::find("raspberry-pi-pico").unwrap();
    let spec = CaseSpec { board: Some(pico), pins: Pins::Down, screw: crate::Screw::M2, ..CaseSpec::default() };
    assert_eq!(spec.settled().unwrap().standoff_height(), 9.0);
    assert_eq!(spec.with(&STANDOFF_HEIGHT, 12.0).settled().unwrap().standoff_height(), 12.0);
    // a board of one's own too
    let own = CaseSpec { pins: Pins::Down, ..CaseSpec::default() };
    assert_eq!(own.settled().unwrap().standoff_height(), 9.0);
    // up or none: the default standoff
    assert_eq!(CaseSpec { pins: Pins::None, ..spec }.settled().unwrap().standoff_height(), 5.0);
    // a Raspberry Pi's header is soldered on its top
    let pi4 = Board::find("raspberry-pi-4b").unwrap();
    let spec = CaseSpec { board: Some(pi4), pins: Pins::Down, ..CaseSpec::default() }.with(&STANDOFF_HEIGHT, 9.0);
    assert_eq!(
        spec.settled().unwrap_err().message,
        "Headers down is not offered for the Raspberry Pi 4 Model B: its headers are soldered on its top by its maker: use up."
    );
}

#[test]
fn an_add_on_raises_the_cover_and_only_fits_its_boards() {
    let pi4 = Board::find("raspberry-pi-4b").unwrap();
    // the Pi 4's USB stacks are 16 high, their openings 17 from 0.5 under the board's top, and
    // a notch needs 1.5 of wall over it: the room is at least 18
    let spec = case_for(pi4, Pins::Up, Addon::None).with(&ROOM_ABOVE, 10.0).settled().unwrap();
    assert_eq!(spec.room_above(), 18.0);
    // a HAT 11 above the board, 1.6 thick, parts 12 high and 0.5 of air: 25.1
    let spec = case_for(pi4, Pins::Up, Addon::Hat).with(&ADDON_HEIGHT, 12.0).settled().unwrap();
    assert_eq!(spec.room_above(), 25.1);
    // its columns come down onto the HAT
    let column = spec.columns()[0];
    assert_eq!(crate::rounded(spec.foot_of(&column) - spec.split()), 12.8);
    // a spacing below the add-on's least is raised to it
    assert_eq!(case_for(pi4, Pins::Up, Addon::Hat).with(&ADDON_SPACING, 6.0).settled().unwrap().addon_spacing(), 8.0);
    let uno = Board::find("uno-r3").unwrap();
    assert_eq!(
        CaseSpec { addon: Addon::Hat, ..case_for(uno, Pins::Up, Addon::None) }.settled().unwrap_err().message,
        "Add-on HAT is not offered for the Arduino Uno R3 (HAT: a HAT fits a Raspberry Pi with the 40-pin header and the HAT's holes (3 B+, 3 A+, 4 B, 5)): use none, shield, own board on spacers, fan or heatsink."
    );
    // a board on pressers takes no board over it
    let xiao = Board::find("seeed-xiao").unwrap();
    assert!(Addon::OwnBoard.fits(Some(xiao), case_for(xiao, Pins::Up, Addon::None).board_screws() >= 2).is_err());
    assert!(Addon::FanOrHeatsink.fits(Some(xiao), false).is_ok());
}

#[test]
fn a_screw_too_large_for_the_board_s_holes_gives_way_to_the_largest_that_fits() {
    let d1 = Board::find("lolin-d1-mini").unwrap();
    let spec = CaseSpec { board: Some(d1), screw: crate::Screw::M2_5, ..CaseSpec::default() };
    assert_eq!(spec.settled().unwrap().screw, crate::Screw::M2);
    assert_eq!(d1.screw(), crate::Screw::M2);
    assert_eq!(Board::find("raspberry-pi-4b").unwrap().screw(), crate::Screw::M2_5);
    assert_eq!(Board::find("uno-r3").unwrap().screw(), crate::Screw::M3);
}

/// No standoff stands in a header row's plastic under the board (headers down) or within 0.2 mm
/// of its pins' tails (headers up), on any board of the catalogue (the review of 2026-12-05,
/// S3: the Nano's pin standoffs reached 0.7 mm into its rows with headers down).
#[test]
fn no_standoff_stands_in_a_header_row() {
    use crate::case::{PIN_AIR, PIN_INSET};
    for board in BOARDS {
        for pins in Pins::ALL {
            let spec = CaseSpec { board: Some(board), pins, ..CaseSpec::default() }.board_applied();
            let inset = if pins == Pins::Down { 0.0 } else { PIN_INSET };
            for hole in spec.holes() {
                let r = spec.standoff_diameter_of(&hole) / 2.0;
                for z in spec.rows() {
                    let dx = (z.x0 + inset - hole.x).max(hole.x - z.x1 + inset).max(0.0);
                    let dy = (z.y0 + inset - hole.y).max(hole.y - z.y1 + inset).max(0.0);
                    assert!((dx * dx + dy * dy).sqrt() >= r + PIN_AIR - 0.011, "{} {:?} hole {}", board.id, pins, hole.number);
                }
            }
        }
    }
    // the Nano with its headers down: its four pins stand too near the rows and go unused
    let nano = Board::find("nano-classic").unwrap();
    assert_eq!(CaseSpec { board: Some(nano), pins: Pins::Down, ..CaseSpec::default() }.board_applied().holes().len(), 0);
    assert_eq!(CaseSpec { board: Some(nano), pins: Pins::Up, ..CaseSpec::default() }.board_applied().holes().len(), 4);
}

/// A board of the catalogue whose holes are too near its edge for the clearance asked: the
/// refusal names the clearance, which the person can change, not the board's holes, which are
/// greyed (the review of 2026-12-05, S2).
#[test]
fn a_catalogue_board_s_refusal_names_a_field_that_is_open() {
    let b = Board::find("lolin-s2-mini").unwrap();
    let spec = CaseSpec { board: Some(b), screw: b.screw(), ..CaseSpec::default() }.with(&crate::field::CLEARANCE, 0.2);
    let r = spec.settled().unwrap_err();
    assert_eq!(r.field, "clearance");
    assert!(r.message.starts_with("Clearance round the board 0.2 mm is too small for the holes of the LOLIN S2 mini (hole 1 across 22.9 mm is too large for M2 screws"), "{}", r.message);
    let (_, range) = r.message.rsplit_once(": use ").unwrap();
    let least: f64 = range.split(' ').next().unwrap().parse().unwrap();
    assert!(spec.with(&crate::field::CLEARANCE, least).settled().is_ok());
    assert!(spec.with(&crate::field::CLEARANCE, least - 0.01).settled().is_err());
    // over every board, every refusal at the smallest clearance names an open field
    let set = ["board_length", "board_width", "overhang", "hole_diameter", "holes", "hole_list", "hole_spacing_along", "hole_spacing_across", "hole_offset_along", "hole_offset_across"];
    for board in BOARDS {
        for pins in Pins::ALL {
            let spec = case_for(board, pins, Addon::None).with(&crate::field::CLEARANCE, 0.2);
            if let Err(r) = spec.settled() {
                assert!(!set.contains(&r.field), "{} {:?}: {}", board.id, pins, r.message);
            }
        }
    }
}

/// A board's own connector opening, in a group cut over a standoff, is not told to raise its
/// lower edge, which would leave the connector behind the wall (the review of 2026-12-05, F4):
/// the refusal leaves the advice out for a group that holds one (`is_connector_opening`).
#[test]
fn a_board_s_connector_openings_are_known_as_such() {
    use crate::opening::Opening;
    let pi = Board::find("raspberry-pi-4b").unwrap();
    let spec = case_for(pi, Pins::Up, Addon::None).settled().unwrap();
    let own = pi.openings(spec.board_thickness());
    assert!(own.iter().all(|o| spec.is_connector_opening(o)));
    // one moved, raised or widened is the person's
    let usb = own[0];
    for o in [Opening { position: usb.position + 1.0, ..usb }, Opening { above: usb.above + 0.5, ..usb }, Opening { width: usb.width + 1.0, ..usb }] {
        assert!(!spec.is_connector_opening(&o));
    }
    // a case of one's own board has none
    assert!(!CaseSpec::default().is_connector_opening(&usb));
}

/// The values the review of 2026-12-05 corrected, each from its maker's file; where two of the
/// maker's sources disagree, the one that gives more room.
#[test]
fn the_reviewed_values_are_the_makers() {
    let board = |id: &str| Board::find(id).unwrap();
    let connector = |id: &str, name: &str| *board(id).connectors.iter().find(|c| c.name == name).unwrap();
    // Arduino, UNO R4 Minima datasheet and its STEP model: the barrel jack 11.1 high
    assert_eq!(connector("uno-r4-minima", "DC barrel jack 2.1/5.5").height, 11.1);
    // Raspberry Pi 5 mechanical drawing and STEP model: the power button's body from 0.45 under
    // the board's top to 3.3 above; the microSD card stands 1.7 past the edge; the Ethernet
    // socket's top 13.9 above the board
    let button = connector("raspberry-pi-5", "Power button");
    assert_eq!((button.bottom, button.height), (-0.45, 3.75));
    assert_eq!(connector("raspberry-pi-5", "microSD socket").out, 1.7);
    let rj45 = connector("raspberry-pi-5", "Ethernet RJ45");
    assert_eq!(rj45.bottom + rj45.height, 13.9);
    // Arduino Nano datasheet: the Mini-B kept 4.3 high, the higher of the two sources
    assert_eq!(connector("nano-classic", "USB Mini-B").height, 4.3);
    // Arduino Due Eagle file DUE_V02g.brd: the lower row to 92.71, the upper row 17.53 to 87.63;
    // its jack (package POWERSUPPLY_DC-21MM placed as on the Leonardo) at 8.31
    let due = board("due");
    assert_eq!(due.rows[0].x1, 92.71);
    assert!(due.rows.iter().any(|z| (z.x0, z.x1, z.y0, z.y1) == (17.53, 87.63, 49.53, 52.07)));
    assert_eq!(connector("due", "Barrel jack 2.1 mm").centre, 8.31);
    // WeAct MiniF4x1Cx board shape drawing: the pin rows from 0.13 to 50.93
    assert!(board("stm32-black-pill").rows.iter().all(|z| (z.x0, z.x1) == (0.13, 50.93)));
    // micro:bit assembly drawing DWG 1.48: five 4 mm ring holes 6.86 from the edge connector's edge;
    // the reset button is on the back face, no edge opening
    let microbit = board("microbit-v2");
    assert_eq!(microbit.holes, &[(4.21, 6.86), (14.37, 6.86), (25.8, 6.86), (37.23, 6.86), (47.39, 6.86)]);
    assert_eq!(microbit.hole_diameter, 4.0);
    assert!(microbit.connectors.iter().all(|c| !c.name.contains("reset")));
    // PJRC's Teensy 4.1 drawing gives no microSD size: size and holes
    assert_eq!(board("teensy-4-1").quality, Quality::SizeAndHoles);
    // BeagleBone Black SRM and the Rev C drill file: the microSD socket's centre at 37.3
    assert_eq!(connector("beaglebone-black", "microSD socket").centre, 37.3);
    // Arduino Leonardo Eagle file Leonardo_Rev3d.brd: the jack's centre at 8.31
    assert_eq!(connector("leonardo", "Barrel jack 2.1 mm").centre, 8.31);
    // Arduino Nano 33 IoT datasheet: 44 long
    assert_eq!(board("nano-33-iot").length, 44.0);
    // Arduino GIGA R1 WiFi PCB file: the USB-A socket's top 7.78 above the board, 2.4 past the edge
    let usb = connector("giga-r1-wifi", "USB-A host");
    assert_eq!((usb.bottom + usb.height, usb.out), (7.78, 2.4));
    // LOLIN D1 mini V4 dimension drawing: the I2C socket on the Front at 3.7; corners 1 at the USB end
    let d1 = board("lolin-d1-mini");
    let i2c = connector("lolin-d1-mini", "I2C socket");
    assert_eq!((i2c.wall, i2c.centre), (Wall::Front, 3.7));
    assert_eq!(d1.corner_radius, 1.0);
}

/// The review of 2026-12-05, S2: the clearance a catalogue board's refusal suggests builds with
/// the board's own openings (the Pico without headers at 0.2: 0.85, not 0.75).
#[test]
fn a_suggested_clearance_builds_with_the_board_s_openings() {
    let mut checked = 0;
    for board in BOARDS {
        for pins in board.pins_offered() {
            let spec = CaseSpec { board: Some(board), pins, ..CaseSpec::default() }.with(&crate::field::CLEARANCE, 0.2);
            let Err(refusal) = spec.settled() else { continue };
            if refusal.field != crate::field::CLEARANCE.key {
                continue;
            }
            let least: f64 = refusal.message.rsplit_once(": use ").unwrap().1.split(" to ").next().unwrap().parse().unwrap();
            let settled = spec.with(&crate::field::CLEARANCE, least).settled().unwrap();
            assert!(settled.layout(&board.openings(settled.board_thickness())).is_ok(), "{} {pins:?}: {}", board.id, refusal.message);
            checked += 1;
        }
    }
    assert!(checked > 0);
    let pico = CaseSpec { board: Board::find("raspberry-pi-pico"), pins: Pins::None, ..CaseSpec::default() }.with(&crate::field::CLEARANCE, 0.2);
    assert!(pico.settled().unwrap_err().message.ends_with("use 0.85 to 10 mm."), "{}", pico.settled().unwrap_err().message);
}
