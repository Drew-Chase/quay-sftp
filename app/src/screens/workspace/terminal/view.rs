use gpui_kit::{
    App, BorderStyle, Bounds, ElementInputHandler, Entity, Focusable, FontStyle, FontWeight, IntoElement, Pixels,
    Point, StrikethroughStyle, Styled, TextAlign, TextRun, UnderlineStyle, Window, canvas, fill, font, outline, point,
    px, size,
};
use quay_terminal::{Cell, Frame, Run};
use quay_ui::{
    fonts,
    theme::{Colors, Theme, ThemeContext},
};

use super::{PADDING, TerminalPanel, colors};

const LINE_HEIGHT: f32 = 1.55;

/// Where the characters are on the screen.
#[derive(Clone, Copy, Default, PartialEq)]
pub struct Metrics {
    pub origin: Point<Pixels>,
    pub area: gpui_kit::Size<Pixels>,
    pub cell_width: Pixels,
    pub line_height: Pixels,
}

impl Metrics {
    pub fn grid(&self) -> (usize, usize) {
        let fitting = |length: Pixels, unit: Pixels| (length.max(px(0.)) / unit.max(px(1.))).floor() as usize;
        let columns = fitting(self.area.width, self.cell_width);
        let rows = fitting(self.area.height, self.line_height);
        (columns.clamp(10, 1000), rows.clamp(2, 500))
    }

    pub fn cell_at(&self, position: Point<Pixels>) -> Cell {
        let (columns, rows) = self.grid();
        let across = ((position.x - self.origin.x).max(px(0.)) / self.cell_width.max(px(1.))).max(0.);
        let down = ((position.y - self.origin.y).max(px(0.)) / self.line_height.max(px(1.))).max(0.);
        Cell {
            row: (down as usize).min(rows - 1),
            column: (across as usize).min(columns - 1),
            right_half: across.fract() >= 0.5 || across as usize >= columns,
        }
    }

    pub fn bounds_of(&self, row: usize, column: usize, width: usize) -> Bounds<Pixels> {
        let origin = self.origin + point(self.cell_width * column as f32, self.line_height * row as f32);
        Bounds::new(origin, size(self.cell_width * width as f32, self.line_height))
    }
}

fn measure(bounds: Bounds<Pixels>, window: &Window, cx: &App) -> Metrics {
    let text_size = px(Theme::global(cx).code_size);
    let system = window.text_system();
    let id = system.resolve_font(&font(fonts::CODE));
    let cell_width = system
        .advance(id, text_size, 'm')
        .map_or(text_size * 0.6, |advance| advance.width);
    Metrics {
        origin: bounds.origin + PADDING,
        area: size(bounds.size.width - PADDING.x * 2., bounds.size.height - PADDING.y * 2.),
        cell_width,
        line_height: px((text_size.as_f32() * LINE_HEIGHT).round()),
    }
}

pub fn terminal_view(panel: Entity<TerminalPanel>) -> impl IntoElement {
    let measured = panel.clone();
    canvas(
        move |bounds, window, cx| {
            let metrics = measure(bounds, window, cx);
            // The new size reaches the shell after this frame, because panels can't change while they are drawn.
            if measured.read(cx).metrics != metrics || measured.read(cx).is_new() {
                let panel = measured.clone();
                window.defer(cx, move |_, cx| {
                    panel.update(cx, |panel, cx| panel.measured(metrics, cx))
                });
            }
            metrics
        },
        move |bounds, metrics, window, cx| {
            let state = panel.read(cx);
            let (frame, focus) = (state.terminal.frame(), state.focus_handle(cx));
            let composing = state.composing.clone();
            window.handle_input(&focus, ElementInputHandler::new(bounds, panel.clone()), cx);
            let is_focused = focus.is_focused(window);
            let is_running = state_is_running(panel.read(cx));
            window.with_content_mask(Some(gpui_kit::ContentMask { bounds }), |window| {
                paint(&frame, metrics, window, cx);
                if is_running {
                    paint_cursor(&frame, &composing, metrics, is_focused, window, cx);
                }
            });
        },
    )
    .size_full()
}

fn state_is_running(panel: &TerminalPanel) -> bool {
    matches!(panel.state, super::State::Running(_))
}

impl TerminalPanel {
    fn is_new(&self) -> bool {
        matches!(self.state, super::State::New)
    }
}

fn paint(frame: &Frame, metrics: Metrics, window: &mut Window, cx: &mut App) {
    let palette = *cx.colors();
    let text_size = px(Theme::global(cx).code_size);
    for (index, row) in frame.rows.iter().enumerate() {
        for run in row {
            let bounds = metrics.bounds_of(index, run.column, run.width);
            let (text_run, paper) = text_run(run, &palette);
            if let Some(paper) = paper {
                window.paint_quad(fill(bounds, paper));
            }
            if run.text.trim().is_empty() && !run.style.underline {
                continue;
            }
            // Runs with wide characters keep their natural widths, the others stay on the grid.
            let force = (run.text.chars().count() == run.width).then_some(metrics.cell_width);
            let line = window
                .text_system()
                .shape_line(run.text.clone().into(), text_size, &[text_run], force);
            let _ = line.paint(bounds.origin, metrics.line_height, TextAlign::Left, None, window, cx);
        }
    }
}

fn text_run(run: &Run, palette: &Colors) -> (TextRun, Option<gpui_kit::Hsla>) {
    let (ink, paper) = colors::of(&run.style, palette);
    let mut face = font(fonts::CODE);
    if run.style.bold {
        face.weight = FontWeight::BOLD;
    }
    if run.style.italic {
        face.style = FontStyle::Italic;
    }
    let text_run = TextRun {
        len: run.text.len(),
        font: face,
        color: ink,
        background_color: None,
        underline: run.style.underline.then_some(UnderlineStyle {
            thickness: px(1.),
            color: Some(ink),
            wavy: false,
        }),
        strikethrough: run.style.strikethrough.then_some(StrikethroughStyle {
            thickness: px(1.),
            color: Some(ink),
        }),
    };
    (text_run, paper)
}

fn paint_cursor(frame: &Frame, composing: &str, metrics: Metrics, is_focused: bool, window: &mut Window, cx: &mut App) {
    let Some(cursor) = frame.cursor else { return };
    let palette = *cx.colors();
    let mut bounds = metrics.bounds_of(cursor.row, cursor.column, 1);
    bounds.origin.y += px(2.);
    bounds.size.height -= px(4.);
    if !is_focused {
        window.paint_quad(outline(bounds, palette.accent, BorderStyle::Solid));
        return;
    }
    window.paint_quad(fill(bounds, palette.accent));
    let under = if composing.is_empty() {
        character_at(frame, cursor.row, cursor.column)
    } else {
        Some(composing.to_owned())
    };
    if let Some(text) = under.filter(|text| !text.trim().is_empty()) {
        let run = TextRun {
            len: text.len(),
            font: font(fonts::CODE),
            color: if composing.is_empty() {
                palette.accent_ink
            } else {
                palette.text_1
            },
            background_color: (!composing.is_empty()).then_some(palette.surface_3),
            underline: None,
            strikethrough: None,
        };
        let size = px(Theme::global(cx).code_size);
        let line = window.text_system().shape_line(text.into(), size, &[run], None);
        let origin = metrics.bounds_of(cursor.row, cursor.column, 1).origin;
        let _ = line.paint_background(origin, metrics.line_height, TextAlign::Left, None, window, cx);
        let _ = line.paint(origin, metrics.line_height, TextAlign::Left, None, window, cx);
    }
}

fn character_at(frame: &Frame, row: usize, column: usize) -> Option<String> {
    let mut runs = frame.rows.get(row)?.iter();
    let run = runs.find(|run| (run.column..run.column + run.width).contains(&column))?;
    (run.text.chars().count() == run.width)
        .then(|| run.text.chars().nth(column - run.column))
        .flatten()
        .map(String::from)
}
