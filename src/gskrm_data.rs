//! Typed addresses and GSKRM setters. All reads and writes use channel zero.
use super::{Query, Reader, exchange, invalid, telemetry::Field};
use serde::{Deserialize, Serialize};
use std::{
    fmt,
    io::{self, Read, Write},
};

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq, Default)]
#[allow(clippy::enum_variant_names)]
pub enum Kind {
    #[default]
    SetMacroValue,
    SetMacroEmpty,
    SetParamValue,
    SetParamBitValue,
    SetToolOffsetL,
    SetToolOffsetR,
    SetToolAbrL,
    SetToolAbrR,
    SetWormOffset,
    SetPlcData,
}
use Kind::*;
impl Kind {
    pub const ALL: [Self; 9] = [
        SetMacroValue,
        SetMacroEmpty,
        SetParamValue,
        SetParamBitValue,
        SetToolOffsetL,
        SetToolOffsetR,
        SetToolAbrL,
        SetToolAbrR,
        SetWormOffset,
    ];
    pub fn parameter(self) -> bool {
        matches!(self, SetParamValue | SetParamBitValue)
    }
    pub fn variable(self) -> bool {
        matches!(self, SetMacroValue | SetMacroEmpty)
    }
    pub fn column(self) -> Option<u8> {
        match self {
            SetToolOffsetL => Some(0),
            SetToolAbrL => Some(1),
            SetToolOffsetR => Some(2),
            SetToolAbrR => Some(3),
            _ => None,
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Target {
    pub kind: Kind,
    pub index: u16,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub axis: Option<u8>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bit: Option<u8>,
}
impl Target {
    pub fn validate(self) -> io::Result<()> {
        if self.kind.parameter() != self.axis.is_some()
            || self.axis.is_some_and(|a| a > 5)
            || matches!(self.kind, SetParamBitValue | SetPlcData) != self.bit.is_some()
            || self.bit.is_some_and(|b| b > 7)
        {
            return Err(invalid("GSKRM · axis 0–5 · bit 0–7"));
        }
        if self.kind.variable() && !matches!(self.index,100..=199|500..=999) {
            return Err(invalid("GSKRM · #100–199 / #500–999"));
        }
        if self.kind == SetPlcData && !(10..=79).contains(&self.index) {
            return Err(invalid("GSKRM · K0010–K0079"));
        }
        if self.kind.parameter() && self.index > 9999 {
            return Err(invalid("GSKRM · 0000–9999"));
        }
        if self.kind.column().is_some() && self.index == 0 {
            return Err(invalid("GSKRM · H/D ≥ 1"));
        }
        Ok(())
    }
    pub fn address(self) -> String {
        let n = self.index;
        match self.kind {
            SetMacroValue | SetMacroEmpty => format!("#{n}"),
            SetParamBitValue | SetParamValue => format!(
                "P{n:04} [{}]{}",
                self.axis.unwrap_or(0),
                self.bit.map_or(String::new(), |x| format!(".{x}"))
            ),
            SetToolOffsetL | SetToolAbrL => format!("H{n:02}"),
            SetToolOffsetR | SetToolAbrR => format!("D{n:02}"),
            SetPlcData => format!("K{n:04}.{}", self.bit.unwrap_or(0)),
            SetWormOffset => format!("№ {n}"),
        }
    }
    pub fn parse_value(self, s: &str) -> io::Result<Scalar> {
        self.validate()?;
        let s = s.trim();
        if self.kind == SetMacroEmpty {
            return if s.is_empty() {
                Ok(Scalar::Empty)
            } else {
                Err(invalid("SetMacroEmpty"))
            };
        }
        if self.kind.parameter() || matches!(self.kind, SetWormOffset | SetPlcData) {
            let v = s.parse::<i32>().map_err(|_| invalid("GSKRM · INT32"))?;
            if self.bit.is_some() && !matches!(v, 0 | 1) {
                return Err(invalid("GSKRM · 0 / 1"));
            }
            return Ok(Scalar::Integer(v));
        }
        let normalized = s.replace(',', ".");
        let v = normalized
            .parse::<f64>()
            .map_err(|_| invalid("GSKRM · FLOAT32"))?;
        let f = v as f32;
        let nonzero = normalized
            .split(['e', 'E'])
            .next()
            .unwrap_or("")
            .bytes()
            .any(|b| matches!(b, b'1'..=b'9'));
        if !f.is_finite() || f.abs() >= 1e20 || (nonzero && f == 0.) {
            return Err(invalid("GSKRM · FLOAT32"));
        }
        Ok(Scalar::Float(f))
    }
    pub fn visible(self, raw: Scalar) -> Scalar {
        if let (Some(b), Scalar::Integer(v)) = (self.bit, raw) {
            Scalar::Integer((v >> b) & 1)
        } else {
            raw
        }
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(untagged)]
pub enum Scalar {
    Integer(i32),
    Float(f32),
    Empty,
}
impl fmt::Display for Scalar {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Empty => f.write_str("∅"),
            Self::Integer(v) => v.fmt(f),
            Self::Float(v) => v.fmt(f),
        }
    }
}
#[derive(Debug, Clone, Copy, Serialize)]
pub struct Change {
    pub target: Target,
    pub before: Scalar,
    pub after: Scalar,
    #[serde(skip)]
    original: Scalar,
}
impl Change {
    pub fn new(target: Target, original: Scalar, text: &str) -> io::Result<Self> {
        if target.kind == SetPlcData && !matches!(original, Scalar::Integer(0..=255)) {
            return Err(invalid("GSKRM · K byte"));
        }
        let after = target.parse_value(text)?;
        let before = target.visible(original);
        if before == after {
            return Err(invalid("GSKRM · Δ = 0"));
        }
        Ok(Self {
            target,
            before,
            after,
            original,
        })
    }
    pub fn expected(self) -> Scalar {
        if let (Some(b), Scalar::Integer(old), Scalar::Integer(v)) =
            (self.target.bit, self.original, self.after)
        {
            Scalar::Integer((old & !(1 << b)) | (v << b))
        } else {
            self.after
        }
    }
    pub(super) fn payload(&self) -> io::Result<Vec<u8>> {
        let t = self.target;
        t.validate()?;
        let [lo, hi] = t.index.to_le_bytes();
        let mut v = vec![];
        match (t.kind, self.after) {
            (SetMacroValue, Scalar::Float(_)) | (SetMacroEmpty, Scalar::Empty) => {
                v.extend([0x51, 0, lo, hi]);
                let value = if let Scalar::Float(x) = self.after {
                    x
                } else {
                    0.0
                };
                v.extend(value.to_le_bytes());
                v.push(u8::from(t.kind == SetMacroEmpty));
            }
            (SetParamValue | SetParamBitValue, Scalar::Integer(x)) => {
                let mask = t.bit.map_or(0xff, |b| 1u8 << b);
                v.extend([0x31, lo, hi, t.axis.unwrap(), mask]);
                let bits = if t.bit.is_some() {
                    x * i32::from(mask)
                } else {
                    x
                };
                v.extend(bits.to_le_bytes());
            }
            (SetPlcData, Scalar::Integer(0 | 1)) => {
                // GSKRM_SetPlcData: little-endian type, start, byte count, then data.
                let Scalar::Integer(byte @ 0..=255) = self.expected() else {
                    return Err(invalid("GSKRM · K byte"));
                };
                v.extend([0xb0, b'K', 0, lo, hi, 1, 0, byte as u8]);
            }
            (SetWormOffset, Scalar::Integer(x)) => {
                v.extend([0x62, lo, hi]);
                v.extend(x.to_le_bytes())
            }
            (k, Scalar::Float(x)) if k.column().is_some() => {
                // Match the MDi H/D address used by the verified 0x41 reader.
                v = Field::Offset(t.index, k.column().unwrap()).payload()?;
                v[0] = 0x42;
                v.extend(x.to_le_bytes())
            }
            _ => return Err(invalid("GSKRM · type")),
        }
        Ok(v)
    }
}
fn number(b: &[u8]) -> io::Result<u32> {
    Ok(u32::from_le_bytes(
        b.get(..4)
            .ok_or_else(|| invalid("GSKRM · u32"))?
            .try_into()
            .unwrap(),
    ))
}
fn fetch(s: &mut (impl Read + Write), field: Field) -> io::Result<Vec<u8>> {
    exchange(s, Query::Observe(field))
}
fn current(s: &mut (impl Read + Write), t: Target) -> io::Result<Scalar> {
    t.validate()?;
    let n = t.index;
    if t.kind == SetPlcData {
        let ty = u16::from(b'K');
        let data = fetch(s, Field::Plc(ty, n))?;
        let [byte] = super::telemetry::plc_values(&data, ty, n)?;
        return Ok(Scalar::Integer(i32::from(byte)));
    }
    if t.kind.variable() {
        return Ok(
            super::value(&exchange(s, Query::Variable(n))?)?.map_or(Scalar::Empty, Scalar::Float)
        );
    }
    if let Some(column) = t.kind.column() {
        let count = number(&fetch(s, Field::OffsetCount)?)?;
        if u32::from(n) > count {
            return Err(invalid(format!("GSKRM · H/D 1–{count}")));
        }
        let v = f32::from_bits(number(&fetch(s, Field::Offset(n, column))?)?);
        return if v.is_finite() && v.abs() < 1e20 {
            Ok(Scalar::Float(v))
        } else {
            Err(invalid("GSKRM · FLOAT32"))
        };
    }
    let field = if t.kind == SetWormOffset {
        let count = number(&fetch(s, Field::PitchCount)?)?;
        if u32::from(n) >= count {
            return Err(invalid(format!("GSKRM · index < {count}")));
        }
        Field::Pitch(n)
    } else {
        Field::Param(n, t.axis.unwrap())
    };
    Ok(Scalar::Integer(number(&fetch(s, field)?)? as i32))
}
pub fn read(reader: &mut Reader, target: Target) -> io::Result<Scalar> {
    current(&mut reader.socket, target)
}
/// The callback must durably record intent and check authorization immediately
/// before sending. A missing reply must never trigger a second write.
pub fn commit(
    reader: &mut Reader,
    c: Change,
    before_send: impl FnOnce() -> io::Result<()>,
) -> io::Result<Scalar> {
    let mdi = super::model_name(reader.model.as_bytes()).is_ok();
    if !mdi && !c.target.kind.parameter() {
        return Err(invalid("GSKRM · SetParamValue / SetParamBitValue"));
    }
    apply(&mut reader.socket, c, mdi, before_send)
}
fn apply(
    s: &mut (impl Read + Write),
    c: Change,
    mdi: bool,
    before_send: impl FnOnce() -> io::Result<()>,
) -> io::Result<Scalar> {
    let access = fetch(s, Field::Access)?;
    if !matches!(access.as_slice(), [2] | [2, _]) {
        return Err(invalid("GSKRM · GetRMPurview ≠ 2"));
    }
    if c.target.kind != SetPlcData && current(s, c.target)? != c.original {
        return Err(invalid("GSKRM · stale"));
    }
    let emergency = match fetch(s, Field::Emergency) {
        Ok(b) => number(&b)? != 0,
        Err(e) if mdi && e.kind() == io::ErrorKind::Unsupported => false,
        Err(e) => return Err(e),
    };
    if emergency || number(&fetch(s, Field::Alarms)?)? != 0 {
        return Err(invalid("GSKRM · EMG / ALM"));
    }
    if number(&fetch(s, Field::State)?)? != 1 {
        return Err(invalid("GSKRM · STOP"));
    }
    // K is a full-byte write. Recheck all eight bits as late as possible.
    if c.target.kind == SetPlcData && current(s, c.target)? != c.original {
        return Err(invalid("GSKRM · stale"));
    }
    before_send()?;
    exchange(s, Query::DataWrite(&c))?;
    current(s, c.target)
}
