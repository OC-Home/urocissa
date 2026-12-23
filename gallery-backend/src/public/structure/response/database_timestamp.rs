use serde::ser::Error as _;
use serde::{Deserialize, Serialize, Serializer};

use crate::{
    public::structure::abstract_data::AbstractData, router::claims::claims_hash::ClaimsHash,
};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DataBaseTimestampReturn {
    #[serde(serialize_with = "serialize_gallery_record")]
    pub abstract_data: AbstractData,
    pub timestamp: i64,
    pub token: String,
}

fn serialize_gallery_record<S>(data: &AbstractData, serializer: S) -> Result<S::Ok, S::Error>
where
    S: Serializer,
{
    // The flattened domain record includes both object and metadata IDs.
    let mut record = serde_json::to_value(data).map_err(S::Error::custom)?;
    record["id"] = serde_json::Value::String(data.hash().to_string());
    record.serialize(serializer)
}

impl DataBaseTimestampReturn {
    pub fn new(
        abstract_data: AbstractData,
        priority_list: &[&str],
        token_timestamp: i64,
        allow_original: bool,
    ) -> crate::router::AppResult<Self> {
        let timestamp = abstract_data.compute_timestamp(priority_list);
        let hash = match &abstract_data {
            AbstractData::Image(img) => Some(img.object.id),
            AbstractData::Video(vid) => Some(vid.object.id),
            AbstractData::Album(alb) => alb.metadata.cover,
        };
        let token = hash
            .map(|id| ClaimsHash::new(id, token_timestamp, allow_original).encode())
            .transpose()?
            .unwrap_or_default();
        Ok(Self {
            abstract_data,
            timestamp,
            token,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::DataBaseTimestampReturn;
    use crate::public::structure::{
        abstract_data::AbstractData,
        album::{AlbumCombined, metadata::AlbumMetadata},
        image::{ImageCombined, ImageMetadata},
        object::{ObjectSchema, ObjectType},
        video::{VideoCombined, VideoMetadata},
    };
    use arrayvec::ArrayString;
    use serde_json::{Value, json};

    #[test]
    fn gallery_response_emits_one_canonical_id_for_each_record_type() {
        let id = ArrayString::from("object-id").unwrap();
        let metadata_id = ArrayString::from("legacy-metadata-id").unwrap();
        let mut image_object = ObjectSchema::new(id, ObjectType::Image);
        image_object.cache_version = 3;
        let mut video_metadata = VideoMetadata::new(metadata_id, 80, 1, 1, "mp4".to_owned());
        video_metadata.duration = 2.5;

        let records = [
            (
                "image",
                AbstractData::Image(ImageCombined {
                    object: image_object,
                    metadata: ImageMetadata::new(metadata_id, 40, 2, 1, "jpg".to_owned()),
                }),
                "width",
                json!(2),
            ),
            (
                "video",
                AbstractData::Video(VideoCombined {
                    object: ObjectSchema::new(id, ObjectType::Video),
                    metadata: video_metadata,
                }),
                "duration",
                json!(2.5),
            ),
            (
                "album",
                AbstractData::Album(AlbumCombined {
                    object: ObjectSchema::new(id, ObjectType::Album),
                    metadata: AlbumMetadata {
                        id: metadata_id,
                        title: Some("Test album".to_owned()),
                        ..Default::default()
                    },
                }),
                "title",
                json!("Test album"),
            ),
        ];

        for (kind, abstract_data, field, value) in records {
            let cache_version = if kind == "image" { 3 } else { 0 };
            let response = [DataBaseTimestampReturn {
                abstract_data,
                timestamp: 123,
                token: "test-token".to_owned(),
            }];

            let body = serde_json::to_string(&response).unwrap();
            assert_eq!(body.matches(r#""id":"#).count(), 1, "{kind}: {body}");
            let payload: Value = serde_json::from_str(&body).unwrap();
            let record = &payload[0]["abstractData"];
            assert_eq!(record["id"], id.as_str());
            assert_eq!(record["type"], kind);
            assert_eq!(record["cacheVersion"], cache_version);
            assert_eq!(record[field], value);
            assert_eq!(payload[0]["timestamp"], 123);
            assert_eq!(payload[0]["token"], "test-token");
        }
    }
}
