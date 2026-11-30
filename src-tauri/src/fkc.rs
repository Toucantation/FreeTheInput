//! Which number each G-key sends on keyboards that report their keys through
//! HID++ "Full Key Customization" (0x1B05), like the G915 X.
//!
//! Such a keyboard runs its key assignments from a key list (a "preset")
//! stored in its onboard profile (Profile Management, 0x8101). A G-key press
//! is reported as the row of that list the key sits in, and the rows can be
//! in any order, so the numbers change whenever the list does (another
//! onboard profile, a rebuilt list). Reading the list tells which row is G1,
//! G2, ... without the user pressing each one.
//!
//! The layout comes from HaloDaemon-plugins' notes on the G915 X
//! (logitech/docs/hidpp2.md, GPL-2.0-or-later): profile directory, profile
//! file, preset file. Only reading functions are used here; nothing on the
//! keyboard is changed.

pub const PROFILE_MANAGEMENT: u16 = 0x8101;
pub const CONTROL_LIST: u16 = 0x1B10;

/// File types in the profile directory.
const PROFILE_FILE: u16 = 0x8101;
const PRESET_FILE: u16 = 0x1B05;

/// Control ids of G1–G9 in the control list (0x1B10).
pub const G1_CONTROL: u16 = 0x018F;
pub const GKEY_COUNT: usize = 9;

/// The fixed part of the profile layout every known 0x8101 keyboard has;
/// with it, the feature-file references start at byte 91 of a profile.
const KNOWN_TAGS: [u8; 11] = [
    0x01, 0x02, 0x12, 0x13, 0x03, 0x0c, 0x0d, 0x0e, 0x0f, 0x07, 0x30,
];
const REFS_AT: usize = 91;

/// Profile Management functions.
const FN_TAGS: u8 = 1;
const FN_MODE: u8 = 6;
const FN_LOAD: u8 = 8;
const FN_READ_BUFFER: u8 = 12;

/// One file in the keyboard's profile directory.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub id: u8,
    pub kind: u16,
    pub len: u8,
    pub sector: u8,
}

/// `[crc32][count][count × (id, type u16, flags, len, crc32, sector)][ff]`.
pub fn parse_directory(data: &[u8]) -> Vec<Entry> {
    let count = data.get(4).copied().unwrap_or(0) as usize;
    (0..count)
        .map_while(|i| {
            let e = data.get(5 + i * 10..5 + i * 10 + 10)?;
            Some(Entry {
                id: e[0],
                kind: u16::from_be_bytes([e[1], e[2]]),
                len: e[4],
                sector: e[9],
            })
        })
        .collect()
}

/// The features whose files a profile refers to, in the order the
/// references follow each other, or None if the layout isn't the known one.
pub fn profile_refs(tags: &[u8]) -> Option<Vec<u16>> {
    if !tags.starts_with(&KNOWN_TAGS) {
        return None;
    }
    let mut refs = Vec::new();
    let mut at = KNOWN_TAGS.len();
    while let Some(&tag) = tags.get(at) {
        if tag == 0xff {
            return Some(refs);
        }
        if tag < 0xe0 {
            // Another fixed field after the references: not the known layout.
            return None;
        }
        let feature = tags.get(at + 1..at + 3)?;
        refs.push(u16::from_be_bytes([feature[0], feature[1]]));
        at += 3;
    }
    None
}

/// The file id of the base-layer key list a profile uses, or None if it has
/// none. The first 0x1B05 reference is the base layer.
pub fn base_preset(profile: &[u8], refs: &[u16]) -> Option<u8> {
    let k = refs.iter().position(|f| *f == PRESET_FILE)?;
    let at = REFS_AT + k * 2;
    let r = profile.get(at..at + 2)?;
    (r[0] == 0 && r[1] != 0xff).then_some(r[1])
}

/// One row of a key list: the number the keyboard reports for it, the key
/// (its position in the control list) and whether the keyboard acts on it
/// itself (then it isn't reported).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Row {
    pub number: u8,
    pub cidx: u8,
    pub native: bool,
}

/// `[00][key count]`, then per key `[cidx][row count]` and 9-byte rows
/// `[number][flags][00][action u16][opcode u16][params u16]`.
pub fn parse_preset(data: &[u8]) -> Vec<Row> {
    let mut rows = Vec::new();
    let keys = data.get(1).copied().unwrap_or(0);
    let mut at = 2;
    for _ in 0..keys {
        let (Some(&cidx), Some(&count)) = (data.get(at), data.get(at + 1)) else {
            break;
        };
        at += 2;
        for _ in 0..count {
            let Some(r) = data.get(at..at + 9) else {
                return rows;
            };
            rows.push(Row {
                number: r[0],
                cidx,
                native: r[1] & 0x80 != 0,
            });
            at += 9;
        }
    }
    rows
}

/// The number each G-key reports (G1 first), 0 for one the list doesn't
/// hold. `controls` is the control list: position = cidx.
pub fn gkey_numbers(rows: &[Row], controls: &[u16]) -> Vec<u8> {
    (0..GKEY_COUNT as u16)
        .map(|n| {
            let Some(cidx) = controls.iter().position(|c| *c == G1_CONTROL + n) else {
                return 0;
            };
            let mine = || rows.iter().filter(|r| r.cidx as usize == cidx);
            // A row the keyboard acts on itself isn't reported; the reported
            // one is the row it leaves to software.
            mine()
                .find(|r| !r.native)
                .or_else(|| mine().next())
                .map_or(0, |r| r.number)
        })
        .collect()
}

/// Whether `numbers` names every G-key, each with its own number.
pub fn complete(numbers: &[u8]) -> bool {
    numbers.len() == GKEY_COUNT
        && numbers.iter().all(|n| *n != 0)
        && numbers
            .iter()
            .enumerate()
            .all(|(i, n)| !numbers[..i].contains(n))
}

/// Talking to the keyboard: feature lookup and read-only calls.
pub trait Bus {
    fn feature(&mut self, id: u16) -> Result<Option<u8>, String>;
    fn call(&mut self, index: u8, function: u8, params: &[u8]) -> Result<[u8; 16], String>;
}

/// What was read from the keyboard.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reading {
    /// G1 first; 0 = not in the key list.
    pub numbers: Vec<u8>,
    pub profile: u8,
    pub preset: u8,
    /// Where Profile Management lives (its events mean a profile change).
    pub pm_index: u8,
}

/// Copies a file from the keyboard's flash into its read buffer and reads
/// it back (`address`: partition in the high byte, sector in the low one).
fn read_file(bus: &mut dyn Bus, pm: u8, address: u16, len: usize) -> Result<Vec<u8>, String> {
    let [a, b] = address.to_be_bytes();
    let [l, m] = (len as u16).to_be_bytes();
    bus.call(pm, FN_LOAD, &[a, b, l, m])
        .map_err(|e| format!("couldn't load sector {address:#06x} ({e})"))?;
    let mut out = Vec::with_capacity(len + 16);
    let mut offset = 0u16;
    while out.len() < len {
        let [o, p] = offset.to_be_bytes();
        let chunk = bus
            .call(pm, FN_READ_BUFFER, &[o, p])
            .map_err(|e| format!("couldn't read sector {address:#06x} ({e})"))?;
        out.extend_from_slice(&chunk);
        offset += 16;
    }
    out.truncate(len);
    Ok(out)
}

/// Reads which number each G-key reports, from the key list of the active
/// onboard profile.
pub fn read(bus: &mut dyn Bus) -> Result<Reading, String> {
    let pm = bus
        .feature(PROFILE_MANAGEMENT)?
        .ok_or("no Profile Management (0x8101)")?;
    let cl = bus
        .feature(CONTROL_LIST)?
        .ok_or("no Control List (0x1B10)")?;

    let mut tags = Vec::new();
    while !tags.contains(&0xff) && tags.len() < 128 {
        let chunk = bus.call(pm, FN_TAGS, &[0, tags.len() as u8])?;
        tags.extend_from_slice(&chunk);
    }
    let refs = profile_refs(&tags).ok_or_else(|| {
        format!(
            "unknown profile layout ({})",
            tags.iter()
                .take_while(|t| **t != 0xff)
                .map(|t| format!("{t:02x}"))
                .collect::<Vec<_>>()
                .join(" ")
        )
    })?;

    let mode = bus.call(pm, FN_MODE, &[0])?;
    let active = u16::from_be_bytes([mode[1], mode[2]]);

    let head = read_file(bus, pm, 0, 16)?;
    let size = 6 + head[4] as usize * 10;
    let dir = parse_directory(&if size <= 16 {
        head
    } else {
        read_file(bus, pm, 0, size)?
    });
    let profiles: Vec<&Entry> = dir.iter().filter(|e| e.kind == PROFILE_FILE).collect();
    let profile = profiles
        .iter()
        .find(|e| u16::from(e.id) == active)
        .or_else(|| profiles.first())
        .ok_or("no onboard profile")?;
    let data = read_file(bus, pm, u16::from(profile.sector), profile.len as usize)?;
    let preset_id = base_preset(&data, &refs)
        .ok_or_else(|| format!("profile {} has no key list", profile.id))?;
    let preset = dir
        .iter()
        .find(|e| e.id == preset_id && e.kind == PRESET_FILE)
        .ok_or_else(|| format!("key list {preset_id} isn't in the directory"))?;
    let rows = parse_preset(&read_file(
        bus,
        pm,
        u16::from(preset.sector),
        preset.len as usize,
    )?);

    let count = bus.call(cl, 0, &[])?[0] as usize;
    let mut controls = Vec::with_capacity(count);
    while controls.len() < count {
        let chunk = bus.call(cl, 1, &[controls.len() as u8])?;
        controls.extend(chunk.chunks(2).map(|p| u16::from_be_bytes([p[0], p[1]])));
    }
    controls.truncate(count);

    Ok(Reading {
        numbers: gkey_numbers(&rows, &controls),
        profile: profile.id,
        preset: preset_id,
        pm_index: pm,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    const TAGS: [u8; 24] = [
        0x01, 0x02, 0x12, 0x13, 0x03, 0x0c, 0x0d, 0x0e, 0x0f, 0x07, 0x30, 0xe0, 0x1b, 0x05, 0xe1,
        0x1b, 0x05, 0xe2, 0x1b, 0x05, 0xe3, 0x1b, 0x05, 0xff,
    ];

    #[test]
    fn reads_the_g915_x_tag_list() {
        assert_eq!(profile_refs(&TAGS), Some(vec![0x1b05; 4]));
        assert_eq!(profile_refs(&TAGS[1..]), None);
    }

    #[test]
    fn reads_the_g915_x_directory() {
        // From the G915 X in HaloDaemon's notes.
        let dir = [
            0xb8, 0x38, 0x06, 0xb2, 0x03, 0x01, 0x81, 0x01, 0x40, 0x63, 0x31, 0xdc, 0x31, 0x09,
            0x08, 0x02, 0x81, 0x01, 0x40, 0x63, 0xf5, 0x02, 0x35, 0x0e, 0x09, 0x03, 0x81, 0x01,
            0x40, 0x63, 0x00, 0x67, 0x34, 0xcc, 0x0a, 0xff,
        ];
        let d = parse_directory(&dir);
        assert_eq!(d.len(), 3);
        assert_eq!(
            d[1],
            Entry {
                id: 2,
                kind: 0x8101,
                len: 0x63,
                sector: 9
            }
        );
    }

    #[test]
    fn finds_the_base_layer_key_list() {
        let mut p = vec![0u8; 99];
        p[91..99].copy_from_slice(&[0x00, 0x04, 0xff, 0xff, 0x00, 0x05, 0xff, 0xff]);
        let refs = profile_refs(&TAGS).unwrap();
        assert_eq!(base_preset(&p, &refs), Some(4));
        p[91..93].copy_from_slice(&[0xff, 0xff]);
        assert_eq!(base_preset(&p, &refs), None);
    }

    /// A control list with G1/G3/G5/G7/G9 at 110–114 and G2/G4/G6/G8 at
    /// 119–122, as on the G915 X.
    fn g915x_controls() -> Vec<u16> {
        let mut c = vec![0x0100u16; 128];
        for (i, g) in [0, 2, 4, 6, 8].iter().enumerate() {
            c[110 + i] = G1_CONTROL + g;
        }
        for (i, g) in [1, 3, 5, 7].iter().enumerate() {
            c[119 + i] = G1_CONTROL + g;
        }
        c
    }

    fn preset(keys: &[(u8, &[(u8, u8)])]) -> Vec<u8> {
        let mut out = vec![0, keys.len() as u8];
        for (cidx, rows) in keys {
            out.extend([*cidx, rows.len() as u8]);
            for (number, flags) in *rows {
                out.extend([*number, *flags, 0, 0x80, 0, 0x80, 0, 0, 0]);
            }
        }
        out
    }

    #[test]
    fn names_each_gkey_by_its_row() {
        let data = preset(&[
            (5, &[(0, 0x80)]),
            (113, &[(1, 0)]),            // G7
            (110, &[(2, 0)]),            // G1
            (119, &[(3, 0)]),            // G2
            (111, &[(4, 0)]),            // G3
            (120, &[(5, 0)]),            // G4
            (112, &[(6, 0)]),            // G5
            (121, &[(7, 0)]),            // G6
            (122, &[(8, 0x80), (9, 0)]), // G8: the reported row
            (114, &[(10, 0)]),           // G9
        ]);
        let rows = parse_preset(&data);
        assert_eq!(rows.len(), 11);
        let n = gkey_numbers(&rows, &g915x_controls());
        assert_eq!(n, vec![2, 3, 4, 5, 6, 7, 1, 9, 10]);
        assert!(complete(&n));
        assert!(!complete(&n[..8]));
        assert!(!complete(&[2, 3, 4, 5, 6, 7, 1, 9, 9]));
        assert!(!complete(&[2, 3, 4, 5, 6, 7, 1, 9, 0]));
    }

    #[test]
    fn a_gkey_not_in_the_list_is_zero() {
        let rows = parse_preset(&preset(&[(110, &[(2, 0)])]));
        let n = gkey_numbers(&rows, &g915x_controls());
        assert_eq!(n[0], 2);
        assert!(n[1..].iter().all(|x| *x == 0));
    }

    /// A keyboard answering from a flash image.
    struct Fake {
        flash: HashMap<u16, Vec<u8>>,
        buffer: Vec<u8>,
        controls: Vec<u16>,
        mode: [u8; 3],
        writes: usize,
    }

    impl Bus for Fake {
        fn feature(&mut self, id: u16) -> Result<Option<u8>, String> {
            Ok(match id {
                PROFILE_MANAGEMENT => Some(0x0c),
                CONTROL_LIST => Some(0x08),
                _ => None,
            })
        }
        fn call(&mut self, index: u8, function: u8, params: &[u8]) -> Result<[u8; 16], String> {
            let mut out = [0u8; 16];
            match (index, function) {
                (0x0c, FN_TAGS) => {
                    let at = params[1] as usize;
                    for (i, b) in TAGS.iter().skip(at).take(16).enumerate() {
                        out[i] = *b;
                    }
                }
                (0x0c, FN_MODE) => {
                    assert_eq!(params, [0], "mode is only read");
                    out[..3].copy_from_slice(&self.mode);
                }
                (0x0c, FN_LOAD) => {
                    let address = u16::from_be_bytes([params[0], params[1]]);
                    let len = u16::from_be_bytes([params[2], params[3]]) as usize;
                    let file = self.flash.get(&address).ok_or("error 4")?;
                    self.buffer = file[..len.min(file.len())].to_vec();
                }
                (0x0c, FN_READ_BUFFER) => {
                    let at = u16::from_be_bytes([params[0], params[1]]) as usize;
                    for (i, b) in self.buffer.iter().skip(at).take(16).enumerate() {
                        out[i] = *b;
                    }
                }
                (0x08, 0) => out[0] = self.controls.len() as u8,
                (0x08, 1) => {
                    for (i, c) in self
                        .controls
                        .iter()
                        .skip(params[0] as usize)
                        .take(8)
                        .enumerate()
                    {
                        out[i * 2..i * 2 + 2].copy_from_slice(&c.to_be_bytes());
                    }
                }
                _ => {
                    self.writes += 1;
                    return Err("unexpected".into());
                }
            }
            Ok(out)
        }
    }

    fn entry(id: u8, kind: u16, len: u8, sector: u8) -> [u8; 10] {
        let [a, b] = kind.to_be_bytes();
        [id, a, b, 0x40, len, 0, 0, 0, 0, sector]
    }

    fn profile_with(preset: u8) -> Vec<u8> {
        let mut p = vec![0u8; 99];
        p[91..99].copy_from_slice(&[0, preset, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff]);
        p
    }

    #[test]
    fn reads_the_active_profiles_gkeys() {
        let p1 = preset(&[(110, &[(2, 0)]), (119, &[(3, 0)])]);
        let p2 = preset(&[(119, &[(5, 0)]), (110, &[(6, 0)])]);
        let mut dir = vec![0, 0, 0, 0, 4];
        dir.extend(entry(1, 0x8101, 99, 8));
        dir.extend(entry(2, 0x8101, 99, 9));
        dir.extend(entry(4, 0x1b05, p1.len() as u8, 11));
        dir.extend(entry(5, 0x1b05, p2.len() as u8, 12));
        dir.push(0xff);
        let mut flash = HashMap::new();
        flash.insert(0, dir);
        flash.insert(8, profile_with(4));
        flash.insert(9, profile_with(5));
        flash.insert(11, p1);
        flash.insert(12, p2);
        let mut kb = Fake {
            flash,
            buffer: Vec::new(),
            controls: g915x_controls(),
            mode: [0x01, 0x00, 0x02],
            writes: 0,
        };
        let r = read(&mut kb).unwrap();
        assert_eq!((r.profile, r.preset, r.pm_index), (2, 5, 0x0c));
        assert_eq!(&r.numbers[..2], &[6, 5]);
        kb.mode = [0x01, 0x00, 0x01];
        let r = read(&mut kb).unwrap();
        assert_eq!(&r.numbers[..2], &[2, 3]);
        assert_eq!(kb.writes, 0);
    }

    #[test]
    fn a_profile_without_a_key_list_is_an_error() {
        let mut dir = vec![0, 0, 0, 0, 1];
        dir.extend(entry(1, 0x8101, 99, 8));
        dir.push(0xff);
        let mut flash = HashMap::new();
        flash.insert(0, dir);
        let mut p = profile_with(0);
        p[91..93].copy_from_slice(&[0xff, 0xff]);
        flash.insert(8, p);
        let mut kb = Fake {
            flash,
            buffer: Vec::new(),
            controls: g915x_controls(),
            mode: [0x01, 0x00, 0x01],
            writes: 0,
        };
        assert!(read(&mut kb).unwrap_err().contains("no key list"));
    }
}
