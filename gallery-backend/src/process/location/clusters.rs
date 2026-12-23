use std::collections::{BTreeMap, HashMap};

use crate::public::db::tree::state::SlotRef;

use super::{boundaries::Place, coordinates::Coordinates};

#[derive(Debug)]
pub struct LocatedMedia {
    pub slot: SlotRef,
    pub object_id: arrayvec::ArrayString<64>,
    pub place: Place,
    pub coordinates: Coordinates,
}

#[derive(Debug)]
pub struct LocationCluster {
    pub label: String,
    pub center: Coordinates,
    pub targets: Vec<SlotRef>,
}

#[derive(Default, Debug)]
pub struct LocationResults {
    pub clusters: Vec<LocationCluster>,
    pub no_coordinates: usize,
    pub unmatched: usize,
}

pub fn cluster_locations(media: &[LocatedMedia], radius_meters: u32) -> Vec<LocationCluster> {
    let mut places = BTreeMap::<_, Vec<_>>::new();
    for item in media {
        places.entry(item.place.key.clone()).or_default().push(item);
    }
    let mut clusters = Vec::new();
    for items in places.into_values() {
        let mut buckets = BTreeMap::<usize, Vec<&LocatedMedia>>::new();
        if radius_meters == 0 {
            buckets.insert(0, items);
        } else {
            let points = items
                .iter()
                .map(|item| item.coordinates.cartesian())
                .collect::<Vec<_>>();
            let mut parents = cluster_points(&points, radius_meters);
            for (index, item) in items.iter().enumerate() {
                buckets
                    .entry(root(&mut parents, index))
                    .or_default()
                    .push(item);
            }
        }
        let split = buckets.len() > 1;
        for (index, group) in buckets.into_values().enumerate() {
            let names = &group[0].place.label;
            let label = if split {
                format!("{names} · 拍摄点 {}", index + 1)
            } else {
                names.clone()
            };
            clusters.push(LocationCluster {
                center: center(&group),
                label,
                targets: group.iter().map(|item| item.slot).collect(),
            });
        }
    }
    clusters.sort_by(|a, b| {
        b.targets
            .len()
            .cmp(&a.targets.len())
            .then_with(|| a.label.cmp(&b.label))
    });
    clusters
}

#[allow(clippy::cast_possible_truncation)]
fn cluster_points(points: &[[f64; 3]], radius_meters: u32) -> Vec<usize> {
    let threshold = 2.0 * (f64::from(radius_meters) / (2.0 * 6_371_008.8)).sin();
    let width = threshold / 3.0_f64.sqrt();
    let reach = 2;
    let mut parents = (0..points.len()).collect::<Vec<_>>();
    let mut cells: HashMap<[i32; 3], Vec<usize>> = HashMap::new();
    for (index, point) in points.iter().enumerate() {
        let [x, y, z] = point.map(|value| (value / width).floor() as i32);
        for cx in x - reach..=x + reach {
            for cy in y - reach..=y + reach {
                for cz in z - reach..=z + reach {
                    let Some(neighbors) = cells.get(&[cx, cy, cz]) else {
                        continue;
                    };
                    // A cell's diagonal is the radius. All previous members of each
                    // cell are already connected, so one matching edge is sufficient.
                    if let Some(neighbor) = neighbors.iter().copied().find(|&other| {
                        [cx, cy, cz] == [x, y, z]
                            || distance_squared(*point, points[other]) <= threshold.powi(2)
                    }) {
                        let left = root(&mut parents, index);
                        let right = root(&mut parents, neighbor);
                        parents[left.max(right)] = left.min(right);
                    }
                }
            }
        }
        let members = cells.entry([x, y, z]).or_default();
        if !members.iter().any(|other| points[*other] == *point) {
            members.push(index);
        }
    }
    parents
}

fn root(parents: &mut [usize], mut node: usize) -> usize {
    while parents[node] != node {
        parents[node] = parents[parents[node]];
        node = parents[node];
    }
    node
}

fn distance_squared(point: [f64; 3], other: [f64; 3]) -> f64 {
    point
        .into_iter()
        .zip(other)
        .map(|(a, b)| (a - b).powi(2))
        .sum()
}

fn center(group: &[&LocatedMedia]) -> Coordinates {
    let [x, y, z] = group.iter().fold([0.0; 3], |[x, y, z], item| {
        let [dx, dy, dz] = item.coordinates.cartesian();
        [x + dx, y + dy, z + dz]
    });
    Coordinates {
        latitude: z.atan2(x.hypot(y)).to_degrees(),
        longitude: y.atan2(x).to_degrees(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn distance_connects_a_chain_and_preserves_separate_groups() {
        let points = [120.0, 120.001, 120.002, 120.01]
            .map(|longitude| Coordinates::new(30.0, longitude).unwrap().cartesian());
        let mut parents = cluster_points(&points, 120);
        assert_eq!(
            (0..4)
                .map(|index| root(&mut parents, index))
                .collect::<Vec<_>>(),
            [0, 0, 0, 3]
        );
    }
}
