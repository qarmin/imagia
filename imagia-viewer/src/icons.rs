//! The icons of the bar, drawn from SVG files in the colour of the text around them.

use zelazo::{assets::SvgAssets, ir::named_enum, shell::WindowIcon, svg::SvgSource};

named_enum! {
    pub enum Icon: "icon" {
        OriginalSize => "original",
        FitBest => "fit-best",
        FitStretch => "fit-stretch",
        Dark => "dark",
        Light => "light",
        Help => "help",
    }
}

const WINDOW_ICON: &[u8] = include_bytes!("../assets/imagia-viewer.svg");
const WINDOW_ICON_SIDE: u32 = 64;

impl Icon {
    const fn file(self) -> &'static [u8] {
        match self {
            Self::OriginalSize => include_bytes!("../assets/icons/original.svg"),
            Self::FitBest => include_bytes!("../assets/icons/fit-best.svg"),
            Self::FitStretch => include_bytes!("../assets/icons/fit-stretch.svg"),
            Self::Dark => include_bytes!("../assets/icons/dark.svg"),
            Self::Light => include_bytes!("../assets/icons/light.svg"),
            Self::Help => include_bytes!("../assets/icons/help.svg"),
        }
    }

    /// The image source of the icon in a square of this side.
    pub fn source(self, side: u32) -> String {
        SvgSource::new(self.as_str(), side, side).to_string()
    }
}

pub fn assets() -> SvgAssets {
    let assets = SvgAssets::default();
    let files = assets.files();
    for &icon in Icon::ALL {
        files.add_lazily(icon.as_str(), icon.file());
    }
    assets
}

pub fn window_icon() -> Option<WindowIcon> {
    let decode = imagia::Decode::new(WINDOW_ICON).render_size(WINDOW_ICON_SIDE, WINDOW_ICON_SIDE);
    let image = decode.run().ok()?;
    let (width, height) = (image.width(), image.height());
    WindowIcon::new(image.into_rgba8(), width, height)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_icon_can_be_drawn() {
        for &icon in Icon::ALL {
            SvgAssets::default().files().add(icon.as_str(), icon.file()).unwrap();
        }
        assert!(window_icon().is_some());
    }
}
