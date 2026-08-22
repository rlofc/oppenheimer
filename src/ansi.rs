use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};

/// Parses text containing ANSI SGR (color/style) escape codes into styled
/// ratatui lines. Other CSI sequences (cursor movement, clear screen, ...)
/// are silently dropped since captured, non-interactive command output
/// shouldn't rely on them.
pub fn parse(bytes: &[u8]) -> Vec<Line<'static>> {
    let text = String::from_utf8_lossy(bytes);
    let chars: Vec<char> = text.chars().collect();

    let mut lines = Vec::new();
    let mut spans: Vec<Span<'static>> = Vec::new();
    let mut style = Style::default();
    let mut buf = String::new();

    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c == '\u{1b}' && chars.get(i + 1) == Some(&'[') {
            let start = i + 2;
            let mut j = start;
            while j < chars.len() && !(0x40..=0x7E).contains(&(chars[j] as u32)) {
                j += 1;
            }
            if j >= chars.len() {
                break;
            }
            let final_byte = chars[j];
            if final_byte == 'm' {
                flush_span(&mut buf, &mut spans, style);
                let params: String = chars[start..j].iter().collect();
                style = apply_sgr(style, &params);
            }
            i = j + 1;
        } else if c == '\r' {
            i += 1;
        } else if c == '\n' {
            flush_span(&mut buf, &mut spans, style);
            trim_trailing_whitespace(&mut spans);
            lines.push(Line::from(std::mem::take(&mut spans)));
            i += 1;
        } else {
            buf.push(c);
            i += 1;
        }
    }
    flush_span(&mut buf, &mut spans, style);
    trim_trailing_whitespace(&mut spans);
    if !spans.is_empty() {
        lines.push(Line::from(spans));
    }
    lines
}

fn flush_span(buf: &mut String, spans: &mut Vec<Span<'static>>, style: Style) {
    if !buf.is_empty() {
        spans.push(Span::styled(std::mem::take(buf), style));
    }
}

/// Strips trailing whitespace from a line's spans. Many terminal-styled
/// tools (e.g. glow) pad "blank" lines with trailing spaces for their own
/// background-color box styling; left in place, those padded lines can be
/// wider than our popup and get word-wrapped into an extra, visually
/// blank row - showing up as a spurious doubled blank line.
fn trim_trailing_whitespace(spans: &mut Vec<Span<'static>>) {
    while let Some(last) = spans.last() {
        if last.content.trim_end().is_empty() {
            spans.pop();
        } else {
            break;
        }
    }
    if let Some(last) = spans.last_mut() {
        let trimmed_len = last.content.trim_end().len();
        if trimmed_len != last.content.len() {
            last.content = last.content[..trimmed_len].to_string().into();
        }
    }
}

fn apply_sgr(mut style: Style, params: &str) -> Style {
    let nums: Vec<i64> = if params.is_empty() {
        vec![0]
    } else {
        params.split(';').map(|p| p.parse().unwrap_or(0)).collect()
    };

    let mut k = 0;
    while k < nums.len() {
        match nums[k] {
            0 => style = Style::default(),
            1 => style = style.add_modifier(Modifier::BOLD),
            22 => style = style.remove_modifier(Modifier::BOLD),
            3 => style = style.add_modifier(Modifier::ITALIC),
            23 => style = style.remove_modifier(Modifier::ITALIC),
            4 => style = style.add_modifier(Modifier::UNDERLINED),
            24 => style = style.remove_modifier(Modifier::UNDERLINED),
            7 => style = style.add_modifier(Modifier::REVERSED),
            27 => style = style.remove_modifier(Modifier::REVERSED),
            n @ 30..=37 => style = style.fg(basic_color((n - 30) as u8, false)),
            39 => style = style.fg(Color::Reset),
            n @ 40..=47 => style = style.bg(basic_color((n - 40) as u8, false)),
            49 => style = style.bg(Color::Reset),
            n @ 90..=97 => style = style.fg(basic_color((n - 90) as u8, true)),
            n @ 100..=107 => style = style.bg(basic_color((n - 100) as u8, true)),
            38 | 48 => {
                let is_fg = nums[k] == 38;
                match nums.get(k + 1) {
                    Some(5) => {
                        if let Some(&idx) = nums.get(k + 2) {
                            let color = Color::Indexed(idx.clamp(0, 255) as u8);
                            style = if is_fg { style.fg(color) } else { style.bg(color) };
                            k += 2;
                        }
                    }
                    Some(2) => {
                        if let (Some(&r), Some(&g), Some(&b)) =
                            (nums.get(k + 2), nums.get(k + 3), nums.get(k + 4))
                        {
                            let color = Color::Rgb(
                                r.clamp(0, 255) as u8,
                                g.clamp(0, 255) as u8,
                                b.clamp(0, 255) as u8,
                            );
                            style = if is_fg { style.fg(color) } else { style.bg(color) };
                            k += 4;
                        }
                    }
                    _ => {}
                }
            }
            _ => {}
        }
        k += 1;
    }
    style
}

fn basic_color(code: u8, bright: bool) -> Color {
    match (code, bright) {
        (0, false) => Color::Black,
        (1, false) => Color::Red,
        (2, false) => Color::Green,
        (3, false) => Color::Yellow,
        (4, false) => Color::Blue,
        (5, false) => Color::Magenta,
        (6, false) => Color::Cyan,
        (7, false) => Color::Gray,
        (0, true) => Color::DarkGray,
        (1, true) => Color::LightRed,
        (2, true) => Color::LightGreen,
        (3, true) => Color::LightYellow,
        (4, true) => Color::LightBlue,
        (5, true) => Color::LightMagenta,
        (6, true) => Color::LightCyan,
        (7, true) => Color::White,
        _ => Color::Reset,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_plain_text() {
        let lines = parse(b"hello\nworld");
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0].spans[0].content, "hello");
        assert_eq!(lines[1].spans[0].content, "world");
    }

    #[test]
    fn test_trailing_whitespace_is_trimmed() {
        // A "blank" line padded with trailing spaces (as glow's box styling
        // does) should collapse to a genuinely empty line, not a wide
        // whitespace-only one that would later get word-wrapped into an
        // extra row.
        let lines = parse(b"heading\n                                                                                                      \nbody");
        assert_eq!(lines.len(), 3);
        assert_eq!(lines[0].width(), "heading".len());
        assert_eq!(lines[1].width(), 0);
        assert_eq!(lines[2].width(), "body".len());
    }

    #[test]
    fn test_trailing_whitespace_trimmed_within_styled_span() {
        let lines = parse(b"\x1b[1mtext with trailing spaces   \x1b[0m\nnext");
        assert_eq!(lines[0].width(), "text with trailing spaces".len());
    }

    #[test]
    fn test_bold_and_color() {
        let lines = parse(b"\x1b[1;31mhello\x1b[0m plain");
        assert_eq!(lines.len(), 1);
        assert_eq!(lines[0].spans[0].content, "hello");
        assert!(lines[0].spans[0].style.add_modifier.contains(Modifier::BOLD));
        assert_eq!(lines[0].spans[0].style.fg, Some(Color::Red));
        assert_eq!(lines[0].spans[1].content, " plain");
        assert_eq!(lines[0].spans[1].style.fg, None);
    }

    #[test]
    fn test_truecolor() {
        let lines = parse(b"\x1b[38;2;10;20;30mrgb\x1b[0m");
        assert_eq!(lines[0].spans[0].style.fg, Some(Color::Rgb(10, 20, 30)));
    }

    #[test]
    fn test_indexed_color() {
        let lines = parse(b"\x1b[48;5;200midx\x1b[0m");
        assert_eq!(lines[0].spans[0].style.bg, Some(Color::Indexed(200)));
    }

    #[test]
    fn test_ignores_non_sgr_csi() {
        let lines = parse(b"\x1b[2Jcleared\x1b[Hhome");
        assert_eq!(lines.len(), 1);
        assert_eq!(lines[0].spans[0].content, "clearedhome");
    }
}
