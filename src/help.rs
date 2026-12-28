use ratatui::{
    Frame,
    layout::{Alignment, Constraint, Flex, Layout, Rect},
    style::{Color, Style, Stylize},
    widgets::{Block, Borders, Clear, Padding, Paragraph},
};

pub fn show_help_popup(frame: &mut Frame) {
    let area = frame.area();

    fn center_horizontal(area: Rect, width: u16) -> Rect {
        let [area] = Layout::horizontal([Constraint::Length(width)])
            .flex(Flex::Center)
            .areas(area);
        area
    }
    fn center_vertical(area: Rect, height: u16) -> Rect {
        let [area] = Layout::vertical([Constraint::Length(height)])
            .flex(Flex::Center)
            .areas(area);
        area
    }
    let block = Block::default()
        .title("Help")
        .padding(Padding::new(2, 2, 1, 1))
        .borders(Borders::ALL)
        .border_style(Style::default().fg(Color::White).bg(Color::Black));

    let keybindings = vec![
        ("o", "Add new item after the current selection"),
        ("Shift-o", "Add new item before the current selection"),
        ("d", "Delete selected item"),
        ("Enter", "Edit current item"),
        ("v", "View item (j/k scroll, Esc/q close)"),
        ("e", "Edit item's file in external editor"),
        ("c", "Copy selected item's id to clipboard"),
        ("Shift-c", "Copy item's title with tags and id"),
        ("Ctrl-o", "Add new list to the current board"),
        ("Ctrl-d", "Delete the current list"),
        ("Space", "Toggle item strikethrough, or all marked"),
        ("Shift-d", "Sweep all done items into the last list"),
        ("/", "Search for items"),
        ("n", "Jump to the next search match"),
        ("Shift-n", "Jump to the previous search match"),
        ("Down or j", "Move down"),
        ("Up or k", "Move up"),
        ("PgUp/PgDn", "Move up or down a page"),
        ("Right or l", "Move right"),
        ("Left or h", "Move left"),
        ("Ctrl-h", "Move item to previous list"),
        ("Ctrl-l", "Move item to next list"),
        ("Ctrl-j", "Deprioritize selected item"),
        ("Ctrl-k", "Prioritize selected item"),
        ("Ctrl-PgUp/Dn", "Move item up or down a page"),
        ("m", "Mark or unmark item, to act on several"),
        ("Shift-Up/Down", "Mark items while moving up or down"),
        ("-", "Put the divider under item, or at end"),
        ("_", "Show or hide the dividers of all lists"),
        ("Shift-h", "Shuffle list right"),
        ("Shift-l", "Shuffle list left"),
        ("Tab", "Navigate to the item child-board"),
        ("Esc", "Clear marks, or go to the parent-board"),
        ("y", "Yank selected item"),
        ("x", "Cut selected item"),
        ("p", "Paste item"),
        ("u", "Undo action"),
        ("r", "Redo action"),
        ("q", "Quit"),
    ];
    let header_rows = 1;
    let border_rows = 2;
    let padding_rows = 2;
    let height = keybindings.len() as u16 + header_rows + border_rows + padding_rows;
    let area = center_vertical(center_horizontal(area, 60), height);

    let mut items: Vec<ratatui::text::Line> = keybindings
        .iter()
        .map(|(key, action)| {
            ratatui::text::Line::from(vec![
                ratatui::text::Span::raw(*key).bold().yellow(),
                ratatui::text::Span::raw(" ".repeat(14 - key.len())),
                ratatui::text::Span::styled(*action, Style::new()),
            ])
        })
        .collect::<Vec<ratatui::text::Line>>();
    items.insert(
        0,
        ratatui::text::Line::from(vec![
            ratatui::text::Span::raw("key").bold().underlined(),
            ratatui::text::Span::raw("           "),
            ratatui::text::Span::raw("Action").bold().underlined(),
        ]),
    );

    let content = Paragraph::new(items)
        .style(Style::default().fg(Color::White).bg(Color::Black))
        .block(block);

    let footer = Paragraph::new("Press any key to close").dark_gray();

    frame.render_widget(Clear, area);
    frame.render_widget(content, area);
    frame.render_widget(
        footer.alignment(Alignment::Center),
        Rect::new(area.x + 1, area.y + area.height - 2, area.width - 2, 1),
    );
}
