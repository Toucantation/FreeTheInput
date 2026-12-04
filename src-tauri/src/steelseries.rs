//! SteelSeries mice: a profile's DPI stages and polling rate, sent when the
//! profile is applied (so each game gets its DPI), from rivalcfg's
//! descriptions of 76 models (`data/steelseries.txt`, made by
//! `data/make_steelseries.py`; rivalcfg is WTFPL). Settings are only sent,
//! never saved to the mouse's memory, so the mouse is back to its own when
//! it's plugged in again.

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

use hidapi::HidApi;

const DATA: &str = include_str!("../data/steelseries.txt");
pub const VENDOR_ID: u16 = 0x1038;

#[derive(Debug, Clone, Default)]
pub struct Model {
    pub name: String,
    pub vendor_id: u16,
    pub product_id: u16,
    /// The USB interface that takes commands.
    pub interface: i32,
    pub dpi: Vec<DpiCommand>,
    pub polling: Option<Polling>,
}

/// How DPI presets are sent.
#[derive(Debug, Clone, Default)]
pub struct DpiCommand {
    pub report: String,
    pub command: Vec<u8>,
    pub suffix: Vec<u8>,
    pub packet_length: usize,
    /// "single" (one preset per command), "multi" (all presets in one),
    /// "xyxy" / "xxyy" (all presets, X and Y DPI each).
    pub kind: String,
    /// For "single": which preset this command sets.
    pub preset: usize,
    /// Bytes per DPI value (little endian).
    pub length: usize,
    pub first_preset: u8,
    pub max_presets: usize,
    /// The preset count is sent as bits (3 presets: 0b111).
    pub count_flag: bool,
    /// DPI → the value the mouse takes for it.
    pub table: Vec<(u32, u32)>,
}

#[derive(Debug, Clone, Default)]
pub struct Polling {
    pub report: String,
    pub command: Vec<u8>,
    pub suffix: Vec<u8>,
    pub packet_length: usize,
    /// Hz → the value the mouse takes for it.
    pub choices: Vec<(u32, u8)>,
}

fn models() -> &'static HashMap<u16, Model> {
    static M: OnceLock<HashMap<u16, Model>> = OnceLock::new();
    M.get_or_init(|| parse(DATA))
}

fn hex_bytes(s: &str) -> Vec<u8> {
    s.split_whitespace()
        .filter_map(|b| u8::from_str_radix(b, 16).ok())
        .collect()
}

fn pairs(s: &str) -> Vec<(u32, u32)> {
    s.split(',')
        .filter_map(|p| {
            let (a, b) = p.split_once(':')?;
            Some((a.trim().parse().ok()?, b.trim().parse().ok()?))
        })
        .collect()
}

/// Reads the lines (format in make_steelseries.py): "M" starts a mouse, its
/// "D" (DPI) and "P" (polling rate) lines follow.
fn parse(text: &str) -> HashMap<u16, Model> {
    let mut out: HashMap<u16, Model> = HashMap::new();
    let mut current: Option<Model> = None;
    let finish = |m: Option<Model>, out: &mut HashMap<u16, Model>| {
        if let Some(m) = m {
            out.entry(m.product_id).or_insert(m);
        }
    };
    for line in text.lines() {
        let f: Vec<&str> = line.split('\t').collect();
        match f.first().copied() {
            Some("M") if f.len() >= 4 => {
                finish(current.take(), &mut out);
                current = u16::from_str_radix(f[1], 16).ok().map(|pid| Model {
                    name: f[3].to_string(),
                    vendor_id: VENDOR_ID,
                    product_id: pid,
                    interface: f[2].parse().unwrap_or(0),
                    dpi: Vec::new(),
                    polling: None,
                });
            }
            Some("D") if f.len() >= 12 => {
                if let Some(m) = current.as_mut() {
                    m.dpi.push(DpiCommand {
                        report: f[1].to_string(),
                        command: hex_bytes(f[2]),
                        suffix: hex_bytes(f[3]),
                        packet_length: f[4].parse().unwrap_or(0),
                        kind: f[5].to_string(),
                        preset: f[6].parse().unwrap_or(0),
                        length: f[7].parse().unwrap_or(1),
                        first_preset: f[8].parse().unwrap_or(0),
                        max_presets: f[9].parse().unwrap_or(1),
                        count_flag: f[10] == "1",
                        table: pairs(f[11]),
                    });
                }
            }
            Some("P") if f.len() >= 6 => {
                if let Some(m) = current.as_mut() {
                    m.polling = Some(Polling {
                        report: f[1].to_string(),
                        command: hex_bytes(f[2]),
                        suffix: hex_bytes(f[3]),
                        packet_length: f[4].parse().unwrap_or(0),
                        choices: pairs(f[5])
                            .into_iter()
                            .filter_map(|(hz, v)| Some((hz, u8::try_from(v).ok()?)))
                            .collect(),
                    });
                }
            }
            _ => {}
        }
    }
    finish(current.take(), &mut out);
    out
}

/// The SteelSeries mouse FreeTheInput can set, if this is one.
pub fn model(vendor_id: u16, product_id: u16) -> Option<&'static Model> {
    if vendor_id != VENDOR_ID {
        return None;
    }
    models().get(&product_id)
}

impl Model {
    /// The DPI range it takes: (lowest, highest, step).
    pub fn dpi_range(&self) -> Option<(u32, u32, u32)> {
        let t = &self.dpi.first()?.table;
        let lo = t.first()?.0;
        let hi = t.last()?.0;
        let step = t.get(1).map(|(d, _)| d - lo).unwrap_or(1).max(1);
        Some((lo, hi, step))
    }
}

/// The table value for the DPI nearest to `dpi`.
fn encode(table: &[(u32, u32)], dpi: u32) -> u32 {
    table
        .iter()
        .min_by_key(|(d, _)| d.abs_diff(dpi))
        .map(|(_, v)| *v)
        .unwrap_or(0)
}

fn le(value: u32, length: usize) -> Vec<u8> {
    (0..length).map(|i| (value >> (8 * i)) as u8).collect()
}

/// A report: report id 0, the command, the value, the suffix, padded to
/// the packet length.
fn report(command: &[u8], value: &[u8], suffix: &[u8], packet_length: usize) -> Vec<u8> {
    let mut r = vec![0u8];
    r.extend_from_slice(command);
    r.extend_from_slice(value);
    r.extend_from_slice(suffix);
    if packet_length > 0 && r.len() < packet_length + 1 {
        r.resize(packet_length + 1, 0);
    }
    r
}

/// The reports that set DPI presets (`stages`, `active` selected) and the
/// polling rate: (is a feature report, bytes).
pub fn reports(m: &Model, stages: &[u32], active: usize, rate_hz: u32) -> Vec<(bool, Vec<u8>)> {
    let mut out = Vec::new();
    let stages: Vec<u32> = if stages.is_empty() {
        vec![800]
    } else {
        stages.to_vec()
    };
    for c in &m.dpi {
        let feature = c.report == "feature";
        let value = match c.kind.as_str() {
            "single" => {
                let dpi = stages
                    .get(c.preset)
                    .or(stages.last())
                    .copied()
                    .unwrap_or(800);
                le(encode(&c.table, dpi), c.length)
            }
            kind => {
                let n = stages.len().min(c.max_presets.max(1));
                // More stages than the mouse holds: the ones around the
                // active stage, so it's still the one selected.
                let active = active.min(stages.len() - 1);
                let start = (active + 1).saturating_sub(n);
                let dpis = &stages[start..start + n];
                let active = active - start;
                let count = if c.count_flag {
                    (0xFFu16 >> (8 - n.min(8))) as u8
                } else {
                    n as u8
                };
                let mut v = vec![count, c.first_preset + active as u8];
                let each = |d: &u32| le(encode(&c.table, *d), c.length);
                match kind {
                    "xyxy" => {
                        for d in dpis {
                            v.extend(each(d));
                            v.extend(each(d));
                        }
                    }
                    "xxyy" => {
                        let zero = vec![0u8; c.length];
                        for _ in 0..2 {
                            for i in 0..c.max_presets {
                                v.extend(dpis.get(i).map(each).unwrap_or_else(|| zero.clone()));
                            }
                        }
                    }
                    _ => {
                        for d in dpis {
                            v.extend(each(d));
                        }
                    }
                }
                v
            }
        };
        out.push((
            feature,
            report(&c.command, &value, &c.suffix, c.packet_length),
        ));
    }
    if let Some(p) = &m.polling {
        // The nearest rate it takes.
        if let Some((_, v)) = p.choices.iter().min_by_key(|(hz, _)| hz.abs_diff(rate_hz)) {
            out.push((
                p.report == "feature",
                report(&p.command, &[*v], &p.suffix, p.packet_length),
            ));
        }
    }
    out
}

/// What was last sent to each mouse (product id, serial), so a profile
/// switch with the same settings sends nothing.
type Sent = HashMap<(u16, String), Vec<Vec<u8>>>;

fn sent() -> &'static Mutex<Sent> {
    static S: OnceLock<Mutex<Sent>> = OnceLock::new();
    S.get_or_init(Mutex::default)
}

/// Sends the DPI presets and polling rate to every SteelSeries mouse
/// FreeTheInput can set. Returns lines for the "Last sent" log.
pub fn apply(api: &HidApi, stages: &[u32], active: usize, rate_hz: u32) -> Vec<String> {
    let mut log = Vec::new();
    let mut seen: Vec<(u16, String)> = Vec::new();
    // A mouse unplugged is back on its own settings when it returns: forget
    // what was sent to mice that aren't here, so they get it again.
    let present: Vec<(u16, String)> = api
        .device_list()
        .filter(|i| model(i.vendor_id(), i.product_id()).is_some())
        .map(|i| (i.product_id(), i.serial_number().unwrap_or("").to_string()))
        .collect();
    if let Ok(mut s) = sent().lock() {
        s.retain(|k, _| present.contains(k));
    }
    for info in api.device_list() {
        let Some(m) = model(info.vendor_id(), info.product_id()) else {
            continue;
        };
        let key = (m.product_id, info.serial_number().unwrap_or("").to_string());
        if seen.contains(&key) {
            continue;
        }
        seen.push(key.clone());
        let wanted = reports(m, stages, active, rate_hz);
        let bytes: Vec<Vec<u8>> = wanted.iter().map(|(_, b)| b.clone()).collect();
        if sent().lock().ok().and_then(|s| s.get(&key).cloned()) == Some(bytes.clone()) {
            continue;
        }
        // The interface that takes commands; on Windows it can have several
        // parts, so each is tried until one takes the reports.
        let parts: Vec<_> = api
            .device_list()
            .filter(|i| {
                i.vendor_id() == m.vendor_id
                    && i.product_id() == m.product_id
                    && i.serial_number().unwrap_or("") == key.1
                    && i.interface_number() == m.interface
            })
            .collect();
        let mut done = false;
        let mut last_error = String::from("its command interface isn't there");
        for part in parts {
            let Ok(dev) = api.open_path(part.path()) else {
                continue;
            };
            let result = wanted.iter().try_for_each(|(feature, b)| {
                if *feature {
                    dev.send_feature_report(b)
                } else {
                    dev.write(b).map(|_| ())
                }
            });
            match result {
                Ok(()) => {
                    done = true;
                    break;
                }
                Err(e) => last_error = e.to_string(),
            }
        }
        if done {
            if let Ok(mut s) = sent().lock() {
                s.insert(key, bytes);
            }
            let shown: Vec<String> = stages.iter().map(|d| d.to_string()).collect();
            log.push(format!(
                "{}: DPI {} (stage {}), {} Hz",
                m.name,
                shown.join("/"),
                active + 1,
                rate_hz
            ));
        } else {
            log.push(format!("{}: couldn't set DPI ({last_error})", m.name));
        }
    }
    log
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_list_is_read() {
        assert!(models().len() >= 70);
        let r3 = model(0x1038, 0x1824).expect("Rival 3");
        assert_eq!(r3.name, "SteelSeries Rival 3");
        assert_eq!(r3.interface, 3);
        assert_eq!(r3.dpi_range(), Some((200, 8500, 100)));
        assert!(model(0x046d, 0x1824).is_none());
    }

    #[test]
    fn rival_3_reports_are_rivalcfgs() {
        let r3 = model(0x1038, 0x1824).unwrap();
        let r = reports(r3, &[800, 1600], 1, 1000);
        // As rivalcfg sends `--sensitivity 800,1600` with the second preset:
        // report 0, command 0B 00, 2 presets, preset 2 (first is 1), values.
        let e800 = encode(&r3.dpi[0].table, 800) as u8;
        let e1600 = encode(&r3.dpi[0].table, 1600) as u8;
        assert_eq!(r[0], (false, vec![0x00, 0x0B, 0x00, 2, 2, e800, e1600]));
        // Polling 1000 Hz: 04 00 01.
        assert_eq!(r[1], (false, vec![0x00, 0x04, 0x00, 0x01]));
    }

    #[test]
    fn sensei_ten_counts_presets_as_bits() {
        let m = models()
            .values()
            .find(|m| m.name == "SteelSeries Sensei TEN")
            .expect("Sensei TEN");
        let r = reports(m, &[400, 800, 1600], 2, 1000);
        let c = &m.dpi[0];
        // rivalcfg: 3 presets → 0b111, third selected, 2-byte values.
        let mut want = vec![0u8];
        want.extend(&c.command);
        want.extend([7, 3, 8, 0, 16, 0, 32, 0]);
        want.extend(&c.suffix);
        want.resize(want.len().max(c.packet_length + 1), 0);
        assert_eq!(r[0].1, want);
    }

    #[test]
    fn more_stages_than_presets_keep_the_active_one() {
        let r3 = model(0x1038, 0x1824).unwrap(); // 5 presets
        let e = |d| encode(&r3.dpi[0].table, d) as u8;
        let stages = [400, 800, 1200, 1600, 2000, 3200];
        // Stage 6 active: stages 2–6 sent, the last one selected.
        let r = reports(r3, &stages, 5, 1000);
        assert_eq!(
            r[0].1,
            vec![
                0,
                0x0B,
                0x00,
                5,
                5,
                e(800),
                e(1200),
                e(1600),
                e(2000),
                e(3200)
            ]
        );
        // Stage 2 active: the first five, the second selected.
        let r = reports(r3, &stages, 1, 1000);
        assert_eq!(&r[0].1[3..6], &[5, 2, e(400)]);
    }

    #[test]
    fn values_round_to_what_the_mouse_takes() {
        let t = vec![(200, 4), (300, 6), (400, 8)];
        assert_eq!(encode(&t, 290), 6);
        assert_eq!(encode(&t, 10_000), 8);
        assert_eq!(le(0x1234, 2), vec![0x34, 0x12]);
        assert_eq!(report(&[1, 2], &[3], &[9], 6), vec![0, 1, 2, 3, 9, 0, 0]);
    }

    #[test]
    fn one_preset_per_command_mice() {
        let m = models()
            .values()
            .find(|m| m.dpi.iter().filter(|c| c.kind == "single").count() == 2)
            .expect("a two-command mouse");
        let r = reports(m, &[400, 1600], 0, 1000);
        let one = encode(&m.dpi[0].table, 400);
        let two = encode(&m.dpi[1].table, 1600);
        assert_eq!(
            r[0].1[m.dpi[0].command.len() + 1],
            le(one, m.dpi[0].length)[0]
        );
        assert_eq!(
            r[1].1[m.dpi[1].command.len() + 1],
            le(two, m.dpi[1].length)[0]
        );
    }
}
