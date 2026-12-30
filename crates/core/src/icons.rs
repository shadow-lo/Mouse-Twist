//! Built-in line icons: name and SVG path on a 24 by 24 grid.

static ICONS: [(&str, &str); 34] = [
    ("app", "M4 5h16v14H4zM4 9h16M7 7h.01M10 7h.01"),
    ("apps", "M4 4h6v6H4zM14 4h6v6h-6zM4 14h6v6H4zM14 14h6v6h-6z"),
    ("browser", "M12 3a9 9 0 1 0 0 18a9 9 0 0 0 0-18M3 12h18M12 3c5 5 5 13 0 18M12 3c-5 5-5 13 0 18"),
    ("brush", "M20 4c-6 2-10 6-12 10l2 2c4-2 8-6 10-12M8 14c-3 0-4 2-4 6c4 0 6-1 6-4"),
    ("calculator", "M6 3h12v18H6zM9 7h6M9 12h.01M12 12h.01M15 12h.01M9 16h.01M12 16h.01M15 16h.01"),
    ("camera", "M4 8V4h4M16 4h4v4M20 16v4h-4M8 20H4v-4M12 9a3 3 0 1 0 0 6a3 3 0 0 0 0-6"),
    ("check", "M5 12l5 5l9-10"),
    ("clock", "M12 3a9 9 0 1 0 0 18a9 9 0 0 0 0-18M12 7v5l3 2"),
    ("copy", "M9 9h11v11H9zM5 15H4V4h11v1"),
    ("desktop", "M3 5h18v11H3zM12 16v4M8 20h8"),
    ("dot", "M12 8a4 4 0 1 0 0 8a4 4 0 0 0 0-8"),
    ("download", "M12 4v11M7 10l5 5l5-5M4 20h16"),
    ("file", "M6 3h8l4 4v14H6zM14 3v4h4M9 12h6M9 16h6"),
    ("folder", "M3 7a2 2 0 0 1 2-2h4l2 3h8a2 2 0 0 1 2 2v7a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z"),
    ("keyboard", "M3 6h18v12H3zM7 10h.01M12 10h.01M17 10h.01M8 14h8"),
    ("lock", "M6 11h12v9H6zM8.5 11V8a3.5 3.5 0 0 1 7 0v3"),
    ("mail", "M3 6h18v12H3zM3 7l9 7l9-7"),
    ("minimize", "M3 5h18v14H3zM8 15h8"),
    ("mouse", "M8 3h8a3 3 0 0 1 3 3v9a7 7 0 0 1-14 0V6a3 3 0 0 1 3-3M12 3v7M5 10h14"),
    ("mute", "M4 9h4l5-4v14l-5-4H4zM17 10l4 4M21 10l-4 4"),
    ("next", "M5 5l10 7l-10 7zM19 5v14"),
    ("note", "M5 20l1-5L16 5l3 3L9 18zM14 7l3 3"),
    ("open", "M10 5H5v14h14v-5M14 4h6v6M20 4l-9 9"),
    ("pin", "M9 3h6l-1 7l3 3H7l3-3zM12 13v8"),
    ("play", "M7 4l13 8l-13 8z"),
    ("previous", "M19 5l-10 7l10 7zM5 5v14"),
    ("save", "M4 4h12l4 4v12H4zM8 4v5h7V4M8 20v-6h8v6"),
    ("settings", "M4 7h9M17 7h3M15 5v4M4 12h3M11 12h9M9 10v4M4 17h7M15 17h5M13 15v4"),
    ("shield", "M12 3l8 3v6c0 5-4 8-8 9c-4-1-8-4-8-9V6z"),
    ("star", "M12 3l2.7 5.6l6.1.8l-4.5 4.2l1.1 6.1L12 16.8l-5.4 2.9l1.1-6.1L3.2 9.4l6.1-.8z"),
    ("terminal", "M3 5h18v14H3zM7 9l3 3l-3 3M13 15h4"),
    ("text", "M5 7V5h14v2M12 5v14M9 19h6"),
    ("volume_down", "M4 9h4l5-4v14l-5-4H4zM16 12h6"),
    ("volume_up", "M4 9h4l5-4v14l-5-4H4zM19 9v6M16 12h6"),
];

/// Every name with its path.
pub fn all() -> &'static [(&'static str, &'static str)] {
    &ICONS
}

pub fn find(name: &str) -> Option<&'static str> {
    ICONS.iter().find(|(known, _)| *known == name).map(|(_, path)| *path)
}

/// All icon names, for error messages.
pub fn names() -> String {
    ICONS.map(|(name, _)| name).join(", ")
}
