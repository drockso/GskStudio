//! Symbol tables of GSKLadder LD2 1.4 files. The PLC program, initial
//! register image and alarm messages are separate sections, not symbols.
use crate::{MachineDir, device, i18n::tr, transfer};
use gsk::client::{Client, Config};
use std::collections::BTreeMap;

const HEADER: u16 = 56;

#[derive(Clone, Debug, Default)]
pub struct Ladder {
    pub path: String,
    pub bits: BTreeMap<(u16, u8), Symbol>,
    pub bytes: BTreeMap<u16, Symbol>,
}

#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize)]
pub struct Symbol {
    pub code: String,
    pub description: String,
}

impl Symbol {
    pub fn text(&self) -> String {
        match (self.code.is_empty(), self.description.is_empty()) {
            (true, _) => self.description.clone(),
            (_, true) => self.code.clone(),
            _ => format!("{} · {}", self.code, self.description),
        }
    }
}

fn invalid() -> String {
    format!("LD2 · {}", tr("Неизвестный формат"))
}

fn bounds(header: &[u8]) -> Result<std::ops::Range<usize>, String> {
    let word = |i| gsk::wire::u32_at(header, i).map_err(|_| invalid());
    if header.len() < HEADER as usize
        || word(0)? != 0xeee1
        || word(4)? != 0x00010004
        || word(8)? != u32::from(HEADER)
    {
        return Err(invalid());
    }
    let start = word(24)? as usize;
    let end = word(28)? as usize;
    if start < HEADER as usize || start > end || end > word(12)? as usize {
        return Err(invalid());
    }
    Ok(start..end)
}

struct Table<'a>(&'a [u8]);
impl<'a> Table<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8], String> {
        let (part, rest) = self.0.split_at_checked(n).ok_or_else(invalid)?;
        self.0 = rest;
        Ok(part)
    }
    fn byte(&mut self) -> Result<u8, String> {
        Ok(self.take(1)?[0])
    }
    fn string(&mut self) -> Result<String, String> {
        let n = self.byte()? as usize;
        let bytes: Vec<u8> = self.take(n)?.iter().map(|b| !b).collect();
        let text = encoding_rs::GBK
            .decode_without_bom_handling_and_without_replacement(&bytes)
            .ok_or_else(invalid)?;
        Ok(text.split_whitespace().collect::<Vec<_>>().join(" "))
    }
}

fn parse(path: String, bytes: &[u8]) -> Result<Ladder, String> {
    let mut ld = Ladder {
        path,
        ..Default::default()
    };
    let mut t = Table(bytes.get(bounds(bytes)?).ok_or_else(invalid)?);
    if t.0.is_empty() {
        return Ok(ld);
    }
    for _ in 0..t.byte()? {
        let _flags = t.byte()?;
        let _table_name = t.string()?;
        for _ in 0..t.byte()? {
            let address = t.take(4)?;
            let index = u16::from_le_bytes([address[0], address[1]]);
            let bit = address[2];
            let kind = address[3];
            let code = t.string()?;
            let description = t.string()?;
            if index >= 80 || (code.is_empty() && description.is_empty()) {
                continue;
            }
            // A whole-byte K record (0x4b) may precede K[n].0 (0xcb).
            // Do not mistake the byte title for the description of bit zero.
            let symbol = Symbol { code, description };
            let previous = match kind {
                0xcb if bit < 8 => ld.bits.insert((index, bit), symbol.clone()),
                0xcb => return Err(invalid()),
                0x4b => ld.bytes.insert(index, symbol.clone()),
                _ => continue,
            };
            if previous.is_some_and(|s| s != symbol) {
                return Err(invalid());
            }
        }
    }
    if !t.0.is_empty() {
        return Err(invalid());
    }
    Ok(ld)
}

pub fn active(cfg: Config) -> Result<Ladder, String> {
    let _turn = device::enter(cfg.address);
    let mut client = Client::connect(cfg).map_err(transfer::error)?;
    let path = client.running_ladder().map_err(transfer::error)?;
    let name = path.rsplit('/').next().unwrap_or_default();
    if !name.to_ascii_lowercase().ends_with(".ld2")
        || MachineDir::Ladder.read_path(name).as_deref() != Some(path.as_str())
    {
        return Err(invalid());
    }
    let bytes = client
        .receive_prefix(&path, HEADER, |header| {
            bounds(header)
                .map(|range| range.end)
                .map_err(gsk::Error::Invalid)
        })
        .map_err(|e| transfer::read_error(&path, e))?;
    if client.running_ladder().map_err(transfer::error)? != path {
        return Err(tr("Активная схема изменилась. Повторите чтение.").into());
    }
    parse(path, &bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn file() -> Vec<u8> {
        let mut bytes = vec![0; 56];
        let text = |s: &str| {
            let (b, _, _) = encoding_rs::GBK.encode(s);
            let mut out = vec![b.len() as u8];
            out.extend(b.iter().map(|v| !v));
            out
        };
        bytes.extend([2, 1, 0, 1, 10, 0, 0, 0x4b, 0]);
        bytes.extend(text("K10"));
        bytes.extend([1, 0, 3, 10, 0, 0, 0xcb]);
        bytes.extend(text("RESB"));
        bytes.extend(text("自动方式"));
        bytes.extend([10, 0, 1, 0xcb, 0, 0, 10, 0, 2, 0xd8, 0]);
        bytes.extend(text("Input"));
        let end = bytes.len() as u32;
        for (i, num) in [
            (0, 0xeee1u32),
            (4, 0x10004),
            (8, 56),
            (12, end + 10),
            (24, 56),
            (28, end),
        ] {
            bytes[i..i + 4].copy_from_slice(&num.to_le_bytes());
        }
        bytes
    }
    #[test]
    fn separate_byte_and_bit_across_tables() {
        let b = file();
        let l = parse(String::new(), &b).unwrap();
        assert_eq!(l.bytes[&10].description, "K10");
        assert_eq!(l.bits.len(), 1);
        assert_eq!(l.bits[&(10, 0)].text(), "RESB · 自动方式");
        let mut p = crate::plc::Panel::default();
        for (q, mask) in [
            ("K0010", 255),
            ("10.2", 4),
            ("K10.7", 128),
            ("resb", 1),
            ("自动", 1),
            ("11", 0),
            ("1", 0),
            ("K10.8", 0),
        ] {
            p.query = q.into();
            assert_eq!(p.visible_bits(10, 0, Some(&l)), mask, "{q}");
        }
        p.query.clear();
        p.nonzero = true;
        assert_eq!(p.visible_bits(10, 0x81, Some(&l)), 0x81);
    }

    #[test]
    fn damaged_table_returns_no_partial_labels() {
        let b = file();
        for len in 0..b.len() {
            assert!(parse(String::new(), &b[..len]).is_err());
        }
        for i in [0, 4, 8, 24, 28, 56, 58] {
            let mut broken = b.clone();
            broken[i] = 255;
            assert!(parse(String::new(), &broken).is_err());
        }
        let mut broken = b.clone();
        let at = broken.iter().position(|&v| v == 0xcb).unwrap();
        broken[at - 1] = 8;
        assert!(parse(String::new(), &broken).is_err());
    }

    #[test]
    #[ignore = "Set GSK_LD2_DIR to an offline sample directory"]
    fn inspect_ld2_files() {
        let mut count = 0;
        for entry in std::fs::read_dir(std::env::var_os("GSK_LD2_DIR").unwrap()).unwrap() {
            let path = entry.unwrap().path();
            if !path
                .extension()
                .is_some_and(|s| s.eq_ignore_ascii_case("ld2"))
            {
                continue;
            }
            let b = std::fs::read(&path).unwrap();
            let end = bounds(&b).unwrap().end;
            let l = parse(path.display().to_string(), &b[..end]).unwrap();
            println!(
                "{}: {end} bytes, {} K symbols, first: {:?}",
                l.path,
                l.bits.len(),
                l.bits.first_key_value()
            );
            count += 1;
        }
        assert!(count > 0);
    }
}
