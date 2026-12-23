use std::sync::LazyLock;

use anyhow::Result;
use regex::Regex;

use crate::operations::indexation::generate_exif::{generate_exif_for_video, read_exif};
use crate::public::structure::abstract_data::AbstractData;

#[derive(Debug, Clone, Copy, PartialEq, bitcode::Encode, bitcode::Decode, serde::Serialize)]
pub struct Coordinates {
    pub latitude: f64,
    pub longitude: f64,
}

impl Coordinates {
    pub fn new(latitude: f64, longitude: f64) -> Option<Self> {
        ((-90.0..=90.0).contains(&latitude) && (-180.0..=180.0).contains(&longitude)).then_some(
            Self {
                latitude,
                longitude,
            },
        )
    }

    pub fn cartesian(self) -> [f64; 3] {
        let latitude = self.latitude.to_radians();
        let longitude = self.longitude.to_radians();
        [
            latitude.cos() * longitude.cos(),
            latitude.cos() * longitude.sin(),
            latitude.sin(),
        ]
    }
}

pub fn from_media(data: &AbstractData) -> Result<Option<Coordinates>> {
    match data {
        AbstractData::Image(_) => match read_exif(&data.imported_path()) {
            Ok(exif) => Ok(image_coordinates(&exif)),
            Err(error)
                if error.downcast_ref::<std::io::Error>().is_some()
                    || matches!(
                        error.downcast_ref::<exif::Error>(),
                        Some(exif::Error::Io(_))
                    ) =>
            {
                Err(error)
            }
            Err(_) => Ok(None),
        },
        AbstractData::Video(_) => {
            let cached = data.exif_vec().and_then(video_coordinates);
            if cached.is_some() {
                return Ok(cached);
            }
            // Older records already probed by ffprobe have no GPS when their format has no location tag.
            if data
                .exif_vec()
                .is_some_and(|metadata| metadata.contains_key("format_name"))
            {
                return Ok(None);
            }
            Ok(video_coordinates(&generate_exif_for_video(data)?))
        }
        AbstractData::Album(_) => Ok(None),
    }
}

fn image_coordinates(exif: &exif::Exif) -> Option<Coordinates> {
    let latitude = angle(
        exif,
        exif::Tag::GPSLatitude,
        exif::Tag::GPSLatitudeRef,
        b'N',
        b'S',
    )?;
    let longitude = angle(
        exif,
        exif::Tag::GPSLongitude,
        exif::Tag::GPSLongitudeRef,
        b'E',
        b'W',
    )?;
    Coordinates::new(latitude, longitude)
}

fn angle(
    exif: &exif::Exif,
    tag: exif::Tag,
    reference: exif::Tag,
    positive: u8,
    negative: u8,
) -> Option<f64> {
    let exif::Value::Rational(values) = &exif.get_field(tag, exif::In::PRIMARY)?.value else {
        return None;
    };
    let [degrees, minutes, seconds] = values.as_slice() else {
        return None;
    };
    let exif::Value::Ascii(refs) = &exif.get_field(reference, exif::In::PRIMARY)?.value else {
        return None;
    };
    let direction = refs.first()?.first()?.to_ascii_uppercase();
    let (degrees, minutes, seconds) = (degrees.to_f64(), minutes.to_f64(), seconds.to_f64());
    if !degrees.is_finite() || !(0.0..60.0).contains(&minutes) || !(0.0..60.0).contains(&seconds) {
        return None;
    }
    let angle = degrees + minutes / 60.0 + seconds / 3600.0;
    if direction == positive {
        Some(angle)
    } else if direction == negative {
        Some(-angle)
    } else {
        None
    }
}

fn video_coordinates(tags: &std::collections::BTreeMap<String, String>) -> Option<Coordinates> {
    [
        "tag:com.apple.quicktime.location.iso6709",
        "tag:location",
        "tag:location-eng",
    ]
    .into_iter()
    .find_map(|key| {
        tags.iter()
            .find(|(name, _)| name.eq_ignore_ascii_case(key))
            .and_then(|(_, value)| iso6709(value))
    })
}

fn iso6709(value: &str) -> Option<Coordinates> {
    static PATTERN: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"^([+-][0-9]{2}(?:\.[0-9]+)?)([+-][0-9]{3}(?:\.[0-9]+)?)(?:[+-][0-9]+(?:\.[0-9]+)?)?/?$")
            .expect("valid ISO 6709 decimal regex")
    });
    let captures = PATTERN.captures(value.trim())?;
    Coordinates::new(captures[1].parse().ok()?, captures[2].parse().ok()?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    #[test]
    fn reads_image_gps_rationals_and_hemispheres() {
        let mut tiff = b"II*\0\x08\0\0\0".to_vec();
        tiff.extend(1_u16.to_le_bytes());
        tiff.extend(0x8825_u16.to_le_bytes());
        tiff.extend(4_u16.to_le_bytes());
        tiff.extend(1_u32.to_le_bytes());
        tiff.extend(26_u32.to_le_bytes());
        tiff.extend(0_u32.to_le_bytes());
        tiff.extend(4_u16.to_le_bytes());
        for (tag, kind, count, value) in [
            (1_u16, 2_u16, 2_u32, u32::from(b'S')),
            (2, 5, 3, 80),
            (3, 2, 2, u32::from(b'E')),
            (4, 5, 3, 104),
        ] {
            tiff.extend(tag.to_le_bytes());
            tiff.extend(kind.to_le_bytes());
            tiff.extend(count.to_le_bytes());
            tiff.extend(value.to_le_bytes());
        }
        tiff.extend(0_u32.to_le_bytes());
        for number in [30_u32, 1, 15, 1, 0, 1, 120, 1, 7, 1, 30, 1] {
            tiff.extend(number.to_le_bytes());
        }
        let exif = exif::Reader::new().read_raw(tiff).unwrap();
        assert_eq!(image_coordinates(&exif), Coordinates::new(-30.25, 120.125));
    }

    #[test]
    fn parses_quicktime_and_android_coordinates_and_checks_ranges() {
        let tags = BTreeMap::from([(
            "TAG:com.apple.quicktime.location.ISO6709".into(),
            "+30.2500+120.1500+18.0/".into(),
        )]);
        assert_eq!(video_coordinates(&tags), Coordinates::new(30.25, 120.15));
        assert_eq!(
            iso6709("-12.2500-077.0250/"),
            Coordinates::new(-12.25, -77.025)
        );
        assert!(iso6709("+91.2500+120.1500/").is_none());
        assert!(iso6709("+30.2500+199.1500/").is_none());
        assert!(iso6709("somewhere").is_none());
    }
}
