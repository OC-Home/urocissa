use std::collections::HashMap;
use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use anyhow::{Context, Result, ensure};
use bitcode::{Decode, Encode};
use zip::ZipArchive;

use super::catalog::Area;

use super::coordinates::Coordinates;

const MAX_LAYER_BYTES: u64 = 128 * 1024 * 1024;

#[derive(Debug, Clone, Copy, Encode, Decode)]
struct Bounds {
    min_x: f64,
    min_y: f64,
    max_x: f64,
    max_y: f64,
}

impl Bounds {
    fn covers(self, point: Coordinates) -> bool {
        (self.min_x..=self.max_x).contains(&point.longitude)
            && (self.min_y..=self.max_y).contains(&point.latitude)
    }

    fn area(self) -> f64 {
        (self.max_x - self.min_x) * (self.max_y - self.min_y)
    }
}

#[derive(Debug, Encode, Decode)]
struct Boundary {
    id: String,
    name: String,
    level: u8,
    bounds: Bounds,
    rings: Vec<Vec<[f64; 2]>>,
}

impl Boundary {
    fn key(&self) -> String {
        format!("{}:{}", self.level, self.id)
    }

    fn area_ref(&self) -> Area {
        Area {
            id: self.key(),
            name: self.name.clone(),
            level: self.level,
        }
    }

    fn contains(&self, point: Coordinates) -> bool {
        self.bounds.covers(point)
            && self.rings.iter().fold(false, |inside, ring| {
                ring.windows(2).fold(inside, |inside, edge| {
                    let [[ax, ay], [bx, by]] = [edge[0], edge[1]];
                    let y = point.latitude;
                    if (ay > y) == (by > y) {
                        return inside;
                    }
                    inside ^ (point.longitude < (bx - ax) * (y - ay) / (by - ay) + ax)
                })
            })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Place {
    pub key: String,
    pub label: String,
    pub areas: Vec<Area>,
}

#[derive(Debug)]
pub struct BoundaryIndex {
    boundaries: Vec<Boundary>,
    cells: HashMap<(i32, i32), Vec<usize>>,
}

type CachedIndex = Option<(Vec<PathBuf>, Arc<BoundaryIndex>)>;
static BOUNDARIES: Mutex<CachedIndex> = Mutex::new(None);

impl BoundaryIndex {
    pub fn shared(paths: &[PathBuf]) -> Result<Arc<Self>> {
        let mut cached = BOUNDARIES
            .lock()
            .map_err(|_| anyhow::anyhow!("行政边界缓存不可用"))?;
        if let Some((previous, index)) = &*cached
            && previous == paths
        {
            return Ok(Arc::clone(index));
        }
        let index = Arc::new(Self::load(paths)?);
        *cached = Some((paths.to_vec(), Arc::clone(&index)));
        Ok(index)
    }

    fn load(paths: &[PathBuf]) -> Result<Self> {
        let mut boundaries = Vec::new();
        for path in paths {
            let bytes = fs::read(path).with_context(|| format!("无法读取 {}", path.display()))?;
            boundaries
                .extend(bitcode::decode::<Vec<Boundary>>(&bytes).context("行政边界索引损坏")?);
        }
        ensure!(!boundaries.is_empty(), "请先下载行政边界资源");
        let mut cells = HashMap::<_, Vec<_>>::new();
        for (index, boundary) in boundaries.iter().enumerate() {
            let bounds = boundary.bounds;
            for x in cell(bounds.min_x)..=cell(bounds.max_x) {
                for y in cell(bounds.min_y)..=cell(bounds.max_y) {
                    cells.entry((x, y)).or_default().push(index);
                }
            }
        }
        Ok(Self { boundaries, cells })
    }

    pub fn locate(&self, point: Coordinates) -> Option<Place> {
        let candidates = self
            .cells
            .get(&(cell(point.longitude), cell(point.latitude)))?;
        let mut matches = [None::<&Boundary>; 9];
        for index in candidates {
            let boundary = &self.boundaries[*index];
            let best = &mut matches[usize::from(boundary.level)];
            if best.is_none_or(|current| {
                boundary
                    .bounds
                    .area()
                    .total_cmp(&current.bounds.area())
                    .then_with(|| boundary.id.cmp(&current.id))
                    .is_lt()
            }) && boundary.contains(point)
            {
                *best = Some(boundary);
            }
        }
        let local = matches[8].or(matches[6])?;
        let areas = matches
            .into_iter()
            .flatten()
            .map(Boundary::area_ref)
            .collect::<Vec<_>>();
        let mut names = Vec::new();
        for area in &areas {
            if !names.contains(&area.name.as_str()) {
                names.push(area.name.as_str());
            }
        }
        Some(Place {
            key: local.key(),
            label: names.join(" · "),
            areas,
        })
    }

    pub fn outlines(
        &self,
        keys: &std::collections::HashSet<&str>,
    ) -> HashMap<String, Vec<Vec<[f64; 2]>>> {
        let mut outlines = HashMap::<String, &Boundary>::new();
        for boundary in &self.boundaries {
            let key = boundary.key();
            if keys.contains(key.as_str()) {
                let chosen = outlines.entry(key).or_insert(boundary);
                if boundary.bounds.area() > chosen.bounds.area() {
                    *chosen = boundary;
                }
            }
        }
        outlines
            .into_iter()
            .map(|(id, boundary)| {
                let rings = boundary
                    .rings
                    .iter()
                    .map(|ring| {
                        let stride = ring.len().div_ceil(350).max(1);
                        let mut outline = ring[..ring.len() - 1]
                            .iter()
                            .step_by(stride)
                            .copied()
                            .collect::<Vec<_>>();
                        outline.push(ring[0]);
                        outline
                    })
                    .filter(|ring| ring.len() >= 4)
                    .collect();
                (id, rings)
            })
            .collect()
    }
}

#[allow(clippy::cast_possible_truncation)]
fn cell(value: f64) -> i32 {
    value.floor() as i32
}

pub fn build_index(archive: &Path, output: &Path) -> Result<()> {
    let mut package = ZipArchive::new(File::open(archive)?).context("无法打开行政边界压缩包")?;
    let shapes = read_layer(&mut package, ".shp")?;
    let attributes = read_layer(&mut package, ".dbf")?;
    let (boundaries, ignored) = read_boundaries(&shapes, &attributes)?;
    ensure!(
        boundaries
            .iter()
            .any(|boundary| matches!(boundary.level, 6 | 8)),
        "资源没有可用的区县或乡镇边界（跳过 {ignored} 条无效边界）"
    );
    if ignored > 0 {
        log::warn!(
            "{} 导入 {} 条行政边界，跳过 {ignored} 条无效边界",
            archive.display(),
            boundaries.len()
        );
    }
    fs::write(output, bitcode::encode(&boundaries))?;
    File::open(output)?.sync_all()?;
    Ok(())
}

fn read_layer(archive: &mut ZipArchive<File>, extension: &str) -> Result<Vec<u8>> {
    let name = archive
        .file_names()
        .find(|name| {
            let name = name.rsplit('/').next().unwrap_or(name);
            (name.contains("_adminareas_") || name.starts_with("adminareas."))
                && name.ends_with(extension)
        })
        .context("压缩包缺少 adminareas 行政区图层")?
        .to_owned();
    let file = archive.by_name(&name)?;
    ensure!(file.size() <= MAX_LAYER_BYTES, "行政区图层超出允许大小");
    let mut bytes = Vec::new();
    file.take(MAX_LAYER_BYTES + 1).read_to_end(&mut bytes)?;
    ensure!(
        bytes.len() as u64 <= MAX_LAYER_BYTES,
        "行政区图层超出允许大小"
    );
    Ok(bytes)
}

fn bytes_at<const N: usize>(bytes: &[u8], offset: usize) -> Result<[u8; N]> {
    bytes
        .get(offset..offset + N)
        .context("行政区图层数据不完整")?
        .try_into()
        .context("行政区图层字段长度无效")
}

fn read_boundaries(shapes: &[u8], attributes: &[u8]) -> Result<(Vec<Boundary>, usize)> {
    ensure!(
        u32::from_be_bytes(bytes_at(shapes, 0)?) == 9994,
        "无效的 Shapefile 文件头"
    );
    let count = u32::from_le_bytes(bytes_at(attributes, 4)?) as usize;
    let header_length = usize::from(u16::from_le_bytes(bytes_at(attributes, 8)?));
    let row_length = usize::from(u16::from_le_bytes(bytes_at(attributes, 10)?));
    ensure!(header_length >= 33 && row_length > 1, "无效的 DBF 文件头");
    let fields = attributes
        .get(32..header_length - 1)
        .context("无效的 DBF 字段表")?;
    let mut columns = HashMap::new();
    let mut offset = 1;
    for column in fields.chunks_exact(32) {
        let name = column[..11]
            .split(|byte| *byte == 0)
            .next()
            .unwrap_or_default();
        let width = usize::from(column[16]);
        ensure!(offset + width <= row_length, "DBF 字段超出记录范围");
        columns.insert(name, offset..offset + width);
        offset += width;
    }
    let field = |name: &[u8]| columns.get(name).cloned().context("行政区属性缺少必要字段");
    let (id, name, class) = (field(b"osm_id")?, field(b"name")?, field(b"fclass")?);
    let records = attributes
        .get(header_length..)
        .context("无效的 DBF 记录区")?;
    ensure!(records.len() / row_length >= count, "DBF 缺少记录");
    let mut boundaries = Vec::new();
    let mut ignored = 0;
    let mut position = 100;
    for (index, row) in records.chunks_exact(row_length).take(count).enumerate() {
        let length = u32::from_be_bytes(bytes_at(shapes, position + 4)?) as usize * 2;
        position += 8;
        let shape = shapes
            .get(position..position + length)
            .context("Shapefile 缺少几何记录")?;
        position += length;
        if row[0] == b'*' {
            continue;
        }
        let level = match row[class.clone()].trim_ascii_end() {
            b"admin_level4" => 4,
            b"admin_level5" => 5,
            b"admin_level6" => 6,
            b"admin_level8" => 8,
            _ => continue,
        };
        let raw_id = &row[id.clone()];
        match read_boundary(raw_id, &row[name.clone()], level, shape) {
            Ok(Some(boundary)) => boundaries.push(boundary),
            Ok(None) => {}
            Err(error) => {
                ignored += 1;
                if ignored <= 10 {
                    log::warn!(
                        "跳过行政边界记录 {}（OSM {}，级别 {level}）: {error:#}",
                        index + 1,
                        String::from_utf8_lossy(raw_id).trim()
                    );
                }
            }
        }
    }
    Ok((boundaries, ignored))
}

fn read_boundary(id: &[u8], name: &[u8], level: u8, shape: &[u8]) -> Result<Option<Boundary>> {
    let id = std::str::from_utf8(id)?.trim();
    let name = std::str::from_utf8(name)?.trim();
    if id.is_empty() || name.is_empty() {
        return Ok(None);
    }
    Ok(read_polygon(shape)?.map(|(bounds, rings)| Boundary {
        id: id.to_owned(),
        name: name.to_owned(),
        level,
        bounds,
        rings,
    }))
}

type Polygon = (Bounds, Vec<Vec<[f64; 2]>>);

fn read_polygon(shape: &[u8]) -> Result<Option<Polygon>> {
    let shape_type = u32::from_le_bytes(bytes_at(shape, 0)?);
    if shape_type == 0 {
        return Ok(None);
    }
    ensure!(
        matches!(shape_type, 5 | 15 | 25),
        "行政边界包含非多边形数据"
    );
    let number = |offset| Ok::<_, anyhow::Error>(f64::from_le_bytes(bytes_at(shape, offset)?));
    let bounds = Bounds {
        min_x: number(4)?,
        min_y: number(12)?,
        max_x: number(20)?,
        max_y: number(28)?,
    };
    ensure!(
        Coordinates::new(bounds.min_y, bounds.min_x).is_some()
            && Coordinates::new(bounds.max_y, bounds.max_x).is_some()
            && bounds.min_x <= bounds.max_x
            && bounds.min_y <= bounds.max_y,
        "行政区边界坐标无效"
    );
    let parts = u32::from_le_bytes(bytes_at(shape, 36)?) as usize;
    let points = u32::from_le_bytes(bytes_at(shape, 40)?) as usize;
    ensure!(
        parts > 0 && parts <= points && 44 + parts * 4 + points * 16 <= shape.len(),
        "行政区多边形长度无效"
    );
    let point_start = 44 + parts * 4;
    let mut starts = (0..parts)
        .map(|index| Ok(u32::from_le_bytes(bytes_at(shape, 44 + index * 4)?) as usize))
        .collect::<Result<Vec<_>>>()?;
    ensure!(starts[0] == 0, "行政区多边形环起点无效");
    starts.push(points);
    let mut rings = Vec::with_capacity(parts);
    for range in starts.windows(2) {
        let [start, end] = [range[0], range[1]];
        ensure!(
            start < end && end <= points && end - start >= 3,
            "行政区多边形环长度无效"
        );
        let mut ring = (start..end)
            .map(|index| {
                let offset = point_start + index * 16;
                let point = [number(offset)?, number(offset + 8)?];
                ensure!(
                    Coordinates::new(point[1], point[0]).is_some(),
                    "行政区多边形坐标无效"
                );
                Ok(point)
            })
            .collect::<Result<Vec<_>>>()?;
        if ring.first() != ring.last() {
            ring.push(ring[0]);
        }
        ensure!(ring.len() >= 4, "行政区多边形环长度无效");
        rings.push(ring);
    }
    Ok(Some((bounds, rings)))
}

#[cfg(test)]
pub(crate) fn write_fixture_index(output: &Path) {
    let bounds = Bounds {
        min_x: 120.0,
        min_y: 30.0,
        max_x: 121.0,
        max_y: 31.0,
    };
    let boundary = Boundary {
        id: "place-1".to_owned(),
        name: "转塘街道".to_owned(),
        level: 8,
        bounds,
        rings: vec![vec![
            [120.0, 30.0],
            [120.0, 31.0],
            [121.0, 31.0],
            [121.0, 30.0],
            [120.0, 30.0],
        ]],
    };
    fs::create_dir_all(output.parent().unwrap()).unwrap();
    fs::write(output, bitcode::encode(&vec![boundary])).unwrap();
}

#[cfg(test)]
mod tests {
    use std::io::Write;

    use super::*;

    fn rectangle(min_x: f64, min_y: f64, max_x: f64, max_y: f64) -> [[f64; 2]; 5] {
        [
            [min_x, min_y],
            [min_x, max_y],
            [max_x, max_y],
            [max_x, min_y],
            [min_x, min_y],
        ]
    }

    fn shape(rings: &[&[[f64; 2]]]) -> Vec<u8> {
        let [min_x, min_y] = rings[0][0];
        let [max_x, max_y] = rings[0][2];
        let mut bytes = 5_u32.to_le_bytes().to_vec();
        for value in [min_x, min_y, max_x, max_y] {
            bytes.extend(value.to_le_bytes());
        }
        let count = u32::try_from(rings.len()).unwrap();
        bytes.extend(count.to_le_bytes());
        let ring_lengths = rings.iter().map(|ring| u32::try_from(ring.len()).unwrap());
        bytes.extend(ring_lengths.clone().sum::<u32>().to_le_bytes());
        let mut offset = 0_u32;
        for size in ring_lengths {
            bytes.extend(offset.to_le_bytes());
            offset += size;
        }
        for [x, y] in rings.iter().flat_map(|ring| ring.iter()) {
            bytes.extend(x.to_le_bytes());
            bytes.extend(y.to_le_bytes());
        }
        bytes
    }

    #[test]
    fn imports_geofabrik_layers_and_uses_county_for_holes_and_missing_townships() {
        let mut shapes = vec![0; 100];
        shapes[..4].copy_from_slice(&9994_u32.to_be_bytes());
        let county = shape(&[&rectangle(119.0, 29.0, 122.0, 32.0)]);
        let outer = rectangle(120.0, 30.0, 121.0, 31.0);
        let hole = rectangle(120.4, 30.4, 120.6, 30.6);
        let town = shape(&[&outer[..4], &hole]);
        let mut invalid_town = town.clone();
        invalid_town[40..44].copy_from_slice(&u32::MAX.to_le_bytes());
        for (i, shape) in [county, invalid_town, town].into_iter().enumerate() {
            shapes.extend(u32::try_from(i + 1).unwrap().to_be_bytes());
            shapes.extend(u32::try_from(shape.len() / 2).unwrap().to_be_bytes());
            shapes.extend(shape);
        }
        let mut dbf = vec![0; 129];
        dbf[4..8].copy_from_slice(&3_u32.to_le_bytes());
        dbf[8..10].copy_from_slice(&129_u16.to_le_bytes());
        dbf[10..12].copy_from_slice(&65_u16.to_le_bytes());
        for (index, (name, width)) in [("osm_id", 16), ("name", 32), ("fclass", 16)]
            .into_iter()
            .enumerate()
        {
            let offset = 32 + index * 32;
            dbf[offset..offset + name.len()].copy_from_slice(name.as_bytes());
            dbf[offset + 16] = width;
        }
        dbf[128] = 13;
        for (id, name, class) in [
            ("123", "西湖区", "admin_level6"),
            ("345", "异常边界", "admin_level8"),
            ("456", "转塘街道", "admin_level8"),
        ] {
            let mut row = [b' '; 65];
            row[1..1 + id.len()].copy_from_slice(id.as_bytes());
            row[17..17 + name.len()].copy_from_slice(name.as_bytes());
            row[49..49 + class.len()].copy_from_slice(class.as_bytes());
            dbf.extend(row);
        }
        let (boundaries, ignored) = read_boundaries(&shapes, &dbf).unwrap();
        assert_eq!((boundaries.len(), ignored), (2, 1));

        let temp = tempfile::tempdir().unwrap();
        let archive = temp.path().join("fixtures.zip");
        let output = temp.path().join("index.bin");
        let mut writer = zip::ZipWriter::new(File::create(&archive).unwrap());
        for (name, data) in [
            ("gis_osm_adminareas_a_free_1.shp", &shapes),
            ("gis_osm_adminareas_a_free_1.dbf", &dbf),
        ] {
            writer
                .start_file(
                    name,
                    zip::write::SimpleFileOptions::default()
                        .compression_method(zip::CompressionMethod::Deflated),
                )
                .unwrap();
            writer.write_all(data).unwrap();
        }
        writer.finish().unwrap();
        build_index(&archive, &output).unwrap();
        let index = BoundaryIndex::load(&[output]).unwrap();
        let locate = |lat, lon| index.locate(Coordinates::new(lat, lon).unwrap());
        assert_eq!(locate(30.3, 120.3).unwrap().label, "西湖区 · 转塘街道");
        assert_eq!(locate(30.5, 120.5).unwrap().label, "西湖区");
        assert_eq!(locate(31.5, 120.5).unwrap().label, "西湖区");
        assert!(locate(32.1, 120.5).is_none());
    }
}
