# LED-Wiz Tester

Switches the outputs of an LED-Wiz on for a moment, to see what they do. It sets nothing up and keeps nothing. For Linux, Windows and macOS.

<img src="https://raw.githubusercontent.com/francisdb/ledwiz-tester/main/assets/screenshot.png" width="730" alt="The window: a button for each of the 32 outputs, with Next and Stop above them">

`ledwiz-tester` opens a window: click an output, or go through them with **Next**. `ledwiz-tester --demo` tries it without a board.

Over SSH:

```
ledwiz-tester list
ledwiz-tester pulse 21                  0.1 second
ledwiz-tester pulse 28 --test second    1 second, for motors and lights
ledwiz-tester pulse 16 --test fade      for lights
ledwiz-tester walk                      the next output with each Enter
ledwiz-tester off
```

## Installing

Take a file from the [releases](https://github.com/francisdb/ledwiz-tester/releases), or run `cargo install ledwiz-tester`.

On Linux, access to the board takes a udev rule. The Debian package brings it; otherwise put [70-ledwiz.rules](https://github.com/francisdb/ledwiz-tester/blob/main/packaging/udev/70-ledwiz.rules) in `/etc/udev/rules.d/` and plug the board in again.

## Safety

An LED-Wiz has no time limit of its own, so the program has:

- Each output is on for 0.1 second, unless a longer test is chosen. One second is too long for a solenoid.
- Everything goes off when a test ends, on Stop, Esc or Ctrl+C, and when the program closes.
- It doesn't start while another program uses the board. Only Linux can tell.

If the program is killed or the computer hangs, an output can stay on. Keep the power switch of the devices within reach.

A Pinscape controller that presents itself as an LED-Wiz is listed too, with its first 32 outputs. With more than one board, choose it in the window or with `--unit`.

## Building

```
cargo build --release
cargo deb                a Debian package, with cargo-deb installed
```

The board itself is driven by the [ledwiz](https://crates.io/crates/ledwiz) crate.

## Other tools

- [`ledwiz_test`](https://github.com/vpinball/libdof/blob/HEAD/src/tools/ledwiz_test.cpp) of libdof, for the command line, goes through all outputs, one second each. It was the starting point for this program.
- [LEDWizSDK](https://github.com/benbaker76/LEDWizSDK) has a demo program for Windows.
- [setledwiz](https://github.com/mahuti/setledwiz) sets outputs from the command line on Linux; it calls itself unfinished.

## License

MIT, see [LICENSE](https://github.com/francisdb/ledwiz-tester/blob/main/LICENSE).
