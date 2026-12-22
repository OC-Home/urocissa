use super::TreeSnapshot;
use crate::{
    public::constant::ROW_BATCH_NUMBER,
    public::structure::response::row::{DisplayElement, Row},
};
use anyhow::{Result, bail};

impl TreeSnapshot {
    pub fn read_row(
        &'static self,
        row_index: usize,
        timestamp: i64,
        timeline: bool,
    ) -> Result<Row> {
        let tree_snapshot = self.read_tree_snapshot(timestamp)?;

        let data_length = tree_snapshot.len();
        let chunk_count = data_length.div_ceil(ROW_BATCH_NUMBER); // Calculate total chunks

        if row_index > chunk_count {
            error!("read_rows out of bound");
            bail!("Row index out of bounds");
        }

        let number_vec = (row_index * ROW_BATCH_NUMBER)
            ..(row_index * ROW_BATCH_NUMBER + ROW_BATCH_NUMBER).min(data_length);

        let display_elements: Vec<DisplayElement> = number_vec
            .map(|index| -> Result<DisplayElement> {
                let (width, height, time) = tree_snapshot.get_layout_data(index)?;
                Ok(DisplayElement {
                    display_width: width,
                    display_height: height,
                    timestamp: timeline.then_some(time),
                })
            })
            .collect::<Result<Vec<DisplayElement>>>()?;

        // A day spanning multiple independently requested batches gets one heading.
        let previous_timestamp = if timeline && row_index > 0 && !display_elements.is_empty() {
            Some(tree_snapshot.get_layout_data(row_index * ROW_BATCH_NUMBER - 1)?.2)
        } else {
            None
        };
        Ok(Row {
            previous_timestamp,
            start: row_index * ROW_BATCH_NUMBER,
            end: row_index * ROW_BATCH_NUMBER + ROW_BATCH_NUMBER - 1,
            display_elements,
            row_index,
        })
    }
}
