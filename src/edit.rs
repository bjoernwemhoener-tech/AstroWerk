use crate::{
    Raster,
    process::{Filters, interpolate},
};
use anyhow::{Result, bail, ensure};
use image::{Rgb, imageops};
use rayon::prelude::*;
use std::sync::Arc;

#[derive(Clone, PartialEq, Debug)]
pub enum Action {
    Left,
    Right,
    Horizontal,
    Vertical,
    Angle(f32),
    Crop([u32; 4]),
    Sky(Model),
}
#[derive(Clone, PartialEq, Default)]
pub struct Edit {
    pub ops: Vec<Action>,
    pub filters: Filters,
}
impl Edit {
    pub fn frame(&self, src: &Arc<Raster>, sky: bool) -> Arc<Raster> {
        let mut r = src.clone();
        for action in &self.ops {
            let (w, h) = r.dimensions();
            r = Arc::new(match action {
                Action::Left => imageops::rotate270(&*r),
                Action::Right => imageops::rotate90(&*r),
                Action::Horizontal => imageops::flip_horizontal(&*r),
                Action::Vertical => imageops::flip_vertical(&*r),
                Action::Crop([x, y, width, height]) => {
                    imageops::crop_imm(&*r, *x, *y, *width, *height).to_image()
                }
                Action::Angle(angle) => {
                    let (sn, cs) = angle.to_radians().sin_cos();
                    let cx = (w - 1) as f32 / 2.;
                    let cy = (h - 1) as f32 / 2.;
                    Raster::from_fn(w, h, |x, y| {
                        let (u, v) = (x as f32 - cx, y as f32 - cy);
                        let (a, b) = (cs * u + sn * v + cx, cs * v - sn * u + cy);
                        if a < -0.5 || b < -0.5 || a > w as f32 - 0.5 || b > h as f32 - 0.5 {
                            Rgb([0; 3])
                        } else {
                            Rgb(std::array::from_fn(|c| {
                                interpolate(&r, a, b, c).round() as u16
                            }))
                        }
                    })
                }
                Action::Sky(model) if sky => model.apply(&r),
                Action::Sky(_) => continue,
            });
        }
        r
    }
}

#[derive(Clone, PartialEq, Debug)]
pub struct Model {
    coeff: Vec<[f64; 3]>,
    pub strength: f32,
    pub count: usize,
}
type Sample = ([f64; 6], [f64; 3]);
fn basis(x: f64, y: f64) -> [f64; 6] {
    [1., x, y, x * x, x * y, y * y]
}
fn solve(samples: &[Sample], n: usize) -> Option<Vec<[f64; 3]>> {
    let mut a = [[0.; 9]; 6];
    for (p, v) in samples {
        for j in 0..n {
            for i in 0..n {
                a[j][i] += p[j] * p[i];
            }
            for c in 0..3 {
                a[j][n + c] += p[j] * v[c];
            }
        }
    }
    for j in 0..n {
        let k = (j..n).max_by(|&x, &y| a[x][j].abs().total_cmp(&a[y][j].abs()))?;
        a.swap(j, k);
        let d = a[j][j];
        if d.abs() < 1e-8 {
            return None;
        }
        for v in &mut a[j] {
            *v /= d;
        }
        let pivot = a[j];
        for (i, row) in a[..n].iter_mut().enumerate() {
            if i != j {
                let b = row[j];
                for (v, w) in row.iter_mut().zip(pivot) {
                    *v -= b * w;
                }
            }
        }
    }
    Some(
        a[..n]
            .iter()
            .map(|row| [row[n], row[n + 1], row[n + 2]])
            .collect(),
    )
}
fn error((p, v): &Sample, model: &[[f64; 3]]) -> f64 {
    (0..3)
        .map(|c| (v[c] - model.iter().zip(p).map(|(m, x)| m[c] * x).sum::<f64>()).abs())
        .fold(0., f64::max)
}
fn median(r: &Raster, x: u32, y: u32, rad: u32) -> [f64; 3] {
    std::array::from_fn(|c| {
        let mut v = Vec::new();
        for j in y.saturating_sub(rad)..=(y + rad).min(r.height() - 1) {
            for i in x.saturating_sub(rad)..=(x + rad).min(r.width() - 1) {
                v.push(r.get_pixel(i, j)[c]);
            }
        }
        v.sort_unstable();
        v[v.len() / 2] as f64
    })
}
pub fn black(r: &Raster, p: [u32; 2]) -> f32 {
    median(r, p[0], p[1], 2).into_iter().fold(0., f64::max) as f32
}
impl Model {
    pub fn fit(r: &Raster, points: Option<&[[u32; 2]]>, quadratic: bool) -> Result<Self> {
        let (w, h) = r.dimensions();
        let n = if quadratic { 6 } else { 3 };
        ensure!(w >= 3 && h >= 3, "Bild zu klein");
        let automatic = points.is_none();
        let grid: Vec<_> = (0..19)
            .flat_map(|j| (0..19).map(move |i| [(2 * i + 1) * w / 38, (2 * j + 1) * h / 38]))
            .collect();
        let rad = (w.min(h) / 30).min(6);
        let samples: Vec<_> = points
            .unwrap_or(&grid)
            .iter()
            .filter_map(|&[x, y]| {
                if x >= w || y >= h {
                    return None;
                }
                let v = median(r, x, y, rad);
                if automatic && (v == [0.; 3] || v.contains(&65535.)) {
                    return None;
                }
                let coord = |p: u32, max: u32| {
                    (p.saturating_sub(rad) + (p + rad).min(max - 1)) as f64 / (max - 1) as f64 - 1.
                };
                Some((basis(coord(x, w), coord(y, h)), v))
            })
            .collect();
        ensure!(
            samples.len() >= n,
            "Mindestens {n} Messpunkte erforderlich."
        );
        let mut keep = samples.clone();
        if automatic {
            let mut rng = 12001u64;
            let mut best = f64::INFINITY;
            for _ in 0..240 {
                let subset: Vec<_> = (0..n)
                    .map(|_| {
                        rng = rng.wrapping_mul(6364136223846793005).wrapping_add(1);
                        samples[(rng >> 32) as usize % samples.len()]
                    })
                    .collect();
                let Some(m) = solve(&subset, n) else { continue };
                let mut values: Vec<_> = samples.iter().map(|s| error(s, &m)).collect();
                values.sort_unstable_by(f64::total_cmp);
                let score = values[values.len() / 2];
                if score < best {
                    best = score;
                    keep = samples
                        .iter()
                        .copied()
                        .filter(|s| error(s, &m) <= (3. * best).max(4.))
                        .collect();
                }
            }
            ensure!(
                best.is_finite() && keep.len() >= 2 * n,
                "Zu wenig Hintergrund. Bitte Messpunkte setzen."
            );
        }
        let Some(coeff) = solve(&keep, n) else {
            bail!("Messpunkte breiter über den Himmel verteilen.")
        };
        Ok(Self {
            coeff,
            strength: 100.,
            count: keep.len(),
        })
    }
    fn apply(&self, r: &Raster) -> Raster {
        let (w, h) = r.dimensions();
        let mut result = r.clone();
        result
            .as_mut()
            .par_chunks_mut(3)
            .enumerate()
            .for_each(|(i, p)| {
                if p == [0, 0, 0] {
                    return;
                }
                let b = basis(
                    2. * (i as u32 % w) as f64 / (w - 1) as f64 - 1.,
                    2. * (i as u32 / w) as f64 / (h - 1) as f64 - 1.,
                );
                for c in 0..3 {
                    let shift = self
                        .coeff
                        .iter()
                        .zip(b)
                        .skip(1)
                        .map(|(m, v)| m[c] * v)
                        .sum::<f64>();
                    p[c] = (p[c] as f64 - shift * self.strength as f64 / 100.).round() as u16;
                }
            });
        result
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn gradient() {
        let r = Raster::from_fn(131, 101, |x, y| {
            let signal = if (x as i32 - 65).pow(2) + (y as i32 - 50).pow(2) < 729 {
                26000
            } else {
                0
            };
            Rgb([(10000 + 35 * x + 50 * y + signal) as u16; 3])
        });
        let pts = [[6, 6], [120, 7], [12, 92], [125, 94]];
        for mode in [None, Some(pts.as_slice())] {
            let m = Model::fit(&r, mode, false).unwrap();
            let clean = m.apply(&r);
            assert_eq!(clean.get_pixel(0, 0)[0], 14775);
            assert_eq!(clean.get_pixel(65, 50)[0], 40775);
        }
        assert!(Model::fit(&r, Some(&[[0, 0], [1, 1], [2, 2]]), false).is_err());
    }
    #[test]
    fn framing() {
        let r = Arc::new(Raster::from_fn(3, 2, |x, y| {
            Rgb([(x + y * 3 + 1) as u16; 3])
        }));
        let edit = Edit {
            ops: vec![
                Action::Right,
                Action::Crop([0, 1, 2, 2]),
                Action::Horizontal,
            ],
            ..Edit::default()
        };
        let out = edit.frame(&r, true);
        assert_eq!(out.pixels().map(|p| p[0]).collect::<Vec<_>>(), [2, 5, 3, 6]);
    }
}
