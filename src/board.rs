//! Choosing a board and opening it: an LED-Wiz, or a simulated one.

use std::fs::{File, OpenOptions};
use std::io::{self, Write};
use std::path::PathBuf;

use clap::Args;
use ledwiz::{Device, LedWiz, Packet, Transport};

use crate::engine::Engine;

pub type Result<T> = std::result::Result<T, String>;

/// A board to choose.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Found {
    Usb(Device),
    /// Writes what it is told to a file, if there is one.
    Sim(Option<PathBuf>),
}

impl Found {
    fn unit(&self) -> u8 {
        match self {
            Self::Usb(device) => device.unit,
            Self::Sim(_) => 1,
        }
    }

    /// Where it is.
    fn place(&self) -> &str {
        match self {
            Self::Usb(device) => &device.path,
            Self::Sim(_) => "demo",
        }
    }
}

impl std::fmt::Display for Found {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Usb(device) => device.fmt(f),
            Self::Sim(_) => write!(f, "Simulated LED-Wiz, unit 1"),
        }
    }
}

/// Takes the packets a real board would, and optionally writes them down.
struct Sim(Option<File>);

impl Sim {
    fn open(log: Option<&PathBuf>) -> io::Result<Self> {
        let open = |path| OpenOptions::new().create(true).append(true).open(path);
        log.map(open).transpose().map(Self)
    }
}

impl Transport for Sim {
    fn write(&mut self, packet: &Packet) -> io::Result<()> {
        let Some(file) = &mut self.0 else {
            return Ok(());
        };
        let line: Vec<String> = packet.iter().map(|b| format!("{b:02x}")).collect();
        writeln!(file, "{}", line.join(" "))
    }
}

/// Words for people.
fn explain(error: &ledwiz::Error) -> String {
    match error {
        ledwiz::Error::InUse(users) => {
            format!("it is in use by {}: close that first", users.join(", "))
        }
        ledwiz::Error::Open { .. } if cfg!(target_os = "linux") => {
            format!("{error}. If that is about permission, install the udev rule from the README")
        }
        _ => error.to_string(),
    }
}

#[derive(Debug, Clone, Default, Args)]
pub struct Choice {
    /// Use a simulated LED-Wiz.
    #[arg(long, global = true)]
    pub demo: bool,
    /// With --demo: a file to write what the board is told to.
    #[arg(long, global = true, value_name = "FILE", requires = "demo")]
    pub demo_log: Option<PathBuf>,
    /// The LED-Wiz to use, by its unit number in `list`. Left out, it is
    /// the first one.
    #[arg(long, global = true, value_name = "N")]
    pub unit: Option<u8>,
}

impl Choice {
    pub fn boards(&self) -> Result<Vec<Found>> {
        if self.demo {
            return Ok(vec![Found::Sim(self.demo_log.clone())]);
        }
        let devices = ledwiz::find().map_err(|e| explain(&e))?;
        Ok(devices.into_iter().map(Found::Usb).collect())
    }

    pub fn suits(&self, board: &Found) -> bool {
        self.unit.is_none_or(|u| u == board.unit())
    }

    pub fn chosen(&self) -> Result<Found> {
        self.boards()?
            .into_iter()
            .find(|b| self.suits(b))
            .ok_or_else(|| match self.unit {
                Some(unit) => format!("there is no LED-Wiz with unit number {unit}"),
                None => "no LED-Wiz found".into(),
            })
    }
}

/// One line for each board.
pub fn list(boards: &[Found]) -> String {
    if boards.is_empty() {
        return "No LED-Wiz found.".into();
    }
    let line = |board: &Found| {
        let users = match board {
            Found::Usb(device) => device.users(),
            Found::Sim(_) => Vec::new(),
        };
        let used = if users.is_empty() {
            String::new()
        } else {
            format!(", in use by {}", users.join(", "))
        };
        format!("{board} ({}){used}", board.place())
    };
    boards.iter().map(line).collect::<Vec<_>>().join("\n")
}

fn simulated(log: Option<&PathBuf>) -> ledwiz::Result<LedWiz<Sim>> {
    LedWiz::new(Sim::open(log).map_err(ledwiz::Error::Send)?)
}

/// Opens a board, unless something else is using it. Everything is off
/// after that.
pub fn connect(found: &Found, run: &str) -> Result<Engine> {
    let failed = |e: ledwiz::Error| format!("{found}: {}", explain(&e));
    let engine = match found {
        Found::Usb(device) => Engine::start(device.open().map_err(failed)?),
        Found::Sim(log) => Engine::start(simulated(log.as_ref()).map_err(failed)?),
    };
    log::info!("{found} is ready, everything is off, run {run}");
    Ok(engine)
}
