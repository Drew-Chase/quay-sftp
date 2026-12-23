use alacritty_terminal::Term;
use alacritty_terminal::event::EventListener;
use alacritty_terminal::grid::{Dimensions, Indexed};
use alacritty_terminal::index::Point;
use alacritty_terminal::term::cell::{Cell, Flags};
use alacritty_terminal::term::point_to_viewport;
use alacritty_terminal::vte::ansi::{Color, CursorShape, NamedColor};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Ink {
    /// The usual text color, or the usual background.
    #[default]
    Default,
    /// One of the 256 numbered colors.
    Palette(u8),
    Rgb(u8, u8, u8),
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Style {
    pub ink: Ink,
    pub paper: Ink,
    /// Swaps the text and background colors.
    pub inverse: bool,
    pub bold: bool,
    pub faint: bool,
    pub italic: bool,
    pub underline: bool,
    pub strikethrough: bool,
    pub selected: bool,
}

/// Neighboring characters that look the same.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Run {
    pub column: usize,
    /// How many columns it covers.
    pub width: usize,
    pub text: String,
    pub style: Style,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cursor {
    pub row: usize,
    pub column: usize,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Frame {
    pub rows: Vec<Vec<Run>>,
    /// Missing while a program hides it or while it is scrolled out of view.
    pub cursor: Option<Cursor>,
}

impl Frame {
    pub(crate) fn of<L: EventListener>(term: &Term<L>) -> Self {
        let content = term.renderable_content();
        let offset = content.display_offset;
        let mut rows = vec![Vec::new(); term.screen_lines()];
        for cell in content.display_iter {
            let Some(place) = point_to_viewport(offset, cell.point) else {
                continue;
            };
            let is_selected = content.selection.is_some_and(|range| range.contains(cell.point));
            if let Some(row) = rows.get_mut(place.line) {
                add_cell(row, &cell, is_selected);
            }
        }
        for row in &mut rows {
            drop_blank_end(row);
        }
        let cursor = (content.cursor.shape != CursorShape::Hidden)
            .then(|| point_to_viewport(offset, content.cursor.point))
            .flatten()
            .filter(|place| place.line < rows.len())
            .map(|Point { line, column }| Cursor {
                row: line,
                column: column.0,
            });
        Self { rows, cursor }
    }
}

fn add_cell(row: &mut Vec<Run>, cell: &Indexed<&Cell>, is_selected: bool) {
    if cell
        .flags
        .intersects(Flags::WIDE_CHAR_SPACER | Flags::LEADING_WIDE_CHAR_SPACER)
    {
        return;
    }
    let style = style_of(cell, is_selected);
    let is_wide = cell.flags.contains(Flags::WIDE_CHAR);
    let width = if is_wide { 2 } else { 1 };
    let combining = cell.zerowidth().unwrap_or_default();
    let character = if cell.flags.contains(Flags::HIDDEN) || cell.c == '\t' {
        ' '
    } else {
        cell.c
    };
    let column = cell.point.column.0;
    let is_simple = !is_wide && combining.is_empty();
    if let Some(last) = row.last_mut()
        && is_simple
        && last.style == style
        && last.column + last.width == column
        && last.text.chars().count() == last.width
    {
        last.text.push(character);
        last.width += 1;
        return;
    }
    let mut text = String::from(character);
    text.extend(combining);
    row.push(Run {
        column,
        width,
        text,
        style,
    });
}

fn style_of(cell: &Cell, selected: bool) -> Style {
    Style {
        ink: ink_of(cell.fg),
        paper: ink_of(cell.bg),
        inverse: cell.flags.contains(Flags::INVERSE),
        bold: cell.flags.contains(Flags::BOLD),
        faint: cell.flags.contains(Flags::DIM),
        italic: cell.flags.contains(Flags::ITALIC),
        underline: cell.flags.intersects(Flags::ALL_UNDERLINES),
        strikethrough: cell.flags.contains(Flags::STRIKEOUT),
        selected,
    }
}

fn ink_of(color: Color) -> Ink {
    match color {
        Color::Spec(rgb) => Ink::Rgb(rgb.r, rgb.g, rgb.b),
        Color::Indexed(index) => Ink::Palette(index),
        Color::Named(name) => match name as usize {
            index @ 0..16 => Ink::Palette(index as u8),
            index if index >= NamedColor::DimBlack as usize && index <= NamedColor::DimWhite as usize => {
                Ink::Palette((index - NamedColor::DimBlack as usize) as u8)
            }
            _ => Ink::Default,
        },
    }
}

fn drop_blank_end(row: &mut Vec<Run>) {
    while let Some(last) = row.last_mut() {
        if last.style != Style::default() {
            return;
        }
        let kept = last.text.trim_end_matches(' ').len();
        let dropped = last.text.len() - kept;
        if kept > 0 {
            last.text.truncate(kept);
            last.width -= dropped;
            return;
        }
        row.pop();
    }
}
