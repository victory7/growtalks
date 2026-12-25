//! Frame formats inside the greenhouse, byte for byte: the air sensors on I²C,
//! Modbus RTU on the RS-485 cable to soil probe, light mast, tank and driver
//! board, and the camera's measurements on a serial line.

use crate::world::Drive;

/// Levels on a wire, with named spans so the text can follow the bits.
#[derive(Clone, Debug, Default)]
pub struct Signal {
    pub bus: &'static str,
    pub rate: &'static str,
    pub levels: Vec<bool>,
    /// Name and index of the first level after the span.
    pub spans: Vec<(&'static str, usize)>,
}

impl Signal {
    pub fn span_at(&self, progress: f64) -> usize {
        let at = (progress * self.levels.len() as f64) as usize;
        self.spans.iter().position(|s| at < s.1).unwrap_or(self.spans.len().saturating_sub(1))
    }

    /// The data line of I²C: eight bits, then the receiver pulls low to acknowledge.
    pub fn i2c(bytes: &[u8], names: &[(&'static str, usize)]) -> Signal {
        let mut s = Signal { bus: "I²C", rate: "100 kbit/s", ..Default::default() };
        s.levels.extend([true, true, false]);
        s.fill(bytes, names, |b, out| {
            for bit in (0..8).rev() {
                out.extend([b >> bit & 1 == 1; 2]);
            }
            out.extend([false; 2]);
        });
        s
    }

    /// Start bit, eight data bits lowest first, stop bit.
    pub fn uart(bus: &'static str, rate: &'static str, bytes: &[u8], names: &[(&'static str, usize)]) -> Signal {
        let mut s = Signal { bus, rate, ..Default::default() };
        s.fill(bytes, names, |b, out| {
            out.push(false);
            out.extend((0..8).map(|bit| b >> bit & 1 == 1));
            out.push(true);
        });
        s
    }

    /// `names` holds each field and its length in bytes.
    fn fill(&mut self, bytes: &[u8], names: &[(&'static str, usize)], put: impl Fn(u8, &mut Vec<bool>)) {
        let mut at = 0;
        for (name, len) in names {
            for b in bytes.iter().skip(at).take(*len) {
                put(*b, &mut self.levels);
            }
            at += len;
            self.spans.push((name, self.levels.len()));
        }
    }
}

// ---- I²C: air ----------------------------------------------------------------

/// Checksum of Sensirion sensors: polynomial 0x31, start 0xFF.
fn crc8(data: &[u8]) -> u8 {
    data.iter().fold(0xFF, |crc, b| (0..8).fold(crc ^ b, |c: u8, _| if c & 0x80 != 0 { c << 1 ^ 0x31 } else { c << 1 }))
}

fn words_with_crc(words: &[u16]) -> Vec<u8> {
    words.iter().flat_map(|w| [(w >> 8) as u8, *w as u8, crc8(&w.to_be_bytes())]).collect()
}
fn check_words(address: u8, frame: &[u8]) -> Option<Vec<u16>> {
    if frame.first() != Some(&(address << 1 | 1)) {
        return None;
    }
    let ok = |c: &[u8]| (crc8(&c[..2]) == c[2]).then(|| u16::from_be_bytes([c[0], c[1]]));
    frame[1..].chunks_exact(3).map(ok).collect()
}

pub const SHT: u8 = 0x44;
pub const SCD: u8 = 0x62;
pub const AIR_FIELDS: &[(&str, usize)] = &[("Address", 1), ("Temperature", 2), ("CRC 1", 1), ("Humidity", 2), ("CRC 2", 1)];
pub const CO2_FIELDS: &[(&str, usize)] = &[("Address", 1), ("CO₂", 2), ("CRC", 1), ("Its own T, RH", 6)];

/// Answer of an SHT4x temperature and humidity sensor.
pub fn air_frame(temp: f64, humidity: f64) -> Vec<u8> {
    let raw = |v: f64| (v * 65535.0).round().clamp(0.0, 65535.0) as u16;
    let mut f = vec![SHT << 1 | 1];
    f.extend(words_with_crc(&[raw((temp + 45.0) / 175.0), raw((humidity + 6.0) / 125.0)]));
    f
}
pub fn read_air(frame: &[u8]) -> Option<(f64, f64)> {
    let w = check_words(SHT, frame)?;
    Some((-45.0 + 175.0 * w[0] as f64 / 65535.0, (-6.0 + 125.0 * w[1] as f64 / 65535.0).clamp(0.0, 100.0)))
}

/// Answer of an SCD4x CO₂ sensor, which also measures temperature and humidity.
pub fn co2_frame(ppm: f64, temp: f64, humidity: f64) -> Vec<u8> {
    let mut f = vec![SCD << 1 | 1];
    let t = ((temp + 45.0) / 175.0 * 65535.0).clamp(0.0, 65535.0) as u16;
    f.extend(words_with_crc(&[ppm.round().clamp(0.0, 5000.0) as u16, t, (humidity / 100.0 * 65535.0) as u16]));
    f
}
pub fn read_co2(frame: &[u8]) -> Option<f64> {
    Some(check_words(SCD, frame)?[0] as f64)
}

// ---- Modbus RTU ----------------------------------------------------------------

pub const SOIL: u8 = 1;
pub const MAST: u8 = 2;
pub const TANK: u8 = 3;
pub const BOARD: u8 = 16;
const READ: u8 = 3;
const WRITE: u8 = 16;

pub const SOIL_FIELDS: &[(&str, usize)] = &[("Address", 1), ("Function", 2), ("Moisture", 2), ("Soil temp", 2), ("Strength", 2), ("Acidity", 2), ("CRC-16", 2)];
pub const MAST_FIELDS: &[(&str, usize)] = &[("Address", 1), ("Function", 2), ("Light", 2), ("Outside", 2), ("Outside RH", 2), ("CRC-16", 2)];
pub const TANK_FIELDS: &[(&str, usize)] = &[("Address", 1), ("Function", 2), ("Level", 2), ("CRC-16", 2)];
pub const DRIVE_FIELDS: &[(&str, usize)] = &[
    ("Address", 1), ("Function", 6), ("Pump", 2), ("Way", 2), ("Fertilizer", 2), ("Feed pH", 2),
    ("Lamp", 2), ("Heater", 2), ("Cooler", 2), ("Fan", 2), ("Tank valve", 2), ("CRC-16", 2),
];
pub const ACK_FIELDS: &[(&str, usize)] = &[("Address", 1), ("Function", 1), ("Start", 2), ("Count", 2), ("CRC-16", 2)];

fn crc16(data: &[u8]) -> u16 {
    data.iter().fold(0xFFFF, |crc, b| {
        (0..8).fold(crc ^ *b as u16, |c: u16, _| if c & 1 != 0 { c >> 1 ^ 0xA001 } else { c >> 1 })
    })
}
fn sealed(mut f: Vec<u8>) -> Vec<u8> {
    let crc = crc16(&f);
    f.extend(crc.to_le_bytes());
    f
}
fn opened(f: &[u8]) -> Option<&[u8]> {
    let (body, crc) = f.split_at_checked(f.len().checked_sub(2)?)?;
    (crc16(body).to_le_bytes() == crc).then_some(body)
}
fn words(b: &[u8]) -> Vec<u16> {
    b.chunks_exact(2).map(|c| u16::from_be_bytes([c[0], c[1]])).collect()
}

/// "Device `address`, send me `count` registers."
pub fn ask(address: u8, count: u16) -> Vec<u8> {
    sealed(vec![address, READ, 0, 0, 0, count as u8])
}
pub fn answer(address: u8, registers: &[u16]) -> Vec<u8> {
    let mut f = vec![address, READ, registers.len() as u8 * 2];
    f.extend(registers.iter().flat_map(|r| r.to_be_bytes()));
    sealed(f)
}
pub fn read_answer(address: u8, frame: &[u8]) -> Option<Vec<u16>> {
    let b = opened(frame)?;
    (b.len() >= 3 && b[0] == address && b[1] == READ && b[2] as usize == b.len() - 3).then(|| words(&b[3..]))
}

pub fn drive_frame(d: &Drive) -> Vec<u8> {
    let part = |v: f64| (v.clamp(0.0, 1.0) * 1000.0).round() as u16;
    let r = [
        part(d.pump), d.spray as u16, (d.feed_ec * 1000.0) as u16, (d.feed_ph * 100.0).round() as u16,
        part(d.lamp), part(d.heater), part(d.cooler), part(d.fan), d.refill as u16,
    ];
    let mut f = vec![BOARD, WRITE, 0, 0, 0, r.len() as u8, r.len() as u8 * 2];
    f.extend(r.iter().flat_map(|r| r.to_be_bytes()));
    sealed(f)
}
pub fn read_drive(frame: &[u8]) -> Option<Drive> {
    let b = opened(frame)?;
    if b.len() != 25 || b[0] != BOARD || b[1] != WRITE {
        return None;
    }
    let r = words(&b[7..]);
    let part = |i: usize| r[i] as f64 / 1000.0;
    Some(Drive {
        pump: part(0),
        spray: r[1] == 1,
        feed_ec: part(2),
        feed_ph: r[3] as f64 / 100.0,
        lamp: part(4),
        heater: part(5),
        cooler: part(6),
        fan: part(7),
        refill: r[8] == 1,
    })
}
/// The board repeats the head of the command to confirm it.
pub fn confirm(command: &[u8]) -> Vec<u8> {
    sealed(command[..6].to_vec())
}
pub fn read_confirm(command: &[u8], frame: &[u8]) -> bool {
    opened(frame) == Some(&command[..6])
}

// ---- camera ----------------------------------------------------------------------

/// What the camera module measured in its picture.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Look {
    /// Share of the picture that is plant.
    pub cover: f64,
    /// cm
    pub height: f64,
    /// Leaf colour, 1 deep green to 0 yellow.
    pub green: f64,
    /// Share of the leaves with white spots.
    pub spots: f64,
    /// 0 firm, 1 hanging.
    pub droop: f64,
    pub flowers: usize,
    pub unripe: usize,
    pub ripe: usize,
}

pub const LOOK_FIELDS: &[(&str, usize)] = &[
    ("Start", 3), ("Cover", 2), ("Height", 2), ("Green", 1), ("Spots", 1), ("Droop", 1), ("Flowers", 1), ("Unripe", 2), ("Ripe", 2), ("CRC-16", 2),
];

pub fn look_frame(l: &Look) -> Vec<u8> {
    let pct = |v: f64| (v.clamp(0.0, 1.0) * 100.0).round() as u8;
    let mut f = vec![0xAA, 0x55, 12];
    f.extend(((l.cover.clamp(0.0, 1.0) * 1000.0).round() as u16).to_be_bytes());
    f.extend(((l.height.max(0.0) * 10.0).round() as u16).to_be_bytes());
    f.extend([pct(l.green), pct(l.spots), pct(l.droop), l.flowers.min(255) as u8]);
    f.extend((l.unripe as u16).to_be_bytes());
    f.extend((l.ripe as u16).to_be_bytes());
    sealed(f)
}
pub fn read_look(frame: &[u8]) -> Option<Look> {
    let b = opened(frame)?;
    if b.len() != 15 || b[..3] != [0xAA, 0x55, 12] {
        return None;
    }
    let word = |i: usize| u16::from_be_bytes([b[i], b[i + 1]]);
    let pct = |i: usize| b[i] as f64 / 100.0;
    Some(Look {
        cover: word(3) as f64 / 1000.0,
        height: word(5) as f64 / 10.0,
        green: pct(7),
        spots: pct(8),
        droop: pct(9),
        flowers: b[10] as usize,
        unripe: word(11) as usize,
        ripe: word(13) as usize,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn checksums_match_published_values() {
        assert_eq!(crc8(&[0xBE, 0xEF]), 0x92); // Sensirion data sheets
        assert_eq!(crc16(b"123456789"), 0x4B37); // CRC-16/MODBUS
        assert_eq!(ask(1, 10), [0x01, 0x03, 0x00, 0x00, 0x00, 0x0A, 0xC5, 0xCD]);
    }

    #[test]
    fn values_survive_the_wire() {
        let (t, rh) = read_air(&air_frame(23.4, 61.0)).unwrap();
        assert!((t - 23.4).abs() < 0.01 && (rh - 61.0).abs() < 0.01);
        assert_eq!(read_co2(&co2_frame(417.0, 20.0, 50.0)), Some(417.0));
        assert_eq!(read_answer(SOIL, &answer(SOIL, &[312, 5, 1600, 620])), Some(vec![312, 5, 1600, 620]));
        let d = Drive { pump: 0.5, spray: true, feed_ec: 1.5, feed_ph: 6.2, lamp: 0.75, heater: 0.1, cooler: 0.0, fan: 1.0, refill: true };
        assert_eq!(read_drive(&drive_frame(&d)), Some(d));
        let l = Look { cover: 0.512, height: 31.4, green: 0.97, spots: 0.02, droop: 0.0, flowers: 7, unripe: 300, ripe: 12 };
        assert_eq!(read_look(&look_frame(&l)), Some(l));
    }

    #[test]
    fn any_flipped_bit_is_noticed() {
        let frames: [(Vec<u8>, fn(&[u8]) -> bool); 5] = [
            (air_frame(20.0, 50.0), |f| read_air(f).is_some()),
            (co2_frame(400.0, 20.0, 50.0), |f| read_co2(f).is_some()),
            (answer(SOIL, &[1, 2, 3, 4]), |f| read_answer(SOIL, f).is_some()),
            (drive_frame(&Drive::default()), |f| read_drive(f).is_some()),
            (look_frame(&Look::default()), |f| read_look(f).is_some()),
        ];
        for (frame, good) in frames {
            assert!(good(&frame));
            for bit in 0..frame.len() * 8 {
                let mut bad = frame.clone();
                bad[bit / 8] ^= 1 << (bit % 8);
                assert!(!good(&bad), "bit {bit} of {frame:02X?}");
            }
        }
    }

    #[test]
    fn spans_cover_the_whole_frame() {
        let s = Signal::uart("RS-485", "", &drive_frame(&Drive::default()), DRIVE_FIELDS);
        assert_eq!((s.levels.len(), s.spans.last().unwrap().1), (270, 270));
        let s = Signal::i2c(&air_frame(20.0, 50.0), AIR_FIELDS);
        assert_eq!(s.spans.last().unwrap().1, 3 + 7 * 18);
    }
}
