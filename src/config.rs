use ratatui::style::Color;
use serde_derive::{Deserialize, Serialize};

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct BoardConfig {
    #[serde(default)]
    pub dim_tailing_items: bool,
    #[serde(default)]
    pub path_separator: PathSeparator,
    #[serde(default = "default_viewer_command")]
    pub viewer_command: String,
    /// Hides the task file's TOML block in the viewer popup.
    #[serde(default = "default_true")]
    pub viewer_omit_metadata: bool,
    /// Hides the title on the viewer popup's border.
    #[serde(default = "default_true")]
    pub viewer_omit_header: bool,
    /// Gets the task file's path as its last argument. It has to return at
    /// once: the app waits for it, and keeps the terminal.
    #[serde(default = "default_editor_command")]
    pub editor_command: String,
    #[serde(default, rename = "Styles")]
    pub styles: Styles,
}

fn default_viewer_command() -> String {
    // `--ansi` keeps the colors, which mdcat drops when it writes to a pipe.
    "mdcat --ansi --theme catppuccin-mocha".to_string()
}

fn default_editor_command() -> String {
    // Needs a running Emacs server. `-n` returns without waiting for the edit.
    "emacsclient -n".to_string()
}

fn default_true() -> bool {
    true
}

impl Default for BoardConfig {
    fn default() -> Self {
        BoardConfig {
            dim_tailing_items: false,
            path_separator: PathSeparator::default(),
            viewer_command: default_viewer_command(),
            viewer_omit_metadata: true,
            viewer_omit_header: true,
            editor_command: default_editor_command(),
            styles: Styles::default(),
        }
    }
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct PathSeparator(pub String);
impl Default for PathSeparator {
    fn default() -> Self {
        Self(" 〉 ".to_string())
    }
}

#[derive(Default, Debug, Serialize, Deserialize, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum IdScheme {
    /// Ids that can be read out loud, like `marbek42`.
    #[default]
    Words,
    /// Eight characters from `[a-z0-9]`, like `a1b2c3d4`.
    Random,
}

#[derive(Default, Debug, Serialize, Deserialize, Clone, Copy)]
pub struct IdConfig {
    #[serde(default)]
    pub scheme: IdScheme,
}

#[derive(Default, Debug, Serialize, Deserialize, Clone)]
pub struct Config {
    #[serde(rename = "Board")]
    pub board_config: BoardConfig,
    /// Defaulted, since `confy` never adds a missing section to a config file.
    #[serde(default, rename = "Ids")]
    pub ids: IdConfig,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct Styles {
    pub header: Style,
    pub active_header: Style,
    pub item: Style,
    pub tag: Style,
    pub tag_hashsign: Style,
    pub fringe_on: Style,
    pub fringe_off: Style,
    #[serde(default = "default_fringe_marked")]
    pub fringe_marked: Style,
    pub selected: Style,
    /// Background of the tasks that match a committed search.
    #[serde(default = "default_highlight_bg", with = "color_serde")]
    pub highlight_bg: Color,
    /// The colors of a list's `(undone/total)`, picked by `progress_color`.
    #[serde(default = "default_progress_complete", with = "color_serde")]
    pub progress_complete: Color,
    #[serde(default = "default_progress_high", with = "color_serde")]
    pub progress_high: Color,
    #[serde(default = "default_progress_low", with = "color_serde")]
    pub progress_low: Color,
    #[serde(default = "default_divider", with = "color_serde")]
    pub divider: Color,
    /// Shown in this order. It's a list, since a TOML table wouldn't keep the
    /// order.
    #[serde(default = "default_tag_glyphs")]
    pub tag_glyphs: Vec<TagGlyph>,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct TagGlyph {
    /// With or without the `#`, in any case.
    pub tag: String,
    pub glyph: String,
}

impl TagGlyph {
    fn new(tag: &str, glyph: &str) -> Self {
        TagGlyph {
            tag: tag.to_string(),
            glyph: glyph.to_string(),
        }
    }

    pub fn matches(&self, title: &str) -> bool {
        let tag = self.tag.trim_start_matches('#');
        // perf: jumps between `#`s instead of splitting into words. With 100
        // tasks on screen and four glyphs, it takes 19 us a frame, not 63.
        title.match_indices('#').any(|(hash, _)| {
            let starts_a_word = hash == 0 || title[..hash].ends_with(char::is_whitespace);
            let title_tag = title[hash + 1..].split(char::is_whitespace).next();
            starts_a_word && title_tag.is_some_and(|found| found.eq_ignore_ascii_case(tag))
        })
    }
}

mod nerd_font {
    pub const FA_BUG: &str = "\u{f188}";
    pub const FA_WARNING: &str = "\u{f071}";
    pub const MD_CALENDAR_CLOCK: &str = "\u{f00f0}";
    pub const FA_TRASH: &str = "\u{f1f8}";
}

fn default_tag_glyphs() -> Vec<TagGlyph> {
    vec![
        TagGlyph::new("bug", nerd_font::FA_BUG),
        TagGlyph::new("critical", nerd_font::FA_WARNING),
        TagGlyph::new("urgent", nerd_font::MD_CALENDAR_CLOCK),
        TagGlyph::new("wontfix", nerd_font::FA_TRASH),
    ]
}

fn default_fringe_marked() -> Style {
    Style::with_fg(Color::LightMagenta)
}

fn default_highlight_bg() -> Color {
    Color::Indexed(24)
}

fn default_progress_complete() -> Color {
    Color::DarkGray
}

fn default_progress_high() -> Color {
    Color::LightGreen
}

fn default_progress_low() -> Color {
    Color::LightYellow
}

fn default_divider() -> Color {
    Color::DarkGray
}

impl Default for Styles {
    fn default() -> Self {
        Styles {
            header: Style::with_fg(Color::White),
            active_header: Style::with_fg(Color::White),
            item: Style::default(),
            tag: Style::with_fg(Color::Yellow),
            tag_hashsign: Style::with_fg(Color::DarkGray),
            fringe_on: Style::with_fg(Color::LightBlue),
            fringe_off: Style::with_fg(Color::Indexed(239)),
            fringe_marked: default_fringe_marked(),
            selected: Style {
                fg: Color::default(),
                bg: Color::Indexed(235),
            },
            highlight_bg: default_highlight_bg(),
            progress_complete: default_progress_complete(),
            progress_high: default_progress_high(),
            progress_low: default_progress_low(),
            divider: default_divider(),
            tag_glyphs: default_tag_glyphs(),
        }
    }
}

#[derive(Default, Debug, Serialize, Deserialize, Clone)]
pub struct Style {
    #[serde(with = "color_serde")]
    pub fg: Color,
    #[serde(with = "color_serde")]
    pub bg: Color,
}

impl Style {
    pub fn with_fg(fg: Color) -> Self {
        Style {
            fg,
            bg: Color::default(),
        }
    }
}

mod color_serde {
    use super::{color_to_str, str_to_color};
    use ratatui::style::Color;
    use serde::{Deserializer, Serializer};

    pub fn serialize<S: Serializer>(color: &Color, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&color_to_str(color))
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Color, D::Error> {
        let s: String = serde::Deserialize::deserialize(deserializer)?;
        str_to_color(&s).ok_or_else(|| serde::de::Error::custom("Unsupported color"))
    }
}

fn str_to_color(color_as_str: &str) -> Option<Color> {
    if color_as_str.starts_with("#") {
        let hex = color_as_str.trim_start_matches('#');
        if hex.len() != 6 && hex.len() != 3 {
            return None;
        }
        let hex = if hex.len() == 3 {
            hex.chars()
                .flat_map(|c| std::iter::repeat(c).take(2))
                .collect::<String>()
        } else {
            hex.to_string()
        };

        let r = u8::from_str_radix(&hex[0..2], 16).ok()?;
        let g = u8::from_str_radix(&hex[2..4], 16).ok()?;
        let b = u8::from_str_radix(&hex[4..6], 16).ok()?;

        Some(Color::Rgb(r, g, b))
    } else {
        match color_as_str {
            "black" => Some(Color::Black),
            "red" => Some(Color::Red),
            "green" => Some(Color::Green),
            "blue" => Some(Color::Blue),
            "magenta" => Some(Color::Magenta),
            "cyan" => Some(Color::Cyan),
            "yellow" => Some(Color::Yellow),
            "white" => Some(Color::White),
            "darkgray" => Some(Color::DarkGray),
            "lightred" => Some(Color::LightRed),
            "lightgreen" => Some(Color::LightGreen),
            "lightyellow" => Some(Color::LightYellow),
            "lightblue" => Some(Color::LightBlue),
            "lightmagenta" => Some(Color::LightMagenta),
            "lightcyan" => Some(Color::LightCyan),
            "lightgray" => Some(Color::Gray),
            "" => Some(Color::default()),
            _ => Some(Color::Indexed(color_as_str.parse::<u8>().unwrap())),
        }
    }
}

fn color_to_str(color: &Color) -> String {
    match color {
        Color::Black => "black",
        Color::Red => "red",
        Color::Green => "green",
        Color::Yellow => "yellow",
        Color::Blue => "blue",
        Color::Magenta => "magenta",
        Color::Cyan => "cyan",
        Color::White => "white",
        Color::DarkGray => "darkgray",
        Color::LightRed => "lightred",
        Color::LightGreen => "lightgreen",
        Color::LightYellow => "lightyellow",
        Color::LightBlue => "lightblue",
        Color::LightMagenta => "lightmagenta",
        Color::LightCyan => "lightcyan",
        Color::Gray => "lightgray",
        Color::Rgb(r, g, b) => return format!("#{:02X}{:02X}{:02X}", r, g, b),
        Color::Indexed(val) => return format!("{}", val),
        Color::Reset => return "".to_string(),
    }
    .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_config_without_ids_section_defaults_to_words() {
        let config: Config = toml::from_str("[Board]\ndim_tailing_items = true\n").unwrap();
        assert!(config.board_config.dim_tailing_items);
        assert_eq!(config.ids.scheme, IdScheme::Words);
    }

    #[test]
    fn a_config_without_tag_glyphs_gets_the_default_ones() {
        let config: Config = toml::from_str("[Board]\n").unwrap();
        let tags: Vec<_> = config
            .board_config
            .styles
            .tag_glyphs
            .iter()
            .map(|glyph| glyph.tag.as_str())
            .collect();
        assert_eq!(tags, ["bug", "critical", "urgent", "wontfix"]);
    }

    #[test]
    fn tag_glyphs_keep_the_order_of_the_config_file() {
        let mut written = toml::to_string(&Config::default()).unwrap();
        let first = written.find("[[Board.Styles.tag_glyphs]]").unwrap();
        written.insert_str(
            first,
            "[[Board.Styles.tag_glyphs]]\ntag = \"#zebra\"\nglyph = \"\\uf1b0\"\n\n",
        );

        let config: Config = toml::from_str(&written).unwrap();
        let glyphs = &config.board_config.styles.tag_glyphs;

        let tags: Vec<_> = glyphs.iter().map(|glyph| glyph.tag.as_str()).collect();
        assert_eq!(tags, ["#zebra", "bug", "critical", "urgent", "wontfix"]);
        assert_eq!(glyphs[0].glyph, "\u{f1b0}");
    }

    #[test]
    fn a_tag_glyph_matches_whole_tags_in_any_case() {
        let bug = TagGlyph::new("#bug", "B");
        assert!(bug.matches("Fix login #bug"));
        assert!(bug.matches("#Bug in login"));
        assert!(!bug.matches("Fix a bug in login"));
        assert!(!bug.matches("Fix login #bugfix"));
        assert!(!bug.matches("Fix login#bug"));
        assert!(!bug.matches("Fix login # bug"));
        assert!(bug.matches("Naïve login #ui\t#bug"));
    }

    #[test]
    fn test_id_scheme_round_trips_through_toml() {
        let config: Config = toml::from_str("[Board]\n\n[Ids]\nscheme = \"random\"\n").unwrap();
        assert_eq!(config.ids.scheme, IdScheme::Random);

        let written = toml::to_string(&config).unwrap();
        assert!(written.contains("scheme = \"random\""), "{written}");
        assert_eq!(
            toml::from_str::<Config>(&written).unwrap().ids.scheme,
            IdScheme::Random
        );
    }

    #[test]
    fn test_generated_default_config_names_the_words_scheme() {
        let written = toml::to_string(&Config::default()).unwrap();
        assert!(written.contains("[Ids]"), "{written}");
        assert!(written.contains("scheme = \"words\""), "{written}");
    }
}
