//! The command line, for next to an open cabinet: over SSH from a phone or
//! a laptop.

use std::io::{BufRead, Write};
use std::path::PathBuf;

use clap::{Parser, Subcommand, ValueEnum};

use crate::board::{self, Choice, Result, connect};
use crate::engine::{Engine, Pulse};
use crate::run::Run;
use crate::ui;

/// Switches the outputs of an LED-Wiz on for a moment, to see what they do.
/// Opens a window when no command is given.
#[derive(Debug, Parser)]
#[command(version)]
pub struct Options {
    #[command(subcommand)]
    pub command: Option<Command>,
    #[command(flatten)]
    pub board: Choice,
    /// How large to draw everything, 1 being normal.
    #[arg(long, value_name = "FACTOR", value_parser = ui::parse_zoom)]
    pub zoom: Option<f32>,
    /// Write a picture of the window to a PNG file and quit.
    #[arg(long, value_name = "FILE")]
    pub screenshot: Option<PathBuf>,
}

/// How long an output is on.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, ValueEnum)]
pub enum Test {
    #[default]
    Short,
    Second,
    Fade,
}

impl Test {
    pub const ALL: &[Self] = &[Self::Short, Self::Second, Self::Fade];

    pub fn pulse(self, output: u8) -> Pulse {
        match self {
            Self::Short => Pulse::short(output),
            Self::Second => Pulse::second(output),
            Self::Fade => Pulse::fade(output),
        }
    }
}

impl std::fmt::Display for Test {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Short => "0.1 second: safe for everything",
            Self::Second => "1 second: motors and lights",
            Self::Fade => "Fade: lights only",
        })
    }
}

#[derive(Debug, Clone, Subcommand)]
pub enum Command {
    /// List the LED-Wiz boards that are plugged in.
    List,
    /// Switch one output on for a moment.
    Pulse {
        #[arg(value_parser = clap::value_parser!(u8).range(1..=32))]
        output: u8,
        /// "second" is too long for a solenoid.
        #[arg(long, value_enum, default_value_t = Test::Short, hide_default_value = true)]
        test: Test,
    },
    /// Go through the outputs, one each time Enter is pressed.
    Walk {
        /// The first output.
        #[arg(long, default_value_t = 1, value_parser = clap::value_parser!(u8).range(1..=32))]
        from: u8,
        /// The last output.
        #[arg(long, default_value_t = 32, value_parser = clap::value_parser!(u8).range(1..=32))]
        to: u8,
    },
    /// Switch everything off.
    Off,
}

/// Logs the start and the end of what is done.
fn logged(name: String, work: impl FnOnce(&str) -> Result<String>) -> Result<String> {
    let run = Run::start(name);
    let result = work(&run.id);
    run.end(result.as_deref().map_err(String::as_str));
    result
}

fn with_board(
    name: String,
    options: &Options,
    work: impl FnOnce(&Engine) -> Result<String>,
) -> Result<()> {
    let done = logged(name, |run| {
        let engine = connect(&options.board.chosen()?, run)?;
        let stop = engine.stopper();
        let id = run.to_owned();
        ctrlc::set_handler(move || {
            stop();
            log::warn!("interrupted, run {id}");
            std::process::exit(130);
        })
        .map_err(|e| e.to_string())?;
        work(&engine)
    })?;
    println!("Done: {done}");
    Ok(())
}

pub fn run(command: &Command, options: &Options) -> Result<()> {
    match command {
        Command::List => logged("ledwiz-tester list".into(), |_| {
            let boards = options.board.boards()?;
            println!("{}", board::list(&boards));
            Ok(format!("boards found: {}", boards.len()))
        })
        .map(|_| ()),
        Command::Pulse { output, test } => {
            with_board(format!("ledwiz-tester pulse {output}"), options, |engine| {
                let pulse = test.pulse(*output);
                let ms = pulse.time().as_millis();
                engine.pulse_and_wait(pulse)?;
                Ok(format!("output {output} was on for {ms} ms"))
            })
        }
        Command::Walk { from, to } => with_board(
            format!("ledwiz-tester walk {from}-{to}"),
            options,
            |engine| walk(engine, *from, *to),
        ),
        // Connecting does it.
        Command::Off => with_board("ledwiz-tester off".into(), options, |_| {
            Ok("everything is off".into())
        }),
    }
}

fn walk(engine: &Engine, from: u8, to: u8) -> Result<String> {
    println!("Keep your hands out of the cabinet.");
    println!("Enter: the next output   r: the same one again   q: quit");
    let mut lines = std::io::stdin().lock().lines();
    let mut last = None;
    let mut tested = 0;
    loop {
        let next = last.map_or(from, |l: u8| l + 1);
        if next > to {
            print!("That was the last one. r or Enter: ");
        } else {
            print!("Next is output {next}: ");
        }
        std::io::stdout().flush().map_err(|e| e.to_string())?;
        let Some(Ok(answer)) = lines.next() else {
            break;
        };
        let output = match (answer.trim(), last) {
            ("q", _) => break,
            ("r", Some(last)) => last,
            _ if next > to => break,
            _ => {
                tested += 1;
                next
            }
        };
        println!("Output {output}");
        engine.pulse_and_wait(Test::Short.pulse(output))?;
        last = Some(output);
    }
    println!();
    Ok(format!("{tested} outputs tested"))
}
