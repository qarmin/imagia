use core::ops::{BitOr, BitOrAssign, Sub};

/// What a metadata block holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    Exif,
    Xmp,
    Iptc,
    /// Text comments (JPEG COM, PNG text chunks, GIF comment extensions).
    Comment,
    Icc,
    /// Vendor blocks (JPEG `APPn` segments, PNG tIME, JUMBF boxes) that do not influence decoding.
    Other,
}

impl Kind {
    pub const fn flag(self) -> MetadataKinds {
        match self {
            Self::Exif => MetadataKinds::EXIF,
            Self::Xmp => MetadataKinds::XMP,
            Self::Iptc => MetadataKinds::IPTC,
            Self::Comment => MetadataKinds::COMMENTS,
            Self::Icc => MetadataKinds::ICC,
            Self::Other => MetadataKinds::OTHER,
        }
    }
}

/// A set of metadata kinds to act on.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct MetadataKinds(u16);

impl MetadataKinds {
    pub const NONE: Self = Self(0);
    pub const EXIF: Self = Self(1);
    pub const XMP: Self = Self(1 << 1);
    pub const IPTC: Self = Self(1 << 2);
    pub const COMMENTS: Self = Self(1 << 3);
    pub const ICC: Self = Self(1 << 4);
    pub const OTHER: Self = Self(1 << 5);
    /// The thumbnail inside EXIF.
    pub const THUMBNAIL: Self = Self(1 << 6);
    /// With `EXIF`: also the orientation tag, which is kept otherwise.
    pub const ORIENTATION: Self = Self(1 << 7);

    /// Everything that identifies the author or the camera: all kinds except the ICC profile and the orientation.
    pub const fn privacy() -> Self {
        Self(Self::EXIF.0 | Self::XMP.0 | Self::IPTC.0 | Self::COMMENTS.0 | Self::OTHER.0 | Self::THUMBNAIL.0)
    }

    pub const fn all() -> Self {
        Self(Self::privacy().0 | Self::ICC.0 | Self::ORIENTATION.0)
    }

    pub const fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }

    pub const fn is_empty(self) -> bool {
        self.0 == 0
    }
}

impl BitOr for MetadataKinds {
    type Output = Self;

    fn bitor(self, rhs: Self) -> Self {
        Self(self.0 | rhs.0)
    }
}

impl BitOrAssign for MetadataKinds {
    fn bitor_assign(&mut self, rhs: Self) {
        self.0 |= rhs.0;
    }
}

impl Sub for MetadataKinds {
    type Output = Self;

    fn sub(self, rhs: Self) -> Self {
        Self(self.0 & !rhs.0)
    }
}
