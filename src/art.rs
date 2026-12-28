use iced::advanced::svg::Handle;

/// Original 24-unit line icons, shared by the toolbar and the virtual list.
pub fn glyph(key: &str) -> Handle {
    let path = match key {
        "globe" => {
            "M22 12A10 10 0 1 1 2 12A10 10 0 1 1 22 12ZM2 12H22M12 2C6.5 7 6.5 17 12 22C17.5 17 17.5 7 12 2Z"
        }
        "save" => "M5 3H16L21 8V19Q21 21 19 21H5Q3 21 3 19V5Q3 3 5 3ZM7 3V9H15V3M7 21V13H17V21",
        "ladder" => {
            "M4 3V21M20 3V21M4 8H9M9 5V11M12 5V11M12 8H20M4 16H13M17 16H20M17 13Q13 16 17 19M13 13Q9 16 13 19"
        }
        "trash" => "M3 6H21M9 6V3H15V6M5 6L6 21H18L19 6M10 10V17M14 10V17",
        "library" => "M3 4H10V11H3ZM14 4H21V11H14ZM3 15H10V21H3ZM14 15H21V21H14Z",
        "star" | "fav" => {
            "M12 2.8 15 8.8 21.7 9.8 16.8 14.5 18 21 12 17.9 6 21 7.2 14.5 2.3 9.8 9 8.8Z"
        }
        "mcp" => "M3 9L9 3Q12 0 15 3Q18 6 15 9L9 15M6 12 12 6M12 12 15 9Q18 6 21 9Q24 12 21 15L15 21 18 24M3 15 6 18Q9 21 12 18L18 12",
        "pulse" => "M2 12H7L10 4 14 20 17 12H22",
        "pause" => "M8 5H10V19H8ZM14 5H16V19H14Z",
        "feed" => "M3 16H20M15 11L20 16 15 21M3 4H12V8H3ZM3 12H8",
        "spindle" => "M6 3H18V8H6ZM8 8V13H16V8M10 13V20L12 22 14 20V13M10 17L14 15M10 20L14 18",
        "axes" => "M12 3V13L3 18M12 13L21 18M9 6L12 3 15 6M4 14L3 18 7 19M17 19L21 18 20 14",
        "cnc" => "M2 3H22V21H2ZM16 3V17M2 17H22M6 3V8H12V3M8 8V10H10V8M9 10V12M5 15H13M18.5 6H19.5M18.5 9H19.5M19 13V13.2",
        "machine" => "M3 4H21V18H3ZM9 21H15M12 18V21M7 8H13M7 11H10M17 8V8.1M17 12V12.1",
        "history" => "M3 11A9 9 0 1 1 5.4 18.1M3 5.5V11H8.5M12 7V12L15.5 14.5",
        "settings" => {
            "M10 3H14L14.7 5.3 16.4 6.3 19 5.8 21 9.2 19.2 11V13L21 14.8 19 18.2 16.4 17.7 14.7 18.7 14 21H10L9.3 18.7 7.6 17.7 5 18.2 3 14.8 4.8 13V11L3 9.2 5 5.8 7.6 6.3 9.3 5.3ZM15.2 12A3.2 3.2 0 1 1 8.8 12A3.2 3.2 0 1 1 15.2 12"
        }
        "folder" => {
            "M2.5 7V5.5Q2.5 4 4 4H9L11.5 7H20Q21.5 7 21.5 8.5V18Q21.5 20 19.5 20H4.5Q2.5 20 2.5 18ZM3 9H21"
        }
        "open" => "M3 18V5H9L12 8H19V11M3 19H19L22 11H6Z",
        "macro" => "M10 4 6 20M18 4 14 20M4 9H21M3 15H20",
        "code" => "M9 8 4.5 12 9 16M15 8 19.5 12 15 16M13 5 11 19",
        "file" => {
            "M5 4Q5 2.5 6.5 2.5H14L19.5 8V20Q19.5 21.5 18 21.5H6.5Q5 21.5 5 20ZM14 3V8H19M10 12 8 14 10 16M14.5 12 16.5 14 14.5 16"
        }
        "box" => "M12 2 21 7V17L12 22 3 17V7ZM3 7 12 12 21 7M12 12V22M7.5 4.5 16.5 9.5",
        "plus" => "M5 12H19M12 5V19",
        "x" => "M6 6 18 18M6 18 18 6",
        "search" => "M17.5 10.5A7 7 0 1 1 3.5 10.5A7 7 0 1 1 17.5 10.5M16 16 21 21",
        "filter" => {
            "M3 7H7M11 7H21M3 17H13M17 17H21M11 7A2 2 0 1 1 7 7A2 2 0 1 1 11 7M17 17A2 2 0 1 1 13 17A2 2 0 1 1 17 17"
        }
        "more" => "M5 12H5.2M12 12H12.2M19 12H19.2",
        "refresh" => {
            "M4 10A8.3 8.3 0 0 1 18 6L20 8M20 3V8H15M20 14A8.3 8.3 0 0 1 6 18L4 16M4 21V16H9"
        }
        "right" => "M9 6 15 12 9 18",
        "down" => "M6 9 12 15 18 9",
        "up" => "M6 15 12 9 18 15",
        "arrow" => "M4 12H20M14 6 20 12 14 18",
        "asc" => "M12 20V4M6 10 12 4 18 10",
        "desc" => "M12 4V20M6 14 12 20 18 14",
        "send" => "M21 3 14.5 21 10.5 13.5 3 9.5ZM10.5 13.5 21 3",
        "download" => "M12 3V15M7 10 12 15 17 10M4 15V20H20V15",
        "upload" => "M12 15V3M7 8 12 3 17 8M4 15V20H20V15",
        "compare" => "M3 7H20L16 3M21 17H4L8 21M4 7 4 11M20 17V13",
        "expand" => "M4 10V4H10M14 4H20V10M20 14V20H14M10 20H4V14",
        "copy" => "M9 9H20V21H9ZM15 6V3H4V15H6",
        "check" => "M4 12 9 17 20 6",
        "warn" => "M12 3 22 21H2ZM12 10V14M12 17V17.2",
        "info" => "M22 12A10 10 0 1 1 2 12A10 10 0 1 1 22 12M12 11V17M12 7V7.2",
        "shield" => "M12 2 20 5V11Q20 18 12 22Q4 18 4 11V5ZM8.5 12 11 14.5 16 9.5",
        "link" => {
            "M9 14 15 8M13 5 14 4A4.3 4.3 0 0 1 20 10L16 14Q14 16 12 15M11 19 10 20A4.3 4.3 0 0 1 4 14L8 10Q10 8 12 9"
        }
        "merge" => "M3 7H14M10 3 14 7 10 11M21 17H10M14 13 10 17 14 21",
        "kbd" => {
            "M2 5H22V19H2ZM6 9H6.2M10 9H10.2M14 9H14.2M18 9H18.2M6 12H6.2M10 12H10.2M14 12H14.2M18 12H18.2M8 15H16"
        }
        _ => "M12 4V20M4 12H20",
    };
    let fill = if key == "fav" { "black" } else { "none" };
    let stroke = if key == "more" { "3.3" } else { "1.75" };
    Handle::from_memory(format!(r#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24"><path d="{path}" fill="{fill}" stroke="black" stroke-width="{stroke}" stroke-linecap="round" stroke-linejoin="round"/></svg>"#).into_bytes())
}

pub fn brand() -> Handle {
    Handle::from_memory(include_bytes!("brand.svg").as_slice())
}

// A small isometric machining center in the connection panel.
pub fn mill() -> Handle {
    Handle::from_memory(br##"<svg xmlns="http://www.w3.org/2000/svg" width="200" height="92" viewBox="0 0 200 92">
    <defs>
      <linearGradient id="top" x1="0" x2="1" y1="0" y2="1"><stop stop-color="#bcbaff"/><stop offset="1" stop-color="#7773d9"/></linearGradient>
      <linearGradient id="panel" x1="0" y1="0" x2="0.5" y2="1"><stop stop-color="#8380e4"/><stop offset="1" stop-color="#474698"/></linearGradient>
      <linearGradient id="glass" x1="0" x2="1" y1="0" y2="1"><stop stop-color="#181f45"/><stop offset="1" stop-color="#363979"/></linearGradient>
    </defs>
    <g fill="none" stroke="#424572" stroke-width="0.6">
    <path d="M-20 48 110 102M-20 37 135 102M-20 26 160 102M-20 15 185 102M-20 4 210 102M10 5 220 93M40 6 220 82M70 7 220 71M100 8 220 60"/>
    <path d="M220 48 90 102M220 37 65 102M220 26 40 102M220 15 15 102M220 4 -10 102M190 5 -20 93M160 6 -20 82M130 7 -20 71M100 8 -20 60"/>
    </g>
    <path d="M36 58 100 31 172 62 114 89Z" fill="#161c39"/>
    <g stroke="#c4c6ff" stroke-width=".7" stroke-linejoin="round">
    <path d="M46 20 86 5 149 26 113 43Z" fill="url(#top)"/>
    <path d="M46 20 113 43V84L46 58Z" fill="#353a85"/>
    <path d="M113 43 149 26V67L113 84Z" fill="#303475"/>
    <path d="M46 20 113 43V77L46 52Z" fill="url(#panel)"/>
    <path d="M113 43 149 26V61L113 77Z" fill="#494f9c"/>
    <path d="M61 25 99 38V71L61 57Z" fill="#8383dc"/>
    <path d="M64 31 77 35.5V53L64 48ZM82 37 96 42V60L82 55Z" fill="url(#glass)"/>
    <path d="M67 45 74 40M85 52 93 46M88 53 94 49" stroke="#6b78be"/>
    <path d="M79.5 32V64M61 51 98 65"/>
    <path d="M118 45 141 35V54L118 64Z" fill="url(#glass)"/>
    <path d="M122 59 136 42M128 56 136 46" stroke="#6567aa"/>
    <path d="M63 16 83 9 123 23 105 31Z" fill="#5256a8"/>
    <path d="M74 17 83 13 112 23 104 27Z" fill="#31386e"/>
    <path d="M102 47 115 52V70L102 65Z" fill="#272b59"/>
    <path d="M104 50 113 53V59L104 56Z" fill="#74d9fa"/>
    <path d="M104 59 112 62M104 61 112 64M51 41 57 43M51 44 57 46M51 47 57 49"/>
    <path d="M139 23V10" stroke-width="2"/><path d="M139 15V10" stroke="#64ebce" stroke-width="3"/>
    </g></svg>"##.as_slice())
}
