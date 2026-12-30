//! The table of a Shapefile (dBASE): columns of fixed width, one row for each shape.
//! Read here, since text comes as UTF-8 or in the Western encoding of older files,
//! which the `shapefile` crate's reader does not tell apart.

/// A column's name, its type and its place in a row.
struct Column {
    name: String,
    kind: u8,
    start: usize,
    length: usize,
}

/// A value of the table.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Cell {
    Text(String),
    Number(f64),
}

pub(super) struct Table<'a> {
    columns: Vec<Column>,
    rows: &'a [u8],
    row_length: usize,
}

const HEADER: usize = 32;
const COLUMN: usize = 32;
/// Ends the list of columns.
const END: u8 = 0x0d;

/// UTF-8 where it is, else as Latin-1.
fn text(bytes: &[u8]) -> String {
    let text = match std::str::from_utf8(bytes) {
        Ok(text) => text.to_owned(),
        Err(_) => bytes.iter().map(|&byte| char::from(byte)).collect(),
    };
    text.trim_matches(|c: char| c == '\0' || c.is_whitespace())
        .to_owned()
}

impl<'a> Table<'a> {
    /// The table in `bytes`; `None` when it is none.
    pub(super) fn new(bytes: &'a [u8]) -> Option<Self> {
        let short = |at: usize| {
            let pair = bytes.get(at..at + 2)?;
            Some(usize::from(u16::from_le_bytes([pair[0], pair[1]])))
        };
        let (header_length, row_length) = (short(8)?, short(10)?);
        let mut columns = Vec::new();
        // The first byte of a row marks a deleted one.
        let mut start = 1;
        for column in bytes.get(HEADER..header_length)?.chunks_exact(COLUMN) {
            if column[0] == END {
                break;
            }
            let name = column[..11].split(|&byte| byte == 0).next()?;
            let length = usize::from(column[16]);
            columns.push(Column {
                name: text(name),
                kind: column[11].to_ascii_uppercase(),
                start,
                length,
            });
            start += length;
        }
        (start <= row_length).then(|| Self {
            columns,
            rows: &bytes[header_length..],
            row_length,
        })
    }

    /// The filled cells of row `index`, by their columns.
    pub(super) fn row(&self, index: usize) -> Vec<(&str, Cell)> {
        let Some(row) = index
            .checked_mul(self.row_length)
            .and_then(|start| self.rows.get(start..start + self.row_length))
        else {
            return Vec::new();
        };
        (self.columns.iter())
            .filter_map(|column| {
                let value = &row[column.start..column.start + column.length];
                Some((column.name.as_str(), cell(column.kind, value)?))
            })
            .collect()
    }
}

fn cell(kind: u8, value: &[u8]) -> Option<Cell> {
    // Numbers in the machine's own form, from newer programs.
    match (kind, value) {
        (b'I', &[a, b, c, d]) => {
            return Some(Cell::Number(i32::from_le_bytes([a, b, c, d]).into()));
        }
        (b'I' | b'M' | b'G' | b'B' | b'P' | b'T' | b'@' | b'O' | b'0', _) => return None,
        _ => {}
    }
    let value = text(value);
    if value.is_empty() {
        return None;
    }
    Some(match kind {
        // Stars fill a number that did not fit its column.
        b'N' | b'F' => Cell::Number(value.parse().ok().filter(|n: &f64| n.is_finite())?),
        b'L' => Cell::Text(
            match value.as_str() {
                "T" | "t" | "Y" | "y" => "true",
                "F" | "f" | "N" | "n" => "false",
                _ => return None,
            }
            .into(),
        ),
        // YYYYMMDD
        b'D' if value.len() == 8 && value.is_ascii() => {
            Cell::Text(format!("{}-{}-{}", &value[..4], &value[4..6], &value[6..]))
        }
        _ => Cell::Text(value),
    })
}

/// A table for tests: its columns (name, type, length) and rows of text.
#[cfg(test)]
pub(super) fn table(columns: &[(&str, u8, u8)], rows: &[&[&[u8]]]) -> Vec<u8> {
    let header = HEADER + COLUMN * columns.len() + 1;
    let row: usize = 1 + columns
        .iter()
        .map(|(_, _, length)| usize::from(*length))
        .sum::<usize>();
    let mut out = vec![0u8; HEADER];
    out[0] = 3;
    out[4..8].copy_from_slice(&(rows.len() as u32).to_le_bytes());
    out[8..10].copy_from_slice(&(header as u16).to_le_bytes());
    out[10..12].copy_from_slice(&(row as u16).to_le_bytes());
    for (name, kind, length) in columns {
        let mut column = [0u8; COLUMN];
        column[..name.len()].copy_from_slice(name.as_bytes());
        column[11] = *kind;
        column[16] = *length;
        out.extend(column);
    }
    out.push(END);
    for cells in rows {
        out.push(b' ');
        for ((_, _, length), cell) in columns.iter().zip(*cells) {
            let mut value = cell.to_vec();
            value.resize(usize::from(*length), b' ');
            out.extend(value);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_table_gives_its_cells_in_either_encoding() {
        let bytes = table(
            &[
                ("NAME", b'C', 12),
                ("EINW", b'N', 8),
                ("SEIT", b'D', 8),
                ("OK", b'L', 1),
            ],
            &[
                &["Jülich".as_bytes(), b"33000", b"19700101", b"T"],
                &[b"K\xf6ln", b"********", b"", b"?"],
            ],
        );
        let table = Table::new(&bytes).unwrap();
        assert_eq!(
            table.row(0),
            [
                ("NAME", Cell::Text("Jülich".into())),
                ("EINW", Cell::Number(33_000.0)),
                ("SEIT", Cell::Text("1970-01-01".into())),
                ("OK", Cell::Text("true".into())),
            ]
        );
        assert_eq!(table.row(1), [("NAME", Cell::Text("Köln".into()))]);
        assert!(table.row(2).is_empty());
        // Cut short anywhere it is no table, or one with fewer rows.
        for length in 0..bytes.len() {
            if let Some(table) = Table::new(&bytes[..length]) {
                let _ = (table.row(0), table.row(1));
            }
        }
    }
}
