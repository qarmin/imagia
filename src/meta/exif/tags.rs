//! Names and value types of the tags of TIFF 6.0, Exif 3.0 (CIPA DC-008), the Exif GPS and interoperability directories,
//! written from those specifications (plus the Windows XP tags Microsoft documents).

use super::Ifd;

pub struct TagInfo {
    pub ifd: Ifd,
    pub id: u16,
    pub name: &'static str,
    /// Allowed TIFF types as a bit mask over the type ids.
    pub types: u16,
}

/// Type letters: B byte, A ascii, S short, L long, R rational, b sbyte, U undefined, s sshort, l slong, r srational,
/// F float, D double.
const fn mask(letters: &str) -> u16 {
    let bytes = letters.as_bytes();
    let mut out = 0;
    let mut i = 0;
    while i < bytes.len() {
        let id = match bytes[i] {
            b'B' => 1,
            b'A' => 2,
            b'S' => 3,
            b'L' => 4,
            b'R' => 5,
            b'b' => 6,
            b'U' => 7,
            b's' => 8,
            b'l' => 9,
            b'r' => 10,
            b'F' => 11,
            b'D' => 12,
            _ => 0,
        };
        out |= 1 << id;
        i += 1;
    }
    out
}

const fn t(ifd: Ifd, id: u16, name: &'static str, types: &str) -> TagInfo {
    TagInfo {
        ifd,
        id,
        name,
        types: mask(types),
    }
}

use Ifd::{Exif as E, Gps as G, Interop as I, Primary as P};

pub static TAGS: &[TagInfo] = &[
    t(P, 0x00FE, "NewSubfileType", "L"),
    t(P, 0x00FF, "SubfileType", "S"),
    t(P, 0x0100, "ImageWidth", "SL"),
    t(P, 0x0101, "ImageLength", "SL"),
    t(P, 0x0102, "BitsPerSample", "S"),
    t(P, 0x0103, "Compression", "S"),
    t(P, 0x0106, "PhotometricInterpretation", "S"),
    t(P, 0x0107, "Threshholding", "S"),
    t(P, 0x0108, "CellWidth", "S"),
    t(P, 0x0109, "CellLength", "S"),
    t(P, 0x010A, "FillOrder", "S"),
    t(P, 0x010D, "DocumentName", "A"),
    t(P, 0x010E, "ImageDescription", "A"),
    t(P, 0x010F, "Make", "A"),
    t(P, 0x0110, "Model", "A"),
    t(P, 0x0111, "StripOffsets", "SL"),
    t(P, 0x0112, "Orientation", "S"),
    t(P, 0x0115, "SamplesPerPixel", "S"),
    t(P, 0x0116, "RowsPerStrip", "SL"),
    t(P, 0x0117, "StripByteCounts", "SL"),
    t(P, 0x0118, "MinSampleValue", "S"),
    t(P, 0x0119, "MaxSampleValue", "S"),
    t(P, 0x011A, "XResolution", "R"),
    t(P, 0x011B, "YResolution", "R"),
    t(P, 0x011C, "PlanarConfiguration", "S"),
    t(P, 0x011D, "PageName", "A"),
    t(P, 0x011E, "XPosition", "R"),
    t(P, 0x011F, "YPosition", "R"),
    t(P, 0x0120, "FreeOffsets", "L"),
    t(P, 0x0121, "FreeByteCounts", "L"),
    t(P, 0x0122, "GrayResponseUnit", "S"),
    t(P, 0x0123, "GrayResponseCurve", "S"),
    t(P, 0x0124, "T4Options", "L"),
    t(P, 0x0125, "T6Options", "L"),
    t(P, 0x0128, "ResolutionUnit", "S"),
    t(P, 0x0129, "PageNumber", "S"),
    t(P, 0x012D, "TransferFunction", "S"),
    t(P, 0x0131, "Software", "A"),
    t(P, 0x0132, "DateTime", "A"),
    t(P, 0x013B, "Artist", "A"),
    t(P, 0x013C, "HostComputer", "A"),
    t(P, 0x013D, "Predictor", "S"),
    t(P, 0x013E, "WhitePoint", "R"),
    t(P, 0x013F, "PrimaryChromaticities", "R"),
    t(P, 0x0140, "ColorMap", "S"),
    t(P, 0x0141, "HalftoneHints", "S"),
    t(P, 0x0142, "TileWidth", "SL"),
    t(P, 0x0143, "TileLength", "SL"),
    t(P, 0x0144, "TileOffsets", "L"),
    t(P, 0x0145, "TileByteCounts", "SL"),
    t(P, 0x014A, "SubIFDs", "L"),
    t(P, 0x014C, "InkSet", "S"),
    t(P, 0x014D, "InkNames", "A"),
    t(P, 0x014E, "NumberOfInks", "S"),
    t(P, 0x0150, "DotRange", "BS"),
    t(P, 0x0151, "TargetPrinter", "A"),
    t(P, 0x0152, "ExtraSamples", "S"),
    t(P, 0x0153, "SampleFormat", "S"),
    t(P, 0x0201, "JPEGInterchangeFormat", "L"),
    t(P, 0x0202, "JPEGInterchangeFormatLength", "L"),
    t(P, 0x0211, "YCbCrCoefficients", "R"),
    t(P, 0x0212, "YCbCrSubSampling", "S"),
    t(P, 0x0213, "YCbCrPositioning", "S"),
    t(P, 0x0214, "ReferenceBlackWhite", "R"),
    t(P, 0x02BC, "XMP", "BU"),
    t(P, 0x8298, "Copyright", "A"),
    t(P, 0x83BB, "IPTC-NAA", "LBU"),
    t(P, 0x8649, "PhotoshopImageResources", "BU"),
    t(P, 0x8769, "ExifIFD", "L"),
    t(P, 0x8773, "ICCProfile", "U"),
    t(P, 0x8825, "GPSInfo", "L"),
    t(P, 0x9C9B, "XPTitle", "B"),
    t(P, 0x9C9C, "XPComment", "B"),
    t(P, 0x9C9D, "XPAuthor", "B"),
    t(P, 0x9C9E, "XPKeywords", "B"),
    t(P, 0x9C9F, "XPSubject", "B"),
    t(E, 0x829A, "ExposureTime", "R"),
    t(E, 0x829D, "FNumber", "R"),
    t(E, 0x8822, "ExposureProgram", "S"),
    t(E, 0x8824, "SpectralSensitivity", "A"),
    t(E, 0x8827, "ISOSpeedRatings", "S"),
    t(E, 0x8828, "OECF", "U"),
    t(E, 0x8830, "SensitivityType", "S"),
    t(E, 0x8831, "StandardOutputSensitivity", "L"),
    t(E, 0x8832, "RecommendedExposureIndex", "L"),
    t(E, 0x8833, "ISOSpeed", "L"),
    t(E, 0x8834, "ISOSpeedLatitudeyyy", "L"),
    t(E, 0x8835, "ISOSpeedLatitudezzz", "L"),
    t(E, 0x9000, "ExifVersion", "U"),
    t(E, 0x9003, "DateTimeOriginal", "A"),
    t(E, 0x9004, "DateTimeDigitized", "A"),
    t(E, 0x9010, "OffsetTime", "A"),
    t(E, 0x9011, "OffsetTimeOriginal", "A"),
    t(E, 0x9012, "OffsetTimeDigitized", "A"),
    t(E, 0x9101, "ComponentsConfiguration", "U"),
    t(E, 0x9102, "CompressedBitsPerPixel", "R"),
    t(E, 0x9201, "ShutterSpeedValue", "r"),
    t(E, 0x9202, "ApertureValue", "R"),
    t(E, 0x9203, "BrightnessValue", "r"),
    t(E, 0x9204, "ExposureBiasValue", "r"),
    t(E, 0x9205, "MaxApertureValue", "R"),
    t(E, 0x9206, "SubjectDistance", "R"),
    t(E, 0x9207, "MeteringMode", "S"),
    t(E, 0x9208, "LightSource", "S"),
    t(E, 0x9209, "Flash", "S"),
    t(E, 0x920A, "FocalLength", "R"),
    t(E, 0x9214, "SubjectArea", "S"),
    t(E, 0x927C, "MakerNote", "U"),
    t(E, 0x9286, "UserComment", "U"),
    t(E, 0x9290, "SubSecTime", "A"),
    t(E, 0x9291, "SubSecTimeOriginal", "A"),
    t(E, 0x9292, "SubSecTimeDigitized", "A"),
    t(E, 0x9400, "Temperature", "r"),
    t(E, 0x9401, "Humidity", "R"),
    t(E, 0x9402, "Pressure", "R"),
    t(E, 0x9403, "WaterDepth", "r"),
    t(E, 0x9404, "Acceleration", "R"),
    t(E, 0x9405, "CameraElevationAngle", "r"),
    t(E, 0xA000, "FlashpixVersion", "U"),
    t(E, 0xA001, "ColorSpace", "S"),
    t(E, 0xA002, "PixelXDimension", "SL"),
    t(E, 0xA003, "PixelYDimension", "SL"),
    t(E, 0xA004, "RelatedSoundFile", "A"),
    t(E, 0xA005, "InteroperabilityIFD", "L"),
    t(E, 0xA20B, "FlashEnergy", "R"),
    t(E, 0xA20C, "SpatialFrequencyResponse", "U"),
    t(E, 0xA20E, "FocalPlaneXResolution", "R"),
    t(E, 0xA20F, "FocalPlaneYResolution", "R"),
    t(E, 0xA210, "FocalPlaneResolutionUnit", "S"),
    t(E, 0xA214, "SubjectLocation", "S"),
    t(E, 0xA215, "ExposureIndex", "R"),
    t(E, 0xA217, "SensingMethod", "S"),
    t(E, 0xA300, "FileSource", "U"),
    t(E, 0xA301, "SceneType", "U"),
    t(E, 0xA302, "CFAPattern", "U"),
    t(E, 0xA401, "CustomRendered", "S"),
    t(E, 0xA402, "ExposureMode", "S"),
    t(E, 0xA403, "WhiteBalance", "S"),
    t(E, 0xA404, "DigitalZoomRatio", "R"),
    t(E, 0xA405, "FocalLengthIn35mmFilm", "S"),
    t(E, 0xA406, "SceneCaptureType", "S"),
    t(E, 0xA407, "GainControl", "S"),
    t(E, 0xA408, "Contrast", "S"),
    t(E, 0xA409, "Saturation", "S"),
    t(E, 0xA40A, "Sharpness", "S"),
    t(E, 0xA40B, "DeviceSettingDescription", "U"),
    t(E, 0xA40C, "SubjectDistanceRange", "S"),
    t(E, 0xA420, "ImageUniqueID", "A"),
    t(E, 0xA430, "CameraOwnerName", "A"),
    t(E, 0xA431, "BodySerialNumber", "A"),
    t(E, 0xA432, "LensSpecification", "R"),
    t(E, 0xA433, "LensMake", "A"),
    t(E, 0xA434, "LensModel", "A"),
    t(E, 0xA435, "LensSerialNumber", "A"),
    t(E, 0xA436, "ImageTitle", "A"),
    t(E, 0xA437, "Photographer", "A"),
    t(E, 0xA438, "ImageEditor", "A"),
    t(E, 0xA439, "CameraFirmware", "A"),
    t(E, 0xA43A, "RAWDevelopingSoftware", "A"),
    t(E, 0xA43B, "ImageEditingSoftware", "A"),
    t(E, 0xA43C, "MetadataEditingSoftware", "A"),
    t(E, 0xA460, "CompositeImage", "S"),
    t(E, 0xA461, "SourceImageNumberOfCompositeImage", "S"),
    t(E, 0xA462, "SourceExposureTimesOfCompositeImage", "U"),
    t(E, 0xA500, "Gamma", "R"),
    t(I, 0x0001, "InteroperabilityIndex", "A"),
    t(I, 0x0002, "InteroperabilityVersion", "U"),
    t(I, 0x1000, "RelatedImageFileFormat", "A"),
    t(I, 0x1001, "RelatedImageWidth", "SL"),
    t(I, 0x1002, "RelatedImageLength", "SL"),
    t(G, 0x0000, "GPSVersionID", "B"),
    t(G, 0x0001, "GPSLatitudeRef", "A"),
    t(G, 0x0002, "GPSLatitude", "R"),
    t(G, 0x0003, "GPSLongitudeRef", "A"),
    t(G, 0x0004, "GPSLongitude", "R"),
    t(G, 0x0005, "GPSAltitudeRef", "B"),
    t(G, 0x0006, "GPSAltitude", "R"),
    t(G, 0x0007, "GPSTimeStamp", "R"),
    t(G, 0x0008, "GPSSatellites", "A"),
    t(G, 0x0009, "GPSStatus", "A"),
    t(G, 0x000A, "GPSMeasureMode", "A"),
    t(G, 0x000B, "GPSDOP", "R"),
    t(G, 0x000C, "GPSSpeedRef", "A"),
    t(G, 0x000D, "GPSSpeed", "R"),
    t(G, 0x000E, "GPSTrackRef", "A"),
    t(G, 0x000F, "GPSTrack", "R"),
    t(G, 0x0010, "GPSImgDirectionRef", "A"),
    t(G, 0x0011, "GPSImgDirection", "R"),
    t(G, 0x0012, "GPSMapDatum", "A"),
    t(G, 0x0013, "GPSDestLatitudeRef", "A"),
    t(G, 0x0014, "GPSDestLatitude", "R"),
    t(G, 0x0015, "GPSDestLongitudeRef", "A"),
    t(G, 0x0016, "GPSDestLongitude", "R"),
    t(G, 0x0017, "GPSDestBearingRef", "A"),
    t(G, 0x0018, "GPSDestBearing", "R"),
    t(G, 0x0019, "GPSDestDistanceRef", "A"),
    t(G, 0x001A, "GPSDestDistance", "R"),
    t(G, 0x001B, "GPSProcessingMethod", "U"),
    t(G, 0x001C, "GPSAreaInformation", "U"),
    t(G, 0x001D, "GPSDateStamp", "A"),
    t(G, 0x001E, "GPSDifferential", "S"),
    t(G, 0x001F, "GPSHPositioningError", "R"),
];

/// The table entry of tag `id` in `ifd`; the thumbnail directory uses the TIFF tags of the primary one.
pub fn info(ifd: Ifd, id: u16) -> Option<&'static TagInfo> {
    let ifd = if ifd == Ifd::Thumbnail { Ifd::Primary } else { ifd };
    TAGS.iter().find(|t| t.ifd == ifd && t.id == id)
}

/// Tags that describe the image data or link the directories; they cannot be changed or removed one by one.
pub fn is_structural(id: u16, ifd: Ifd) -> bool {
    match ifd {
        Ifd::Primary | Ifd::Thumbnail => matches!(
            id,
            0x00FE..=0x010A
                | 0x0111
                | 0x0115..=0x0119
                | 0x011C
                | 0x0122..=0x0125
                | 0x0140..=0x0145
                | 0x014A
                | 0x014C
                | 0x014E
                | 0x0150
                | 0x0152
                | 0x0153
                | 0x0201
                | 0x0202
                | 0x0211
                | 0x0212
                | 0x8769
                | 0x8825
        ),
        Ifd::Exif => id == 0xA005,
        Ifd::Gps | Ifd::Interop => false,
    }
}

/// The directory name used in `"Group:Tag"` keys.
pub fn group_name(ifd: Ifd) -> &'static str {
    match ifd {
        Ifd::Primary => "IFD0",
        Ifd::Exif => "ExifIFD",
        Ifd::Gps => "GPS",
        Ifd::Interop => "InteropIFD",
        Ifd::Thumbnail => "IFD1",
    }
}
