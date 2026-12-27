use std::{
    io::Read,
    path::{Path, PathBuf},
};

#[derive(Default)]
pub struct Node {
    pub label: String,
    pub source: Option<PathBuf>,
    pub path: Option<PathBuf>,
    pub level: usize,
    pub open: bool,
    pub size: String,
    pub date: String,
}

pub fn decode(bytes: &[u8]) -> String {
    encoding_rs::WINDOWS_1251.decode(bytes).0.into_owned()
}

fn parse(data: &mut &[u8], level: usize, out: &mut Vec<Node>) -> Option<()> {
    if level > 32 {
        return None;
    }
    let count = u32::from_le_bytes(data.split_off(..4)?.try_into().ok()?);
    let start = out.len();
    let mut folders = Vec::new();
    for _ in 0..count {
        if out.len() >= 20000 {
            return None;
        }
        let &[kind, len] = data.split_off(..2)?.first_chunk::<2>()?;
        let label = decode(data.split_off(..len as usize)?);
        match kind {
            1 => {
                let path = PathBuf::from(label);
                let label = path.file_name()?.to_string_lossy().into_owned();
                out.push(Node {
                    label,
                    path: Some(path),
                    level,
                    ..Default::default()
                });
            }
            2 => {
                let first = out.len();
                data.split_off(..4)?;
                out.push(Node {
                    label,
                    level,
                    ..Default::default()
                });
                parse(data, level + 1, out)?;
                folders.push(out.split_off(first));
            }
            _ => return None,
        }
    }
    // GSK inserts subfolders at the front but appends files.
    if !folders.is_empty() {
        let files = out.split_off(start);
        out.extend(folders.into_iter().rev().flatten());
        out.extend(files);
    }
    Some(())
}
impl Node {
    pub fn refresh(&mut self) {
        let Some(path) = &self.path else { return };
        if let Ok(meta) = path.metadata() {
            let bytes = meta.len();
            self.size = if bytes < 1024 {
                format!("{bytes} Byte")
            } else if bytes < 1048576 {
                format!("{bytes} Byte ({:.2} KB)", bytes as f64 / 1024.)
            } else {
                format!("{bytes} Byte ({:.2} MB)", bytes as f64 / 1048576.)
            };
            self.date = meta
                .modified()
                .map(|t| {
                    chrono::DateTime::<chrono::Local>::from(t)
                        .format("%Y-%m-%d  %H:%M:%S")
                        .to_string()
                })
                .unwrap_or_default();
        } else {
            self.size = "—".into();
            self.date.clear()
        }
    }
}
pub fn load(path: &Path) -> Option<Vec<Node>> {
    let mut bytes = Vec::new();
    std::fs::File::open(path)
        .ok()?
        .take(8 * 1024 * 1024)
        .read_to_end(&mut bytes)
        .ok()?;
    if bytes.get(..4)? != b"NCPJ" {
        return None;
    }
    let mut label = decode(bytes.get(16..48)?.split(|b| *b == 0).next()?);
    if label.is_empty() {
        label = path.file_stem()?.to_string_lossy().into_owned()
    }
    if bytes.get(12..16)? == [4, 0, 0, 0] {
        label.push_str("(980MDc)")
    }
    let mut nodes = vec![Node {
        label,
        source: Some(path.to_owned()),
        level: 1,
        ..Default::default()
    }];
    let mut data = bytes.get(48..)?;
    parse(&mut data, 2, &mut nodes)?;
    if !data.is_empty() {
        return None;
    }
    Some(nodes)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn label_and_folder_order_follow_workspace() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("CNC.ncp");
        let mut bytes = vec![0; 48];
        bytes[..4].copy_from_slice(b"NCPJ");
        bytes[12] = 4;
        bytes[16..18].copy_from_slice(b"G3");
        bytes.extend(2u32.to_le_bytes());
        for folder in ["System Files", "Part Programs"] {
            bytes.extend([2, folder.len() as u8]);
            bytes.extend(folder.as_bytes());
            bytes.extend([0; 8]);
        }
        std::fs::write(&path, bytes).unwrap();
        let tree = load(&path).unwrap();
        assert_eq!(
            tree.iter().map(|n| n.label.as_str()).collect::<Vec<_>>(),
            ["G3(980MDc)", "Part Programs", "System Files"]
        );
        assert_eq!(tree[0].source.as_ref(), Some(&path));
    }
    #[test]
    fn workspace_size_and_date() {
        let file = tempfile::NamedTempFile::new().unwrap();
        file.as_file().set_len(9067).unwrap();
        let mut node = Node {
            path: Some(file.path().to_owned()),
            ..Default::default()
        };
        node.refresh();
        assert_eq!(node.size, "9067 Byte (8.85 KB)");
        assert_eq!(node.date.len(), 20);
        assert_eq!(&node.date[10..12], "  ");
    }
}
