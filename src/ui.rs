//! Pieces of the window.

use iced::theme::Palette;
use iced::widget::{button, container, text};
use iced::window::{self, Screenshot};
use iced::{Element, Length, Size, Theme};

pub fn theme() -> Theme {
    Theme::custom(
        "LED-Wiz Tester",
        Palette {
            success: iced::color!(0x4cc38a),
            danger: iced::color!(0xff7b72),
            ..Palette::DARK
        },
    )
}

/// Explanations, less loud than what they explain.
pub fn note<'a, M: 'a>(words: impl text::IntoFragment<'a>) -> Element<'a, M> {
    let quiet = |theme: &Theme| text::Style {
        color: Some(theme.palette().text.scale_alpha(0.65)),
    };
    text(words).size(14).style(quiet).into()
}

pub fn card<'a, M: 'a>(content: impl Into<Element<'a, M>>) -> Element<'a, M> {
    container(content)
        .padding(12)
        .width(Length::Fill)
        .style(container::rounded_box)
        .into()
}

pub fn small<'a, M: Clone + 'a>(
    label: impl text::IntoFragment<'a>,
    message: Option<M>,
) -> Element<'a, M> {
    button(text(label).size(14))
        .padding([4, 10])
        .style(button::secondary)
        .on_press_maybe(message)
        .into()
}

/// A portrait screen is a playfield, looked at from further away than a
/// desk. The size comes divided by the zoom that is in use.
pub fn fitting_zoom(size: Size, zoom: f32, width: f32) -> f32 {
    let size = size * zoom;
    if size.height > size.width {
        (size.width / width).clamp(1.0, 2.0)
    } else {
        1.0
    }
}

/// For the --zoom option.
pub fn parse_zoom(text: &str) -> Result<f32, String> {
    match text.parse::<f32>() {
        Ok(factor) if (0.5..=4.0).contains(&factor) => Ok(factor),
        _ => Err("a number from 0.5 to 4".into()),
    }
}

/// `name` is that of the program, and of its .desktop file.
#[cfg_attr(not(target_os = "linux"), expect(unused_variables))]
pub fn window_settings(name: &str, size: Size) -> window::Settings {
    window::Settings {
        size,
        // Outputs are switched off first.
        exit_on_close_request: false,
        // Wayland takes the icon from the .desktop file of this name.
        #[cfg(target_os = "linux")]
        platform_specific: window::settings::PlatformSpecific {
            application_id: name.into(),
            ..Default::default()
        },
        ..Default::default()
    }
}

pub fn write_png(
    path: &std::path::Path,
    shot: &Screenshot,
) -> Result<(), Box<dyn std::error::Error>> {
    let file = std::io::BufWriter::new(std::fs::File::create(path)?);
    let mut encoder = png::Encoder::new(file, shot.size.width, shot.size.height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.write_header()?.write_image_data(&shot.rgba)?;
    Ok(())
}
