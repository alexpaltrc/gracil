//! Gracil's icons, drawn on a grid of 16 with lines of 1.25, like Windows 11's own.

use gpui::{Hsla, Styled, Svg, px, svg};

macro_rules! icons {
    ($($name:ident = $body:literal;)*) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        pub enum Icon { $($name),* }

        impl Icon {
            fn data(self) -> &'static [u8] {
                match self {
                    $(Self::$name => concat!(
                        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16" fill="none" stroke="#000" stroke-width="1.25" stroke-linecap="round" stroke-linejoin="round">"##,
                        $body,
                        "</svg>",
                    ).as_bytes()),*
                }
            }
        }
    };
}

icons! {
    Pause = r##"<path d="M5.200 3.600v8.800M10.800 3.600v8.800" stroke-width="2.4"/>"##;
    Play = r##"<path d="M5 3.2v9.6l7.6-4.8z" fill="#000"/>"##;
    Stop = r##"<rect x="3.625" y="3.625" width="8.750" height="8.750" rx="1.2" fill="#000"/>"##;
    AddFile = r##"<path d="M8 13.500H4A1.500 1.500 0 0 1 2.500 12V3A1.500 1.500 0 0 1 4 1.500h4.500l4 4V8M8.500 1.500v4h4M12.500 10.500v4M10.500 12.500h4"/>"##;
    AddFolder = r##"<path d="M8.500 13H3a1.500 1.500 0 0 1-1.500-1.500v-7A1.500 1.500 0 0 1 3 3h3l1.500 2H13a1.500 1.500 0 0 1 1.500 1.500v1.500M12.500 10.500v4M10.500 12.500h4"/>"##;
    Folder = r##"<path d="M1.500 11.500v-7A1.500 1.500 0 0 1 3 3h3l1.500 2H13a1.500 1.500 0 0 1 1.500 1.500v5A1.500 1.500 0 0 1 13 13H3a1.500 1.500 0 0 1-1.500-1.500z"/>"##;
    Down = r##"<path d="M4 6.500l4 4 4-4"/>"##;
    Up = r##"<path d="M4 9.500l4-4 4 4"/>"##;
    Close = r##"<path d="M4 4l8 8M12 4l-8 8"/>"##;
    Open = r##"<path d="M7 3.500H4A1.500 1.500 0 0 0 2.500 5v7A1.500 1.500 0 0 0 4 13.500h7a1.500 1.500 0 0 0 1.500-1.500V9M9.500 2.500h4v4M13.500 2.500l-6 6"/>"##;
    Done = r##"<path d="M3 8.500l3.300 3.300L13 5"/>"##;
    Warning = r##"<path d="M8 2.500l6 11H2zM8 6.500v3.500M8 11.800v.2"/>"##;
    Arrive = r##"<path d="M8 2.500v9M4 7.500l4 4 4-4"/>"##;
    Photo = r##"<rect x="2" y="3" width="12" height="10" rx="1.500"/><path d="M2.500 12l3.700-4 2.600 2.700L10.500 9l3.200 3.200"/><circle cx="10.600" cy="6" r=".9"/>"##;
    Video = r##"<rect x="2" y="3" width="12" height="10" rx="1.500"/><path d="M6.800 5.900v4.200l3.500-2.100z"/>"##;
}

/// `icon` as wide as `side`.
pub fn icon(icon: Icon, side: f32, color: impl Into<Hsla>) -> Svg {
    svg()
        .data(icon.data())
        .size(px(side))
        .flex_none()
        .text_color(color.into())
}
