//! Switches outputs on for a moment, from a thread of its own, so that
//! nothing the window does can keep an output on.

use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use ledwiz::{LedWiz, Level, Transport};

use crate::board::Result;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Shape {
    /// Fully on.
    Steady,
    /// From dark to bright and back.
    Fade,
}

/// An output to have on for a while.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pulse {
    output: u8,
    time: Duration,
    shape: Shape,
}

impl Pulse {
    /// Short enough for a solenoid, which gets hot.
    pub fn short(output: u8) -> Self {
        Self {
            output,
            time: Duration::from_millis(100),
            shape: Shape::Steady,
        }
    }

    /// For motors and lights.
    pub fn second(output: u8) -> Self {
        Self {
            time: Duration::from_secs(1),
            ..Self::short(output)
        }
    }

    /// Only for lights: they can be dimmed.
    pub fn fade(output: u8) -> Self {
        Self {
            output,
            time: Duration::from_secs(2),
            shape: Shape::Fade,
        }
    }

    pub fn time(&self) -> Duration {
        self.time
    }

    fn level(&self, elapsed: Duration) -> Level {
        match self.shape {
            Shape::Steady => Level::FULL,
            Shape::Fade => {
                let part = elapsed.as_secs_f32() / self.time.as_secs_f32();
                let up = 1.0 - (part * 2.0 - 1.0).abs();
                // Never fully on or off, so it is PWM all the way.
                Level::from_byte((up.clamp(0.0, 1.0) * 253.0) as u8 + 1)
            }
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct State {
    /// The output that is on now.
    pub on: Option<u8>,
    /// How many pulses have ended.
    pub done: u64,
    pub error: Option<String>,
}

enum Order {
    Pulse(Pulse),
    Stop,
    /// Answered when no pulse is going on.
    Idle(Sender<()>),
}

pub struct Engine {
    /// Gone when it closes, for the stoppers too: that ends the thread.
    orders: Arc<Mutex<Option<Sender<Order>>>>,
    state: Arc<Mutex<State>>,
    thread: Option<JoinHandle<()>>,
}

fn lock<T>(shared: &Mutex<T>) -> MutexGuard<'_, T> {
    shared.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Engine {
    pub fn start<T: Transport + Send + 'static>(board: LedWiz<T>) -> Self {
        let state = Arc::new(Mutex::new(State::default()));
        let (tx, rx) = mpsc::channel();
        let shared = state.clone();
        let thread = std::thread::spawn(move || {
            let mut worker = Worker {
                board,
                state: shared,
            };
            while let Ok(order) = rx.recv() {
                if let Order::Idle(answer) = &order {
                    let _ = answer.send(());
                }
                if let Order::Pulse(pulse) = order {
                    let result = worker.pulse(&pulse, &rx);
                    if let Err(e) = &result {
                        log::error!("testing output {} failed: {e}", pulse.output);
                    }
                    let mut state = lock(&worker.state);
                    state.done += 1;
                    state.error = result.err();
                }
            }
        });
        Self {
            orders: Arc::new(Mutex::new(Some(tx))),
            state,
            thread: Some(thread),
        }
    }

    fn send(&self, order: Order) {
        if let Some(orders) = &*lock(&self.orders) {
            let _ = orders.send(order);
        }
    }

    /// Ignored while another pulse is going on.
    pub fn pulse(&self, pulse: Pulse) {
        self.send(Order::Pulse(pulse));
    }

    pub fn stop(&self) {
        self.send(Order::Stop);
    }

    /// Ends a pulse and waits until its output is off, from any thread.
    pub fn stopper(&self) -> impl Fn() + Send + 'static {
        let orders = self.orders.clone();
        move || {
            let Some(orders) = lock(&orders).clone() else {
                return;
            };
            loop {
                let (answer, done) = mpsc::channel();
                let sent = orders.send(Order::Stop).is_ok();
                if !sent || orders.send(Order::Idle(answer)).is_err() {
                    return;
                }
                // Dropped without an answer: a pulse got in between.
                let answer = done.recv_timeout(Duration::from_secs(1));
                if answer != Err(RecvTimeoutError::Disconnected) {
                    return;
                }
            }
        }
    }

    pub fn state(&self) -> State {
        lock(&self.state).clone()
    }

    /// Pulses, and waits until everything is off again.
    pub fn pulse_and_wait(&self, pulse: Pulse) -> Result<()> {
        let before = self.state().done;
        self.pulse(pulse);
        loop {
            let state = self.state();
            if state.done > before {
                return state.error.map_or(Ok(()), Err);
            }
            if self.thread.as_ref().is_none_or(JoinHandle::is_finished) {
                return Err("the tester stopped".into());
            }
            std::thread::sleep(Duration::from_millis(2));
        }
    }
}

impl Drop for Engine {
    fn drop(&mut self) {
        // A closed channel ends a pulse too.
        *lock(&self.orders) = None;
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

struct Worker<T: Transport> {
    board: LedWiz<T>,
    state: Arc<Mutex<State>>,
}

impl<T: Transport> Worker<T> {
    fn pulse(&mut self, pulse: &Pulse, orders: &Receiver<Order>) -> Result<()> {
        log::debug!("output {} on for {:?}", pulse.output, pulse.time);
        lock(&self.state).on = Some(pulse.output);
        let result = self.hold(pulse, orders);
        let off = self
            .board
            .all_off()
            .map_err(|e| format!("CAN'T SWITCH OFF, cut the power of the devices: {e}"));
        if off.is_ok() {
            lock(&self.state).on = None;
        }
        result.and(off)
    }

    fn hold(&mut self, pulse: &Pulse, orders: &Receiver<Order>) -> Result<()> {
        self.set(pulse, Duration::ZERO)?;
        // Counted from when it is on: setting it takes a while.
        let start = Instant::now();
        loop {
            let left = pulse.time.saturating_sub(start.elapsed());
            if left.is_zero() {
                return Ok(());
            }
            let wait = match pulse.shape {
                Shape::Steady => left,
                Shape::Fade => left.min(Duration::from_millis(20)),
            };
            match orders.recv_timeout(wait) {
                Ok(Order::Stop | Order::Idle(_)) | Err(RecvTimeoutError::Disconnected) => {
                    return Ok(());
                }
                // One at a time.
                Ok(Order::Pulse(_)) => {}
                Err(RecvTimeoutError::Timeout) => {
                    if pulse.shape == Shape::Fade && start.elapsed() < pulse.time {
                        self.set(pulse, start.elapsed())?;
                    }
                }
            }
        }
    }

    fn set(&mut self, pulse: &Pulse, elapsed: Duration) -> Result<()> {
        self.board
            .set(usize::from(pulse.output), pulse.level(elapsed))
            .map_err(|e| e.to_string())
    }
}

#[cfg(test)]
mod tests {
    use std::io;

    use ledwiz::Packet;

    use super::*;

    type Seen = Arc<Mutex<Vec<(Instant, Vec<usize>)>>>;

    /// The outputs that a packet switches on, if it is about that.
    fn on(packet: &Packet) -> Option<Vec<usize>> {
        let bits = packet[1..5].iter().enumerate();
        let on = bits.flat_map(|(i, byte)| {
            let on = move |bit: &usize| byte >> bit & 1 == 1;
            (0..8).filter(on).map(move |bit| i * 8 + bit + 1)
        });
        (packet[0] == 0x40).then(|| on.collect())
    }

    struct Bench(Seen);
    impl Transport for Bench {
        fn write(&mut self, packet: &Packet) -> io::Result<()> {
            if let Some(on) = on(packet) {
                self.0.lock().unwrap().push((Instant::now(), on));
            }
            Ok(())
        }
    }

    fn start(transport: impl Transport + Send + 'static) -> Engine {
        Engine::start(LedWiz::new(transport).unwrap())
    }

    fn bench() -> (Engine, Seen) {
        let seen = Seen::default();
        (start(Bench(seen.clone())), seen)
    }

    #[test]
    fn an_output_is_on_for_the_time_asked() {
        assert_eq!(Pulse::short(21).time(), Duration::from_millis(100));
        let (engine, seen) = bench();
        engine.pulse_and_wait(Pulse::short(21)).unwrap();
        let seen = seen.lock().unwrap().clone();
        let lit = seen.iter().position(|(_, on)| *on == [21]).unwrap();
        assert!(seen[..lit].iter().all(|(_, on)| on.is_empty()));
        assert!(seen[lit + 1..].iter().all(|(_, on)| on.is_empty()));
        assert_eq!(seen.len() - lit, 3);
        let time = seen[lit + 1].0 - seen[lit].0;
        assert!(
            (100..180).contains(&time.as_millis()),
            "it was on for {time:?}"
        );
    }

    #[test]
    fn stopping_and_closing_switch_off_at_once() {
        for close in [false, true] {
            let (engine, seen) = bench();
            engine.pulse(Pulse::fade(1));
            while engine.state().on.is_none() {
                std::thread::yield_now();
            }
            let start = Instant::now();
            if close {
                drop(engine);
            } else {
                engine.stop();
                while engine.state().on.is_some() {
                    std::thread::yield_now();
                }
            }
            assert!(start.elapsed() < Duration::from_secs(1));
            assert!(seen.lock().unwrap().last().unwrap().1.is_empty());
        }
    }

    #[test]
    fn a_stopper_waits_until_it_is_off_and_does_not_keep_it_open() {
        let (engine, seen) = bench();
        let stop = engine.stopper();
        engine.pulse(Pulse::fade(1));
        stop();
        assert!(seen.lock().unwrap().last().unwrap().1.is_empty());
        assert_eq!(engine.state().on, None);
        drop(engine);
        stop();
    }

    #[test]
    fn a_second_pulse_does_not_make_the_first_one_longer() {
        let (engine, seen) = bench();
        engine.pulse(Pulse::short(21));
        while engine.state().on.is_none() {
            std::thread::yield_now();
        }
        engine.pulse(Pulse::short(21));
        while engine.state().done == 0 {
            std::thread::yield_now();
        }
        std::thread::sleep(Duration::from_millis(50));
        let seen = seen.lock().unwrap();
        assert_eq!(seen.iter().filter(|(_, on)| !on.is_empty()).count(), 1);
    }

    #[test]
    fn a_fade_goes_up_and_down_without_going_off() {
        let fade = Pulse::fade(1);
        let at = |ms| fade.level(Duration::from_millis(ms));
        assert!(at(0).is_on() && at(500) > at(100) && at(1900) < at(1500));
        assert_eq!(at(1000), Level::from_byte(254));
        assert!(at(1000) < Level::FULL && at(2000).is_on());
    }

    struct Broken;
    impl Transport for Broken {
        fn write(&mut self, packet: &Packet) -> io::Result<()> {
            match on(packet) {
                Some(on) if !on.is_empty() => Err(io::Error::other("unplugged")),
                _ => Ok(()),
            }
        }
    }

    #[test]
    fn a_failure_is_told() {
        let engine = start(Broken);
        let error = engine.pulse_and_wait(Pulse::short(1)).unwrap_err();
        assert!(error.contains("unplugged"), "{error}");
        assert_eq!(engine.state().on, None);
    }
}
