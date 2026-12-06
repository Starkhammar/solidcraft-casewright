//! The board catalogue: boards whose numbers come from their makers, each with its outline,
//! mounting holes, connectors (made into openings with room for the plug's moulding), pin-header
//! rows and the height of what stands on it; and the add-ons that stack on a board or stand on
//! it and need more room above it.
//!
//! Each board says how good its numbers are (`Quality`): "complete" when the maker gives the
//! outline, the holes and the connectors' places and sizes; "size and holes" when the maker gives
//! the outline and the holes but not every connector's size (a typical size is used, marked in
//! `boards.rs`); "typical" for a board no maker draws (clones), whose numbers are typical ones.
//! Boards whose numbers were not found are not in the catalogue.

mod boards;

use crate::opening::{Opening, Shape, Wall};
use crate::screw::Screw;
use crate::shown;
pub use boards::BOARDS;

/// How good a board's numbers are.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Quality {
    Complete,
    SizeAndHoles,
    Typical,
}

impl Quality {
    pub fn name(&self) -> &'static str {
        match self {
            Quality::Complete => "complete",
            Quality::SizeAndHoles => "size and holes",
            Quality::Typical => "typical",
        }
    }
}

/// What plugs into a connector: it sets the opening's size, the room the plug's moulding needs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Plug {
    UsbC,
    MicroUsb,
    MiniUsb,
    /// A USB-A socket, single or a double stack.
    UsbA,
    UsbB,
    Ethernet,
    MicroHdmi,
    MiniHdmi,
    Hdmi,
    Audio,
    Barrel,
    /// A memory card in its slot.
    Card,
    Button,
    /// A small side-entry socket (JST, Qwiic, STEMMA QT).
    Socket,
    /// A ribbon cable's connector at the edge.
    Ribbon,
}

/// A connector at the board's edge: the wall it faces, where along it its centre is (from the
/// board's corner), its body's width and height, how far above the board's top its body starts,
/// and whether it hangs under the board instead.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Connector {
    pub name: &'static str,
    pub wall: Wall,
    pub plug: Plug,
    pub centre: f64,
    pub width: f64,
    pub height: f64,
    pub bottom: f64,
    pub under: bool,
    /// How far its body stands past the board's edge (negative: set back), for the fit check's
    /// model of the board.
    pub out: f64,
}

/// The room round a plug's moulding: a USB-C plug 12.5 x 7, a micro-USB plug 11 x 7.5 (the
/// project's numbers); the USB-A stacks 15.5 wide and the Ethernet socket 17 wide, each 1 higher
/// than its body (the Raspberry Pi 4 case's, ruling (e) of the plan: 14.5 to 14.7 across a
/// stack's mouth tabs).
pub const USB_C_ROOM: (f64, f64) = (12.5, 7.0);
pub const MICRO_USB_ROOM: (f64, f64) = (11.0, 7.5);

impl Connector {
    /// The height of the body's middle above the board's top (negative under the board).
    fn middle(&self, thickness: f64) -> f64 {
        if self.under {
            -thickness - self.bottom - self.height / 2.0
        } else {
            self.bottom + self.height / 2.0
        }
    }

    /// The body's lower face above the board's top.
    fn lowest(&self, thickness: f64) -> f64 {
        if self.under {
            -thickness - self.bottom - self.height
        } else {
            self.bottom
        }
    }

    /// The opening for this connector, numbered `number`, on a board `thickness` thick.
    pub fn opening(&self, number: u32, thickness: f64) -> Opening {
        let middle = self.middle(thickness);
        let centred = |width: f64, height: f64| (Shape::Rounded, width, height, middle - height / 2.0);
        let from_below = |width: f64, height: f64| (Shape::Rounded, width, height, self.lowest(thickness) - 0.5);
        let (shape, width, height, above) = match self.plug {
            Plug::UsbC => centred(USB_C_ROOM.0, USB_C_ROOM.1),
            Plug::MicroUsb => centred(MICRO_USB_ROOM.0, MICRO_USB_ROOM.1),
            Plug::MiniUsb => centred(12.0, 8.5),
            Plug::MicroHdmi => centred(13.0, 8.0),
            Plug::MiniHdmi => centred(15.0, 9.0),
            Plug::Hdmi => centred(21.0, 11.0),
            Plug::UsbA => from_below((self.width + 2.0).max(15.5), self.height + 1.0),
            Plug::Ethernet => from_below((self.width + 1.5).max(17.0), self.height + 1.0),
            Plug::UsbB => from_below((self.width + 1.2).max(13.0), (self.height + 1.0).max(12.0)),
            Plug::Audio => (Shape::Round, 7.0, 7.0, middle - 3.5),
            // the jack's body stands past the board's edge into the wall (the Uno's 1.8 mm):
            // the opening takes the body and the plug, as for USB-B
            Plug::Barrel => from_below((self.width + 1.0).max(10.0), (self.height + 1.0).max(10.0)),
            Plug::Card if self.under => (Shape::Rectangle, self.width + 3.0, 4.0, -thickness - 4.0),
            Plug::Card => (Shape::Rectangle, self.width + 3.0, 3.5, -0.5),
            Plug::Button => (Shape::Round, 5.0, 5.0, middle - 2.5),
            Plug::Socket => centred(self.width + 2.0, self.height + 2.0),
            Plug::Ribbon => (Shape::Rectangle, self.width + 1.0, 3.0, -0.5),
        };
        let rounding = if shape == Shape::Rounded { 1.0 } else { 0.0 };
        Opening {
            number,
            wall: self.wall,
            shape,
            width: crate::rounded(width),
            height: crate::rounded(height),
            position: crate::rounded(self.centre),
            across: 0.0,
            above: crate::rounded(above),
            rounding,
        }
    }
}

/// A strip of the board that a pin-header row stands on, in the board's frame (x along its
/// length, y across, from its first corner).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Zone {
    pub x0: f64,
    pub x1: f64,
    pub y0: f64,
    pub y1: f64,
}

/// What pin headers a board has.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Headers {
    /// None, or none the catalogue knows of.
    None,
    /// Soldered on the board's top by its maker (a Raspberry Pi's GPIO header, an Uno's sockets).
    Fixed,
    /// Soldered by the person, pointing up or down, or left off.
    Loose,
}

/// How the person's pin headers point.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Pins {
    None,
    #[default]
    Up,
    Down,
}

/// How far a pin header reaches under the board's underside when it points down: its plastic
/// (2.5) and the pins (6.0) of a common 2.54 mm header, a typical value; and the air under it.
pub const PINS_DOWN: f64 = 8.5;
/// How far the pins of a header that points up stand out under the board: a typical value.
pub const PIN_TAILS: f64 = 2.5;
/// The air between what hangs under a board and the floor.
pub const AIR_BELOW: f64 = 0.5;

impl Pins {
    pub const ALL: [Pins; 3] = [Pins::None, Pins::Up, Pins::Down];
    pub const KEY: &'static str = "headers";
    pub const TITLE: &'static str = "Headers";
    /// Create Case's default (the manifest's).
    pub const DEFAULT: Pins = Pins::Up;

    pub fn name(&self) -> &'static str {
        match self {
            Pins::None => "none",
            Pins::Up => "up",
            Pins::Down => "down",
        }
    }

    pub fn from_name(name: &str) -> Option<Pins> {
        Pins::ALL.into_iter().find(|p| p.name() == name)
    }
}

/// A part on the board's top that the cover may press on, with a post under the board below it:
/// what holds the far end of a board whose end is an overhang and whose long edges carry pin
/// rows (the ESP32 module's shield). Its centre in the board's frame and its top above the board.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Press {
    pub x: f64,
    pub y: f64,
    pub top: f64,
    /// Where along the board the post under it stands.
    pub post_x: f64,
}

/// Which add-ons a board takes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Family {
    /// A Raspberry Pi with the 40-pin header and the HAT's holes (3 B+, 3 A+, 4 B).
    PiHat,
    /// The Raspberry Pi 5: a HAT, the Active Cooler, a HAT+ over it.
    Pi5,
    /// The Arduino Uno's shape: shields.
    Uno,
    Feather,
    Other,
}

/// A board of the catalogue.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Board {
    pub id: &'static str,
    pub name: &'static str,
    pub quality: Quality,
    pub length: f64,
    pub width: f64,
    /// None where the maker gives none: the person measures theirs.
    pub thickness: Option<f64>,
    pub corner_radius: f64,
    pub holes: &'static [(f64, f64)],
    pub hole_diameter: f64,
    /// How far a module's antenna stands past the board's far end; it is part of the length.
    pub overhang: f64,
    pub connectors: &'static [Connector],
    /// Connectors Create Case leaves closed, which Add Opening offers by name.
    pub on_request: &'static [&'static str],
    pub headers: Headers,
    pub rows: &'static [Zone],
    pub tallest_above: Option<f64>,
    pub tallest_below: Option<f64>,
    pub press: Option<Press>,
    pub family: Family,
}

/// Add Opening's connector choice for an opening of one's own size and place.
pub const OWN: &str = "my own";
pub const CONNECTOR_KEY: &str = "connector";
pub const CONNECTOR_TITLE: &str = "Connector";

/// Add Opening's connector choices: one's own, then every connector name of the catalogue, in
/// the order of their names (a board's own are offered among them in that order).
pub fn connector_choices() -> Vec<&'static str> {
    let mut names: Vec<&'static str> = BOARDS.iter().flat_map(|b| b.connectors.iter().map(|c| c.name)).collect();
    names.sort_unstable();
    names.dedup();
    std::iter::once(OWN).chain(names).collect()
}

/// The board choice for a case with no board: an inside size only.
pub const NO_BOARD: &str = "No board (inside size only)";

/// The board choice that leaves every field free.
pub const CUSTOM: &str = "Custom";
pub const BOARD_KEY: &str = "board";
pub const BOARD_TITLE: &str = "Board";

impl Board {
    /// The board as the dialog offers it: its name and how good its numbers are.
    pub fn choice(&self) -> String {
        format!("{} ({})", self.name, self.quality.name())
    }

    /// The board of a choice, or of its id. Only the choice's text reaches the plugin from
    /// SolidCraft: the Board field is an enum of the choices, and SolidCraft refuses anything else
    /// before the run (an id with `must be one of ...`; the review of 2026-12-05, S4). The id is
    /// for the native tests and the campaigns. None for Custom.
    pub fn find(text: &str) -> Option<&'static Board> {
        BOARDS.iter().find(|b| b.choice() == text || b.id == text)
    }

    /// The choice of a board of one's own whose fields started from this one's: "Custom (from
    /// Raspberry Pi 4 Model B)".
    pub fn custom_from(&self) -> String {
        format!("{CUSTOM} (from {})", self.name)
    }

    /// The board a "Custom (from ...)" choice started from, by its name (or its id, for the native
    /// tests: SolidCraft passes only the enum's text, see `find`).
    pub fn find_from(text: &str) -> Option<&'static Board> {
        let name = text.strip_prefix(CUSTOM)?.trim_start().strip_prefix("(from ")?.strip_suffix(')')?;
        BOARDS.iter().find(|b| b.name == name || b.id == name)
    }

    /// Every choice of the dialog, Custom first, each board followed by its "Custom (from ...)".
    pub fn choices() -> Vec<String> {
        [CUSTOM.to_string(), NO_BOARD.to_string()].into_iter().chain(BOARDS.iter().flat_map(|b| [b.choice(), b.custom_from()])).collect()
    }

    /// The choices the dialog shows: Custom, the boards, and only the "Custom (from ...)" of the
    /// board chosen (`from`), when one is.
    pub fn choices_shown(from: Option<&Board>) -> Vec<String> {
        let mut shown = vec![CUSTOM.to_string(), NO_BOARD.to_string()];
        for b in BOARDS {
            shown.push(b.choice());
            if from.is_some_and(|f| f.id == b.id) {
                shown.push(b.custom_from());
            }
        }
        shown
    }

    /// The board's length with the overhang: what the case is made round.
    pub fn whole_length(&self) -> f64 {
        self.length + self.overhang
    }

    /// The openings for every connector, numbered from 1, on a board `thickness` thick.
    ///
    /// An opening that would reach past the board's edge (a plug's room at a connector near a
    /// corner) is narrowed to the edge, but never to less than the connector's body and 1 mm.
    /// The openings Create Case makes: every connector's but those on request, numbered from 1.
    pub fn openings(&self, thickness: f64) -> Vec<Opening> {
        let mut made: Vec<Opening> = self.all_openings(thickness).into_iter().zip(self.connectors).filter(|(_, c)| !self.on_request.contains(&c.name)).map(|(o, _)| o).collect();
        for (i, o) in made.iter_mut().enumerate() {
            o.number = i as u32 + 1;
        }
        made
    }

    /// Every connector's opening, those on request too, numbered from 1 in the catalogue's order.
    pub fn all_openings(&self, thickness: f64) -> Vec<Opening> {
        self.connectors
            .iter()
            .enumerate()
            .map(|(i, c)| {
                let mut o = c.opening(i as u32 + 1, thickness);
                let span = if matches!(c.wall, Wall::Left | Wall::Right) { self.width } else { self.whole_length() };
                // a hair inside the edge: an opening's edge on the corner leg's limit is refused
                let half = c.centre.min(span - c.centre) - 0.05;
                if o.shape != Shape::Round && o.width / 2.0 > half {
                    o.width = crate::rounded((2.0 * half).max(c.width + 1.0).min(o.width));
                    o.rounding = o.rounding.min(o.width.min(o.height) / 2.0);
                }
                o
            })
            .collect()
    }

    /// The opening for the connector named `name`, numbered `number`, as Create Case makes it.
    pub fn opening_of(&self, name: &str, number: u32, thickness: f64) -> Option<Opening> {
        let at = self.connectors.iter().position(|c| c.name == name)?;
        Some(Opening { number, ..self.all_openings(thickness)[at] })
    }

    /// How the headers may point: up only for headers the maker solders on the top.
    pub fn pins_offered(&self) -> Vec<Pins> {
        match self.headers {
            Headers::Fixed => vec![Pins::Up],
            _ => Pins::ALL.to_vec(),
        }
    }

    /// The board screws that pass its holes: all for a board without holes (they hold the
    /// cover only), none when its holes take locating pins.
    pub fn screws_that_fit(&self) -> Vec<Screw> {
        if self.holes.is_empty() {
            return Screw::ALL.to_vec();
        }
        Screw::ALL.into_iter().filter(|s| crate::hundredths(s.nominal()) <= crate::hundredths(self.hole_diameter)).collect()
    }

    /// The default board screw: the largest that passes the holes, else the smallest.
    pub fn screw(&self) -> Screw {
        let fit = self.screws_that_fit();
        if fit.is_empty() || self.holes.is_empty() {
            return if fit.contains(&Screw::M2_5) { Screw::M2_5 } else { Screw::M2 };
        }
        *fit.last().expect("one fits")
    }

    /// The least standoff: room under the board for what hangs there (the maker's tallest part,
    /// the pins of headers, a connector under the board and its opening's notch) and air.
    pub fn least_standoff(&self, pins: Pins, thickness: f64) -> f64 {
        let mut least = self.tallest_below.unwrap_or(0.0);
        if self.headers == Headers::Loose || self.headers == Headers::Fixed {
            least = least.max(match pins {
                Pins::None => 0.0,
                Pins::Up => PIN_TAILS,
                Pins::Down => PINS_DOWN,
            });
        }
        for c in self.connectors.iter().filter(|c| c.under) {
            let o = c.opening(1, thickness);
            least = least.max(-(o.above) - thickness).max(c.bottom + c.height);
        }
        crate::step_up(least + AIR_BELOW)
    }

    /// The room the board's own parts need above it, and its openings with the wall the cover
    /// needs over a notch.
    pub fn least_room(&self, thickness: f64) -> f64 {
        let openings = self.openings(thickness);
        let tops = openings.iter().map(|o| o.above + if o.shape == Shape::Round { o.width } else { o.height } + crate::opening::NOTCH_STRIP);
        tops.fold(self.tallest_above.unwrap_or(0.0), f64::max)
    }
}

/// An add-on that needs more room above the board: a board stacked on spacers over it (sharing
/// its holes: the cover's columns then come down onto it), or a part that stands on the board.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Addon {
    #[default]
    None,
    Hat,
    HatPlusOverCooler,
    ActiveCooler,
    Shield,
    FeatherWing,
    OwnBoard,
    FanOrHeatsink,
}

/// How thick an add-on's board is taken to be: makers give none (a typical value).
pub const ADDON_BOARD: f64 = 1.6;
/// The air left over an add-on's tallest part.
pub const AIR_ABOVE: f64 = 0.5;

impl Addon {
    pub const ALL: [Addon; 8] = [
        Addon::None,
        Addon::Hat,
        Addon::HatPlusOverCooler,
        Addon::ActiveCooler,
        Addon::Shield,
        Addon::FeatherWing,
        Addon::OwnBoard,
        Addon::FanOrHeatsink,
    ];
    pub const KEY: &'static str = "addon";
    pub const TITLE: &'static str = "Add-on";

    pub fn name(&self) -> &'static str {
        match self {
            Addon::None => "none",
            Addon::Hat => "HAT",
            Addon::HatPlusOverCooler => "HAT+ over the Active Cooler",
            Addon::ActiveCooler => "Active Cooler",
            Addon::Shield => "shield",
            Addon::FeatherWing => "FeatherWing",
            Addon::OwnBoard => "own board on spacers",
            Addon::FanOrHeatsink => "fan or heatsink",
        }
    }

    pub fn from_name(name: &str) -> Option<Addon> {
        Addon::ALL.into_iter().find(|a| a.name() == name)
    }

    /// A board on spacers over the board, at its holes.
    pub fn stacked(&self) -> bool {
        matches!(self, Addon::Hat | Addon::HatPlusOverCooler | Addon::Shield | Addon::FeatherWing | Addon::OwnBoard)
    }

    /// The least spacing between the boards, by the maker where one says: the HAT drawing's
    /// 8 mm, the HAT+ advice of 15 over the Active Cooler, the Uno's sockets 8.5 high.
    pub fn least_spacing(&self) -> f64 {
        match self {
            Addon::Hat => 8.0,
            Addon::HatPlusOverCooler => 15.0,
            Addon::Shield => 8.5,
            Addon::FeatherWing | Addon::OwnBoard => 2.0,
            _ => 0.0,
        }
    }

    /// The spacing a new case starts with: the HAT+ advice's ideal 16 over the Active Cooler;
    /// for a HAT, a shield and a FeatherWing 11, a typical value (a socket strip on the add-on's
    /// underside over the board's 8.5 mm header or sockets: makers give none); measured, it
    /// is the person's.
    pub fn spacing(&self) -> f64 {
        match self {
            Addon::HatPlusOverCooler => 16.0,
            Addon::Hat | Addon::Shield | Addon::FeatherWing => 11.0,
            Addon::OwnBoard => 10.0,
            _ => 0.0,
        }
    }

    /// The height of the add-on's parts a new case starts with: for the Active Cooler its
    /// maker's 13.7, else a typical value to be measured.
    pub fn parts(&self) -> f64 {
        match self {
            Addon::ActiveCooler => 13.7,
            Addon::FanOrHeatsink => 10.0,
            _ => 5.0,
        }
    }

    /// Whether the add-on fits the board (Custom: none), and why not.
    pub fn fits(&self, board: Option<&Board>, held_by_screws: bool) -> Result<(), String> {
        let family = board.map(|b| b.family);
        let wanted = match self {
            Addon::None | Addon::FanOrHeatsink => return Ok(()),
            Addon::Hat => {
                if matches!(family, Some(Family::PiHat | Family::Pi5)) {
                    return Ok(());
                }
                "a HAT fits a Raspberry Pi with the 40-pin header and the HAT's holes (3 B+, 3 A+, 4 B, 5)"
            }
            Addon::HatPlusOverCooler | Addon::ActiveCooler => {
                if family == Some(Family::Pi5) {
                    return Ok(());
                }
                "the Active Cooler fits the Raspberry Pi 5 only"
            }
            Addon::Shield => {
                if family == Some(Family::Uno) {
                    return Ok(());
                }
                "a shield fits a board of the Arduino Uno's shape (Uno, Leonardo, Mega, Due, GIGA)"
            }
            Addon::FeatherWing => {
                if family == Some(Family::Feather) {
                    return Ok(());
                }
                "a FeatherWing fits a Feather"
            }
            Addon::OwnBoard => {
                if held_by_screws {
                    return Ok(());
                }
                "a board on spacers needs a board held by two screws or more: pressers would come down onto it"
            }
        };
        Err(format!("{}: {wanted}", self.name()))
    }

    /// The spacing's range message part: the least by the maker.
    pub fn spacing_note(&self) -> String {
        format!("{} needs at least {} mm between the boards", self.name(), shown(self.least_spacing()))
    }
}

#[cfg(test)]
mod tests;
