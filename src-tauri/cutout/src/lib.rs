//! Finds the mouse in a photo, whatever is behind it: U2-Net-p, a small
//! network that marks the main thing in a picture (Xuebin Qin and others,
//! Apache License 2.0; data/cutout.bin, made by tools/cutout/convert.py).
//! It runs here, on this PC: no photo is sent anywhere. The window then
//! places a clean line on the edge of what it finds (ui/js/tracer.js).
//!
//! Only the few kinds of step this network has are here, so no machine
//! learning library is needed.

use std::sync::OnceLock;

/// The network takes and gives pictures this many pixels each way.
pub const SIZE: usize = 320;

static DATA: &[u8] = include_bytes!("../data/cutout.bin");

/// A stack of `c` grids of `h` by `w` numbers.
struct Grid {
    c: usize,
    h: usize,
    w: usize,
    v: Vec<f32>,
}

enum Kind {
    /// Out channels, kernel (1 or 3), dilation, where its weights and bias are.
    Conv(usize, usize, usize, usize, usize),
    Relu,
    Pool,
    Resize(usize, usize),
    Concat,
    Add,
    Sigmoid,
}

struct Step {
    kind: Kind,
    out: usize,
    from: Vec<usize>,
}

struct Net {
    steps: Vec<Step>,
    numbers: Vec<f32>,
    /// The last step that uses each grid, after which it's let go.
    last: Vec<usize>,
}

/// A 16-bit float.
fn half(b: u16) -> f32 {
    let sign = if b & 0x8000 != 0 { -1.0 } else { 1.0 };
    let (e, m) = (i32::from(b >> 10 & 31), f32::from(b & 1023));
    sign * if e == 0 {
        m * 2f32.powi(-24)
    } else {
        (1.0 + m / 1024.0) * 2f32.powi(e - 15)
    }
}

fn read(data: &[u8]) -> Option<Net> {
    let mut at = 8;
    if data.get(..8)? != b"FTICUT1\0" {
        return None;
    }
    let mut take = |n: usize| -> Option<usize> {
        let b = data.get(at..at + n)?;
        at += n;
        Some(b.iter().rev().fold(0, |v, x| v << 8 | usize::from(*x)))
    };
    let count = take(4)?;
    let mut steps = Vec::with_capacity(count);
    let mut last = vec![0; count + 1];
    for i in 0..count {
        let kind = take(1)?;
        let out = take(2)?;
        let n = take(1)?;
        let from = (0..n).map(|_| take(2)).collect::<Option<Vec<_>>>()?;
        for f in &from {
            *last.get_mut(*f)? = i;
        }
        let kind = match kind {
            0 => Kind::Conv(take(2)?, take(1)?, take(1)?, take(4)?, take(4)?),
            1 => Kind::Relu,
            2 => Kind::Pool,
            3 => Kind::Resize(take(2)?, take(2)?),
            4 => Kind::Concat,
            5 => Kind::Add,
            6 => Kind::Sigmoid,
            _ => return None,
        };
        steps.push(Step { kind, out, from });
    }
    let n = take(4)?;
    let numbers = (0..n)
        .map(|_| take(2).map(|b| half(b as u16)))
        .collect::<Option<Vec<_>>>()?;
    Some(Net {
        steps,
        numbers,
        last,
    })
}

/// One output channel of a convolution.
#[inline(always)]
fn channel(a: &Grid, k: usize, d: usize, weights: &[f32], bias: f32, out: &mut [f32]) {
    let (h, w) = (a.h, a.w);
    // Room either side for the parts of the kernel past the edge.
    let mut row = vec![0f32; w + 2 * d];
    for y in 0..h {
        let o = &mut out[y * w..(y + 1) * w];
        o.fill(bias);
        for c in 0..a.c {
            let grid = &a.v[c * h * w..(c + 1) * h * w];
            if k == 1 {
                let f = weights[c];
                for (o, v) in o.iter_mut().zip(&grid[y * w..(y + 1) * w]) {
                    *o += f * v;
                }
                continue;
            }
            for ky in 0..3 {
                let yy = y + ky * d;
                if yy < d || yy - d >= h {
                    continue;
                }
                let f = &weights[(c * 3 + ky) * 3..][..3];
                row[d..d + w].copy_from_slice(&grid[(yy - d) * w..(yy - d + 1) * w]);
                let (l, m, r) = (&row[..w], &row[d..d + w], &row[2 * d..2 * d + w]);
                for x in 0..w {
                    o[x] += f[0] * l[x] + f[1] * m[x] + f[2] * r[x];
                }
            }
        }
    }
}

/// The same, built for processors with AVX2 (nearly all since 2015): about
/// twice as fast.
#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2,fma")]
unsafe fn channel_avx2(a: &Grid, k: usize, d: usize, weights: &[f32], bias: f32, out: &mut [f32]) {
    channel(a, k, d, weights, bias, out);
}

fn conv(net: &Net, a: &Grid, (oc, k, d, wat, bat): (usize, usize, usize, usize, usize)) -> Grid {
    let size = a.h * a.w;
    let mut v = vec![0f32; oc * size];
    let per = a.c * k * k;
    // Shared between the processor's cores, leaving one for everything else.
    let threads = std::thread::available_parallelism()
        .map_or(1, |n| n.get().saturating_sub(1))
        .clamp(1, 8);
    #[cfg(target_arch = "x86_64")]
    let fast = is_x86_feature_detected!("avx2") && is_x86_feature_detected!("fma");
    std::thread::scope(|s| {
        let some = oc.div_ceil(threads);
        for (i, part) in v.chunks_mut(some * size).enumerate() {
            s.spawn(move || {
                for (j, out) in part.chunks_mut(size).enumerate() {
                    let o = i * some + j;
                    let weights = &net.numbers[wat + o * per..wat + (o + 1) * per];
                    let bias = net.numbers[bat + o];
                    #[cfg(target_arch = "x86_64")]
                    if fast {
                        // SAFETY: only where the processor has both.
                        unsafe { channel_avx2(a, k, d, weights, bias, out) };
                        continue;
                    }
                    channel(a, k, d, weights, bias, out);
                }
            });
        }
    });
    Grid {
        c: oc,
        h: a.h,
        w: a.w,
        v,
    }
}

/// The largest of each 2 by 2 (an odd last row or column on its own).
fn pool(a: &Grid) -> Grid {
    let (h, w) = (a.h.div_ceil(2), a.w.div_ceil(2));
    let mut v = Vec::with_capacity(a.c * h * w);
    for c in 0..a.c {
        let g = &a.v[c * a.h * a.w..];
        for y in 0..h {
            for x in 0..w {
                let (y1, x1) = ((2 * y + 1).min(a.h - 1), (2 * x + 1).min(a.w - 1));
                v.push(
                    g[2 * y * a.w + 2 * x]
                        .max(g[2 * y * a.w + x1])
                        .max(g[y1 * a.w + 2 * x])
                        .max(g[y1 * a.w + x1]),
                );
            }
        }
    }
    Grid { c: a.c, h, w, v }
}

/// Where each of `to` places falls among `from`: the two nearest and how far
/// it is from the first to the second.
fn places(from: usize, to: usize) -> Vec<(usize, usize, f32)> {
    (0..to)
        .map(|i| {
            // As PyTorch does it: a single one takes the first.
            let p = if to > 1 {
                (i as f32 + 0.5) * from as f32 / to as f32 - 0.5
            } else {
                0.0
            };
            let p = p.clamp(0.0, (from - 1) as f32);
            let a = p.floor() as usize;
            (a, (a + 1).min(from - 1), p - a as f32)
        })
        .collect()
}

fn resize(a: &Grid, h: usize, w: usize) -> Grid {
    let (ys, xs) = (places(a.h, h), places(a.w, w));
    let mut v = Vec::with_capacity(a.c * h * w);
    for c in 0..a.c {
        let g = &a.v[c * a.h * a.w..(c + 1) * a.h * a.w];
        for &(y0, y1, fy) in &ys {
            for &(x0, x1, fx) in &xs {
                let top = g[y0 * a.w + x0] * (1.0 - fx) + g[y0 * a.w + x1] * fx;
                let low = g[y1 * a.w + x0] * (1.0 - fx) + g[y1 * a.w + x1] * fx;
                v.push(top * (1.0 - fy) + low * fy);
            }
        }
    }
    Grid { c: a.c, h, w, v }
}

fn run(net: &Net, picture: Grid) -> Option<Grid> {
    let mut grids: Vec<Option<Grid>> = vec![Some(picture)];
    for (i, s) in net.steps.iter().enumerate() {
        let a = grids.get(*s.from.first()?)?.as_ref()?;
        let map = |f: fn(f32) -> f32| Grid {
            c: a.c,
            h: a.h,
            w: a.w,
            v: a.v.iter().map(|x| f(*x)).collect(),
        };
        let made = match s.kind {
            Kind::Conv(oc, k, d, w, b) => conv(net, a, (oc, k, d, w, b)),
            Kind::Relu => map(|x| x.max(0.0)),
            Kind::Sigmoid => map(|x| 1.0 / (1.0 + (-x).exp())),
            Kind::Pool => pool(a),
            Kind::Resize(h, w) => resize(a, h, w),
            Kind::Concat => {
                let mut v = Vec::new();
                let mut c = 0;
                for f in &s.from {
                    let g = grids.get(*f)?.as_ref()?;
                    v.extend_from_slice(&g.v);
                    c += g.c;
                }
                Grid {
                    c,
                    h: a.h,
                    w: a.w,
                    v,
                }
            }
            Kind::Add => {
                let b = grids.get(*s.from.get(1)?)?.as_ref()?;
                Grid {
                    c: a.c,
                    h: a.h,
                    w: a.w,
                    v: a.v.iter().zip(&b.v).map(|(x, y)| x + y).collect(),
                }
            }
        };
        debug_assert_eq!(s.out, grids.len());
        grids.push(Some(made));
        for f in &s.from {
            if net.last[*f] <= i {
                grids[*f] = None;
            }
        }
    }
    grids.pop()?
}

/// How sure it is that each pixel is part of the main thing in the photo,
/// 0–255. `rgb`: the photo squeezed to SIZE by SIZE, three bytes a pixel.
pub fn find(rgb: &[u8]) -> Result<Vec<u8>, String> {
    if rgb.len() != SIZE * SIZE * 3 {
        return Err("Not a picture of the right size.".into());
    }
    static NET: OnceLock<Option<Net>> = OnceLock::new();
    let net = NET
        .get_or_init(|| read(DATA))
        .as_ref()
        .ok_or("The outline finder's data can't be read.")?;
    // As it was trained: against the brightest value, then each colour's
    // usual mean and spread.
    let most = f32::from(rgb.iter().copied().max().unwrap_or(0).max(1));
    let mut v = Vec::with_capacity(rgb.len());
    for (c, (mean, spread)) in [(0.485, 0.229), (0.456, 0.224), (0.406, 0.225)]
        .into_iter()
        .enumerate()
    {
        v.extend(
            rgb.chunks_exact(3)
                .map(|p| (f32::from(p[c]) / most - mean) / spread),
        );
    }
    let out = run(
        net,
        Grid {
            c: 3,
            h: SIZE,
            w: SIZE,
            v,
        },
    )
    .ok_or("The outline finder's data can't be read.")?;
    let (lo, hi) = out
        .v
        .iter()
        .fold((f32::MAX, f32::MIN), |(l, h), x| (l.min(*x), h.max(*x)));
    let span = (hi - lo).max(1e-6);
    Ok(out
        .v
        .iter()
        .map(|x| ((x - lo) / span * 255.0).round() as u8)
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn half_floats() {
        for (b, v) in [
            (0x0000, 0.0),
            (0x3c00, 1.0),
            (0xc000, -2.0),
            (0x3555, 0.333_251_95),
            (0x0001, 5.960_464_5e-8),
        ] {
            assert_eq!(half(b), v);
        }
    }

    #[test]
    fn finds_a_dark_shape_on_a_light_background() {
        // A dark oval, 90 by 150, in the middle.
        let inside = |x: usize, y: usize, grow: f32| {
            let (dx, dy) = (x as f32 - 160.0, y as f32 - 160.0);
            (dx / (45.0 * grow)).powi(2) + (dy / (75.0 * grow)).powi(2) < 1.0
        };
        let mut rgb = Vec::new();
        for y in 0..SIZE {
            for x in 0..SIZE {
                rgb.extend([if inside(x, y, 1.0) { 40u8 } else { 245 }; 3]);
            }
        }
        let m = find(&rgb).unwrap();
        for y in (0..SIZE).step_by(5) {
            for x in (0..SIZE).step_by(5) {
                if inside(x, y, 0.85) {
                    assert!(m[y * SIZE + x] > 128, "{x},{y} is the shape");
                } else if !inside(x, y, 1.15) {
                    assert!(m[y * SIZE + x] < 128, "{x},{y} is background");
                }
            }
        }
        assert!(find(&rgb[3..]).is_err());
    }
}
