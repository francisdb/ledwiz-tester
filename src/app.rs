//! The window.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use iced::widget::{button, column, container, pick_list, row, space, text};
use iced::window::{self, Screenshot};
use iced::{Alignment, Element, Length, Size, Subscription, Task, Theme, keyboard};

use crate::board::{Choice, Found, connect};
use crate::cli::{Options, Test};
use crate::engine::{Engine, State};
use crate::ui::{self, card, fitting_zoom, note, small, write_png};

type Piece<'a> = Element<'a, Message>;
const GAP: f32 = 12.0;
const WIDTH: f32 = 860.0;
pub const SIZE: Size = Size::new(WIDTH, 460.0);
const OUTPUTS: u8 = ledwiz::OUTPUTS as u8;
const COLUMNS: u8 = 8;
/// As high as a finger needs, also on a screen as large as a playfield.
const HIGH: f32 = 64.0;

#[derive(Debug, Clone)]
pub enum Message {
    Tick,
    Refresh,
    Connect(Found),
    Choose(Test),
    Pulse(u8),
    Stop,
    CloseWindow,
    Resized(Size),
    Shot(Screenshot),
}

pub struct App {
    run: String,
    choice: Choice,
    boards: Vec<Found>,
    board: Option<Found>,
    engine: Option<Engine>,
    state: State,
    test: Test,
    /// The output tested last.
    last: Option<u8>,
    /// When that was.
    since: Instant,
    error: Option<String>,
    screenshot: Option<(PathBuf, u32)>,
    zoom: f32,
    zoom_is_set: bool,
}

impl App {
    pub fn new(options: &Options, run: &str) -> (Self, Task<Message>) {
        let mut app = Self {
            run: run.to_owned(),
            choice: options.board.clone(),
            boards: Vec::new(),
            board: None,
            engine: None,
            state: State::default(),
            test: Test::default(),
            last: None,
            since: Instant::now(),
            error: None,
            // Enough frames for everything to be there.
            screenshot: options.screenshot.clone().map(|p| (p, 10)),
            zoom: options.zoom.unwrap_or(1.0),
            zoom_is_set: options.zoom.is_some(),
        };
        app.refresh();
        (app, Task::none())
    }

    pub fn title(&self) -> String {
        "LED-Wiz Tester".into()
    }

    pub fn theme(&self) -> Theme {
        ui::theme()
    }

    pub fn zoom(&self) -> f32 {
        self.zoom
    }

    pub fn subscription(&self) -> Subscription<Message> {
        let escape = keyboard::listen().filter_map(|event| match event {
            keyboard::Event::KeyPressed {
                key: keyboard::Key::Named(keyboard::key::Named::Escape),
                ..
            } => Some(Message::Stop),
            _ => None,
        });
        // A button is lit for as long as its output is on. Otherwise there
        // is nothing to follow.
        let just_now = self.since.elapsed() < Duration::from_secs(1);
        let pace = if self.state.on.is_some() || just_now {
            16
        } else if self.screenshot.is_some() {
            50
        } else {
            1000
        };
        Subscription::batch([
            iced::time::every(Duration::from_millis(pace)).map(|_| Message::Tick),
            window::resize_events().map(|(_, size)| Message::Resized(size)),
            window::close_requests().map(|_| Message::CloseWindow),
            escape,
        ])
    }

    fn fail(&mut self, why: String) {
        log::error!("{why}, run {}", self.run);
        self.error = Some(why);
    }

    fn refresh(&mut self) {
        self.error = None;
        match self.choice.boards() {
            Ok(boards) => self.boards = boards,
            Err(e) => return self.fail(e),
        }
        if self.engine.is_some() && self.board.as_ref().is_some_and(|b| self.boards.contains(b)) {
            return;
        }
        self.engine = None;
        self.board = None;
        match self.boards.iter().find(|b| self.choice.suits(b)).cloned() {
            Some(board) => self.connect(board),
            None => self.error = Some("No LED-Wiz found: plug it in and refresh".into()),
        }
    }

    fn connect(&mut self, board: Found) {
        // First let go of the one in use, which switches it off.
        self.engine = None;
        self.board = None;
        self.last = None;
        self.error = None;
        self.state = State::default();
        match connect(&board, &self.run) {
            Ok(engine) => {
                self.engine = Some(engine);
                self.board = Some(board);
            }
            Err(e) => self.fail(e),
        }
    }

    /// Everything goes off before the program ends.
    fn close(&mut self) -> Task<Message> {
        self.engine = None;
        iced::exit()
    }

    pub fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::Tick => {
                if let Some(engine) = &self.engine {
                    self.state = engine.state();
                }
                if let Some((_, frames)) = &mut self.screenshot {
                    *frames = frames.saturating_sub(1);
                    if *frames == 0 {
                        return window::latest()
                            .and_then(window::screenshot)
                            .map(Message::Shot);
                    }
                }
            }
            Message::Refresh => self.refresh(),
            Message::Connect(board) => self.connect(board),
            Message::Choose(test) => self.test = test,
            Message::Pulse(output) => {
                self.last = Some(output);
                self.since = Instant::now();
                if let Some(engine) = &self.engine {
                    engine.pulse(self.test.pulse(output));
                }
            }
            Message::Stop => {
                if let Some(engine) = &self.engine {
                    engine.stop();
                }
            }
            Message::CloseWindow => return self.close(),
            Message::Resized(size) => {
                if !self.zoom_is_set {
                    self.zoom = fitting_zoom(size, self.zoom, WIDTH);
                }
            }
            Message::Shot(shot) => {
                if let Some((path, _)) = self.screenshot.take() {
                    match write_png(&path, &shot) {
                        Ok(()) => log::info!("screenshot written to {}", path.display()),
                        Err(e) => log::error!("can't write {}: {e}", path.display()),
                    }
                }
                return self.close();
            }
        }
        Task::none()
    }

    pub fn view(&self) -> Piece<'_> {
        let ready = self.engine.is_some();
        let free = ready && self.state.on.is_none();
        let top = row![
            pick_list(
                self.boards.as_slice(),
                self.board.as_ref(),
                Message::Connect
            )
            .placeholder("No LED-Wiz")
            .width(280),
            small("Refresh", Some(Message::Refresh)),
            space::horizontal(),
            text("On for"),
            pick_list(Test::ALL, Some(self.test), Message::Choose).width(300),
            small("Quit", Some(Message::CloseWindow)),
        ]
        .spacing(GAP)
        .align_y(Alignment::Center);

        let words = match self.last {
            Some(output) => text(format!("Output {output}")).size(22),
            None => {
                text("Keep your hands out of the cabinet: solenoids and motors will move.").size(16)
            }
        };
        // After the last one it starts again.
        let next = self.last.map_or(1, |l| l % OUTPUTS + 1);
        let again = self.last.filter(|_| free).map(Message::Pulse);
        let bar = card(
            row![
                container(words).width(Length::Fill),
                small("Again", again),
                button(text(format!("Next: {next}")))
                    .padding([8, 16])
                    .on_press_maybe(free.then_some(Message::Pulse(next))),
                button(text("Stop"))
                    .padding([8, 24])
                    .style(button::danger)
                    .on_press_maybe(ready.then_some(Message::Stop)),
            ]
            .spacing(GAP)
            .align_y(Alignment::Center),
        );

        let rows = (0..OUTPUTS / COLUMNS).map(|r| {
            let first = r * COLUMNS + 1;
            let outputs = (first..first + COLUMNS).map(|output| self.output(output, free));
            row(outputs).spacing(8).height(HIGH).into()
        });
        let error = self.state.error.as_ref().or(self.error.as_ref());
        let news: Piece = match error {
            Some(error) => text(error).style(text::danger).into(),
            None => note(
                "Everything goes off by itself, also when this window closes. Esc stops at once.",
            ),
        };
        let page = column![top, bar, news, column(rows).spacing(8)]
            .spacing(GAP)
            .padding(16)
            .max_width(WIDTH);
        container(page).center_x(Length::Fill).into()
    }

    fn output(&self, output: u8, free: bool) -> Piece<'_> {
        let is_on = self.state.on == Some(output);
        let ready = self.engine.is_some();
        button(
            text(output)
                .size(22)
                .center()
                .width(Length::Fill)
                .height(Length::Fill),
        )
        .width(Length::Fill)
        .height(Length::Fill)
        .style(move |theme, status| {
            // Not greyed out while another one is on: that would be a flash
            // of all of them.
            let status = match status {
                button::Status::Disabled if ready => button::Status::Active,
                status => status,
            };
            if is_on {
                button::success(theme, button::Status::Active)
            } else {
                button::secondary(theme, status)
            }
        })
        .on_press_maybe(free.then_some(Message::Pulse(output)))
        .into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::Parser;

    fn demo() -> App {
        App::new(&Options::parse_from(["ledwiz-tester", "--demo"]), "test").0
    }

    fn click(app: &mut App, words: &str) {
        let messages: Vec<Message> = {
            let mut ui =
                iced_test::Simulator::with_size(iced::Settings::default(), SIZE, app.view());
            ui.click(words)
                .unwrap_or_else(|e| panic!("can't click {words}: {e}"));
            ui.into_messages().collect()
        };
        assert!(!messages.is_empty(), "{words} does nothing");
        for message in messages {
            let _ = app.update(message);
        }
    }

    fn wait_for(app: &mut App, on: Option<u8>) {
        for _ in 0..2000 {
            let _ = app.update(Message::Tick);
            if app.state.on == on {
                return;
            }
            std::thread::sleep(Duration::from_millis(1));
        }
        panic!("waited too long for {on:?}");
    }

    #[test]
    fn any_output_and_then_the_next() {
        let mut app = demo();
        let _ = app.update(Message::Choose(Test::Second));
        click(&mut app, "21");
        wait_for(&mut app, Some(21));
        click(&mut app, "Stop");
        wait_for(&mut app, None);
        click(&mut app, "Next: 22");
        wait_for(&mut app, Some(22));
        let _ = app.update(Message::CloseWindow);
        assert!(app.engine.is_none());
    }

    #[test]
    fn quit_switches_off() {
        let mut app = demo();
        let _ = app.update(Message::Choose(Test::Second));
        click(&mut app, "5");
        wait_for(&mut app, Some(5));
        click(&mut app, "Quit");
        assert!(app.engine.is_none());
    }

    #[test]
    fn the_first_comes_after_the_last() {
        let mut app = demo();
        click(&mut app, "Next: 1");
        wait_for(&mut app, Some(1));
        wait_for(&mut app, None);
        click(&mut app, "32");
        wait_for(&mut app, Some(32));
        wait_for(&mut app, None);
        click(&mut app, "Next: 1");
    }

    #[test]
    fn without_a_board_nothing_can_be_switched_on() {
        let options = Options::parse_from(["ledwiz-tester", "--demo", "--unit", "9"]);
        let app = App::new(&options, "test").0;
        assert!(app.engine.is_none());
        assert!(app.error.is_some());
    }
}
