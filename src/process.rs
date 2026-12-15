use crate::Raster;
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
pub type Curve = Vec<[f32; 2]>;
pub fn linear() -> Curve {
    vec![[0., 0.], [1., 1.]]
}
#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Filters {
    pub bands: [f32; 6],
    pub threshold: f32,
    pub iterations: usize,
    pub sigma: f32,
    pub blend: f32,
    pub black: f32,
    pub white: f32,
    pub gamma: f32,
    pub exposure: f32,
    pub contrast: f32,
    pub stretch: f32,
    pub saturation: f32,
    pub warmth: f32,
    pub rgb: [f32; 3],
    pub shift: [f32; 4],
    pub hdr: f32,
    pub radius: usize,
    pub pivot: f32,
    pub curves: [Curve; 4],
}
impl Default for Filters {
    fn default() -> Self {
        Self {
            bands: [0.; 6],
            threshold: 0.,
            iterations: 0,
            sigma: 1.3,
            blend: 80.,
            black: 0.,
            white: 65535.,
            gamma: 1.,
            exposure: 0.,
            contrast: 0.,
            stretch: 0.,
            saturation: 100.,
            warmth: 0.,
            rgb: [100.; 3],
            shift: [0.; 4],
            hdr: 0.,
            radius: 32,
            pivot: 40.,
            curves: std::array::from_fn(|_| linear()),
        }
    }
}
impl Filters {
    pub fn valid(&self) -> bool {
        self.iterations <= 30
            && (0.4..=4.).contains(&self.sigma)
            && (1..=256).contains(&self.radius)
            && self.black >= 0.
            && self.white <= 65535.
            && self.white > self.black
            && self.gamma > 0.
            && self.curves.iter().all(|c| {
                (2..=32).contains(&c.len())
                    && c[0][0] == 0.
                    && c.last().unwrap()[0] == 1.
                    && c.windows(2).all(|p| p[1][0] > p[0][0])
                    && c.iter().all(|p| (0.0..=1.).contains(&p[1]))
            })
    }
    pub fn planet() -> Self {
        Self {
            bands: [20., 55., 42., 18., 5., 0.],
            threshold: 0.25,
            iterations: 4,
            sigma: 1.15,
            blend: 65.,
            saturation: 114.,
            contrast: 6.,
            ..Self::default()
        }
    }
    pub fn moon() -> Self {
        Self {
            bands: [30., 65., 58., 25., 12., 4.],
            threshold: 0.4,
            iterations: 3,
            sigma: 1.,
            blend: 50.,
            saturation: 0.,
            contrast: 10.,
            ..Self::default()
        }
    }
}
pub fn sample(v: f32) -> u16 {
    (v * 65535.).round() as u16
}
pub fn curve_values(points: &Curve, last: usize) -> Vec<f32> {
    let d: Vec<_> = points
        .windows(2)
        .map(|p| (p[1][1] - p[0][1]) / (p[1][0] - p[0][0]))
        .collect();
    let mut m = vec![d[0]];
    for p in d.windows(2) {
        let (a, b) = (p[0], p[1]);
        m.push(if a * b <= 0. {
            0.
        } else {
            2. * a * b / (a + b)
        });
    }
    m.push(*d.last().unwrap());
    let mut j = 0;
    (0..=last)
        .map(|i| {
            let x = i as f32 / last as f32;
            while j + 2 < points.len() && x > points[j + 1][0] {
                j += 1
            }
            let (a, b) = (points[j], points[j + 1]);
            let h = b[0] - a[0];
            let t = (x - a[0]) / h;
            let u = 1. - t;
            (a[1] + (b[1] - a[1]) * t * t * (3. - 2. * t) + t * u * h * (u * m[j] - t * m[j + 1]))
                .clamp(0., 1.)
        })
        .collect()
}

// Separable kernels with edge replication. The stride dilates wavelet kernels.
fn blur(src: &[f32], w: usize, k: &[f32], stride: usize) -> Vec<f32> {
    let h = src.len() / w;
    let r = k.len() / 2 * stride;
    let mut tmp = vec![0.; src.len()];
    let mut out = vec![0.; src.len()];
    tmp.par_chunks_mut(w).enumerate().for_each(|(y, row)| {
        let line = &src[y * w..(y + 1) * w];
        for (x, v) in row.iter_mut().enumerate() {
            for (i, &weight) in k.iter().enumerate() {
                *v += line[(x + i * stride).saturating_sub(r).min(w - 1)] * weight;
            }
        }
    });
    out.par_chunks_mut(w).enumerate().for_each(|(y, row)| {
        for (i, &weight) in k.iter().enumerate() {
            let offset = (y + i * stride).saturating_sub(r).min(h - 1) * w;
            for (a, b) in row.iter_mut().zip(&tmp[offset..offset + w]) {
                *a += b * weight;
            }
        }
    });
    out
}
fn lum(p: &[f32]) -> f32 {
    p[0] * 0.2126 + p[1] * 0.7152 + p[2] * 0.0722
}
fn sharpen(data: &mut [[f32; 3]], w: usize, f: &Filters) {
    let last = f.bands.iter().rposition(|v| *v != 0.);
    if last.is_none() && f.iterations == 0 {
        return;
    }
    let original: Vec<_> = data.par_iter().map(|p| lum(p)).collect();
    let mut base = original.clone();
    if f.iterations > 0 && f.blend != 0. {
        let r = (3. * f.sigma).ceil() as i32;
        let mut kernel: Vec<_> = (-r..=r)
            .map(|i| (-0.5 * (i as f32 / f.sigma).powi(2)).exp())
            .collect();
        let sum = kernel.iter().sum::<f32>();
        kernel.iter_mut().for_each(|v| *v /= sum);
        for _ in 0..f.iterations {
            let mut ratio = blur(&base, w, &kernel, 1);
            for (v, a) in ratio.iter_mut().zip(&original) {
                *v = a / v.max(1e-6);
            }
            let corr = blur(&ratio, w, &kernel, 1);
            for (v, b) in base.iter_mut().zip(corr) {
                *v = (*v * b).min(8.);
            }
        }
        for (v, a) in base.iter_mut().zip(&original) {
            *v = a + (*v - a) * f.blend / 100.;
        }
    }
    for (i, p) in data.iter_mut().enumerate() {
        for v in p {
            *v += base[i] - original[i];
        }
    }
    drop(original);
    if let Some(last) = last {
        for j in 0..=last {
            let stride = 1 << j;
            let smooth = blur(&base, w, &[0.0625, 0.25, 0.375, 0.25, 0.0625], stride);
            let gain = f.bands[j] / 100.;
            if gain != 0. {
                let t = if gain < 0. {
                    0.
                } else {
                    f.threshold / (100. * (stride as f32).sqrt())
                };
                data.par_iter_mut().enumerate().for_each(|(i, p)| {
                    let d = base[i] - smooth[i];
                    let delta = gain * (d.abs() - t).max(0.).copysign(d);
                    for v in p {
                        *v += delta;
                    }
                });
            }
            base = smooth;
        }
    }
}

fn mean(src: &[f32], w: usize, r: usize) -> Vec<f32> {
    let h = src.len() / w;
    let mut tmp = vec![0.; src.len()];
    let mut out = tmp.clone();
    tmp.par_chunks_mut(w)
        .zip(src.par_chunks(w))
        .for_each(|(row, line)| {
            let mut sum: f64 = line.iter().take(r).map(|v| *v as f64).sum();
            for x in 0..w {
                if x + r < w {
                    sum += line[x + r] as f64
                }
                if x > r {
                    sum -= line[x - r - 1] as f64
                }
                row[x] = (sum / ((x + r + 1).min(w) - x.saturating_sub(r)) as f64) as f32;
            }
        });
    let mut sums = vec![0f64; w];
    for y in 0..h.min(r) {
        for x in 0..w {
            sums[x] += tmp[y * w + x] as f64;
        }
    }
    for y in 0..h {
        let n = ((y + r + 1).min(h) - y.saturating_sub(r)) as f64;
        for x in 0..w {
            if y + r < h {
                sums[x] += tmp[(y + r) * w + x] as f64;
            }
            if y > r {
                sums[x] -= tmp[(y - r - 1) * w + x] as f64;
            }
            out[y * w + x] = (sums[x] / n) as f32;
        }
    }
    out
}
fn hdr(data: &mut [[f32; 3]], w: usize, f: &Filters) {
    let light: Vec<_> = data
        .par_iter()
        .map(|p| (p[0].max(p[1]).max(p[2]) + 0.01).log2())
        .collect();
    let mut offset = mean(&light, w, f.radius);
    let mut slope = mean(
        &light.iter().map(|x| x * x).collect::<Vec<_>>(),
        w,
        f.radius,
    );
    for (a, b) in slope.iter_mut().zip(&mut offset) {
        let variance = (*a - *b * *b).max(0.);
        *a = variance / (variance + 0.12);
        *b *= 1. - *a;
    }
    slope = mean(&slope, w, f.radius);
    offset = mean(&offset, w, f.radius);
    let target = (f.pivot / 100. + 0.01).log2();
    data.par_iter_mut().enumerate().for_each(|(i, p)| {
        let shift = (target - offset[i] - slope[i] * light[i]).clamp(-12., 2.5);
        let gain = (shift * f.hdr * 0.008).exp2();
        for v in p {
            *v *= gain;
        }
    });
}

pub fn interpolate(r: &Raster, x: f32, y: f32, c: usize) -> f32 {
    let x = x.clamp(0., (r.width() - 1) as f32);
    let y = y.clamp(0., (r.height() - 1) as f32);
    let a = x.floor() as u32;
    let b = y.floor() as u32;
    let line = |j| {
        r.get_pixel(a, j)[c] as f32 * (1. - x.fract())
            + r.get_pixel((a + 1).min(r.width() - 1), j)[c] as f32 * x.fract()
    };
    line(b) * (1. - y.fract()) + line((b + 1).min(r.height() - 1)) * y.fract()
}
pub fn render(r: &Raster, f: &Filters) -> Raster {
    if *f == Filters::default() {
        return r.clone();
    }
    let w = r.width() as usize;
    let mut data: Vec<[f32; 3]> = r
        .as_raw()
        .par_chunks(3)
        .enumerate()
        .map(|(i, p)| {
            let mut pix = [p[0] as f32, p[1] as f32, p[2] as f32];
            for c in [0, 2] {
                if f.shift[c] != 0. || f.shift[c + 1] != 0. {
                    pix[c] = interpolate(
                        r,
                        (i % w) as f32 - f.shift[c],
                        (i / w) as f32 - f.shift[c + 1],
                        c,
                    );
                }
            }
            pix.map(|v| v / 65535.)
        })
        .collect();
    sharpen(&mut data, w, f);
    let mut factors = f.rgb.map(|v| v / 100. * f.exposure.exp2());
    factors[0] *= 1. + f.warmth / 200.;
    factors[2] *= 1. - f.warmth / 200.;
    data.par_iter_mut().for_each(|p| {
        for c in 0..3 {
            p[c] = ((p[c] * factors[c] * 65535. - f.black) / (f.white - f.black).max(1.)).max(0.);
        }
    });
    if f.hdr > 0. {
        hdr(&mut data, w, f);
    }
    let tables: Vec<_> = f
        .curves
        .iter()
        .map(|curve| {
            if curve == &linear() {
                None
            } else {
                Some(
                    curve_values(curve, 65535)
                        .into_iter()
                        .map(sample)
                        .collect::<Vec<_>>(),
                )
            }
        })
        .collect();
    let mut out = Raster::new(r.width(), r.height());
    let div = f.stretch.asinh();
    out.as_mut()
        .par_chunks_mut(3)
        .zip(data.par_iter_mut())
        .for_each(|(dest, p)| {
            for a in p.iter_mut() {
                if f.stretch > 0. {
                    *a = (*a * f.stretch).asinh() / div;
                }
                if f.gamma != 1. {
                    *a = a.powf(1. / f.gamma);
                }
                if f.contrast != 0. {
                    *a = (*a - 0.5) * (1. + f.contrast / 100.) + 0.5;
                }
            }
            let y = lum(p);
            for c in 0..3 {
                let mut v = sample(y + (p[c] - y) * f.saturation / 100.);
                for table in [&tables[0], &tables[c + 1]].into_iter().flatten() {
                    v = table[v as usize];
                }
                dest[c] = v;
            }
        });
    out
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn detail_and_tone() {
        let mut test = Raster::from_pixel(31, 31, image::Rgb([23125; 3]));
        test.put_pixel(15, 15, image::Rgb([33000; 3]));
        let p = Filters {
            iterations: 5,
            ..Default::default()
        };
        let result = render(&test, &p);
        assert!(result.get_pixel(15, 15)[0] > 33000);
        let mut wave = Filters::default();
        wave.bands[0] = 100.;
        assert!(render(&test, &wave).get_pixel(15, 15)[0] > 33000);
        assert_eq!(render(&test, &Filters::default()), test);
        let levels = Filters {
            black: 23125.,
            ..Default::default()
        };
        assert_eq!(render(&test, &levels).get_pixel(0, 0)[0], 0);
    }
    #[test]
    fn local_tone() {
        let vals = [0, 1024, 12000, 30000, 55000, 65535];
        let r = Raster::from_fn(6, 1, |x, _| image::Rgb([vals[x as usize]; 3]));
        let out = render(
            &r,
            &Filters {
                hdr: 65.,
                radius: 256,
                ..Default::default()
            },
        );
        assert_eq!(out.get_pixel(0, 0)[0], 0);
        assert!(out.get_pixel(1, 0)[0] > 1024);
        assert!(out.get_pixel(4, 0)[0] < 55000);
    }
    #[test]
    fn channel_curve() {
        let mut s = Filters::default();
        s.curves[1] = vec![[0., 0.], [0.5, 0.8], [1., 1.]];
        let r = Raster::from_pixel(1, 1, image::Rgb([32768; 3]));
        let p = render(&r, &s);
        assert!(p.get_pixel(0, 0)[0] > 51000);
        assert_eq!(&p.get_pixel(0, 0).0[1..], &[32768, 32768]);
    }
}
