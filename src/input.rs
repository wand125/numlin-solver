use rowscan_dfs::Puzzle;
use std::collections::HashMap;

#[derive(Clone, Debug)]
pub struct Board {
    pub(crate) puzzle: Puzzle,
    labels: Vec<String>,
}

/// Also used to pass dense pair numbers to the SAT engine.
pub(crate) fn encode_url(
    width: usize,
    height: usize,
    cells: impl IntoIterator<Item = u16>,
) -> String {
    let mut data = String::new();
    let mut blanks = 0usize;
    for cell in cells {
        if cell == 0 {
            blanks += 1;
            if blanks == 20 {
                data.push('z');
                blanks = 0;
            }
        } else {
            if blanks > 0 {
                data.push(char::from_digit((15 + blanks) as u32, 36).unwrap());
                blanks = 0;
            }
            match cell {
                1..=15 => data.push_str(&format!("{cell:x}")),
                16..=255 => data.push_str(&format!("-{cell:02x}")),
                _ => data.push_str(&format!("+{cell:03x}")),
            }
        }
    }
    if blanks > 0 {
        data.push(char::from_digit((15 + blanks) as u32, 36).unwrap());
    }
    format!("https://puzz.link/p?numlin/{width}/{height}/{data}")
}

impl Board {
    pub fn width(&self) -> usize {
        self.puzzle.width
    }

    pub fn height(&self) -> usize {
        self.puzzle.height
    }

    /// Validate the edge masks and return dense pair IDs in row-major order.
    /// Zero denotes an unused cell. IDs follow the first occurrence of a clue.
    pub fn pair_ids(&self, links: &[u8]) -> Result<Vec<u16>, String> {
        crate::links::pair_ids(&self.puzzle, links)
    }

    pub fn empty(width: usize, height: usize) -> Result<Self, String> {
        if !(1..=64).contains(&width) || !(1..=64).contains(&height) {
            return Err("幅と高さは 1〜64".into());
        }
        Self::from_cells(width, height, vec![String::new(); width * height])
    }

    fn from_cells(width: usize, height: usize, values: Vec<String>) -> Result<Self, String> {
        if !(1..=64).contains(&width)
            || !(1..=64).contains(&height)
            || values.len() != width * height
        {
            return Err("幅と高さは 1〜64".into());
        }
        let mut ids = HashMap::new();
        let mut labels = Vec::new();
        let mut cells = Vec::with_capacity(values.len());
        for value in values {
            if value.is_empty() || value == "." {
                cells.push(0);
                continue;
            }
            let value = if value.bytes().all(|b| b.is_ascii_digit()) {
                let number = value.parse::<u16>().map_err(|_| "数字は 1〜4095")?;
                if !(1..=4095).contains(&number) {
                    return Err("数字は 1〜4095".into());
                }
                number.to_string()
            } else if value.len() == 1 && value.as_bytes()[0].is_ascii_alphabetic() {
                value
            } else {
                return Err("不正なマスです".into());
            };
            let next = labels.len() as u16 + 1;
            let id = *ids.entry(value.clone()).or_insert_with(|| {
                labels.push(value);
                next
            });
            cells.push(id);
        }
        Ok(Self {
            puzzle: Puzzle {
                width,
                height,
                pairs: labels.len(),
                cells,
            },
            labels,
        })
    }

    pub fn label(&self, index: usize) -> &str {
        let pair = self.puzzle.cells[index];
        if pair == 0 {
            ""
        } else {
            &self.labels[pair as usize - 1]
        }
    }

    pub fn set_label(&mut self, index: usize, value: String) -> Result<(), String> {
        if index >= self.puzzle.cells.len() {
            return Err("Cell index outside board".into());
        }
        let mut cells: Vec<_> = (0..self.puzzle.cells.len())
            .map(|i| self.label(i).to_owned())
            .collect();
        cells[index] = value;
        *self = Self::from_cells(self.puzzle.width, self.puzzle.height, cells)?;
        Ok(())
    }

    pub fn validate(&self) -> Result<(), String> {
        let mut counts = vec![0; self.labels.len()];
        for &pair in &self.puzzle.cells {
            if pair != 0 {
                counts[pair as usize - 1] += 1;
            }
        }
        if counts.is_empty() || counts.iter().any(|&n| n != 2) {
            return Err("各数字をちょうど 2 個配置してください（最低 1 組）".into());
        }
        if counts.len() > 254 {
            return Err("数字のペアは最大 254 組".into());
        }
        Ok(())
    }

    pub fn parse(input: &str) -> Result<Self, String> {
        let board = Self::parse_draft(input)?;
        board.validate()?;
        Ok(board)
    }

    /// Drafts may be empty or contain unmatched clues; only Solve requires pairs.
    pub fn parse_draft(input: &str) -> Result<Self, String> {
        let input = input.trim_start_matches('\u{feff}');
        let legacy_input = input.trim();
        if input.is_empty() {
            return Err("入力が空です".into());
        }
        if let Some(encoded) = legacy_input
            .strip_prefix("https://puzz.link/p?numlin/")
            .or_else(|| legacy_input.strip_prefix("p?numlin/"))
        {
            let fields: Vec<_> = encoded.split('/').collect();
            if fields.len() != 3 {
                return Err("URL は幅/高さ/ヒントの形式で入力してください".into());
            }
            let width: usize = fields[0].parse().map_err(|_| "幅が不正です")?;
            let height: usize = fields[1].parse().map_err(|_| "高さが不正です")?;
            if !(1..=64).contains(&width) || !(1..=64).contains(&height) {
                return Err("幅と高さは 1〜64".into());
            }
            let hints = fields[2].as_bytes();
            let mut cells = Vec::new();
            let mut i = 0;
            while i < hints.len() {
                let b = hints[i];
                i += 1;
                match b {
                    b'g'..=b'z' => cells.resize(cells.len() + usize::from(b - b'f'), String::new()),
                    b'-' | b'+' => {
                        let len = if b == b'-' { 2 } else { 3 };
                        let digits = hints
                            .get(i..i + len)
                            .ok_or("URL の複数桁の数字が不正です")?;
                        if !digits.iter().all(u8::is_ascii_hexdigit) {
                            return Err("URL の複数桁の数字が不正です".into());
                        }
                        let number =
                            u16::from_str_radix(std::str::from_utf8(digits).unwrap(), 16).unwrap();
                        if number < 16 {
                            return Err("URL の拡張数字は 16 以上です".into());
                        }
                        cells.push(number.to_string());
                        i += len;
                    }
                    b'1'..=b'9' | b'a'..=b'f' => {
                        cells.push(char::from(b).to_digit(16).unwrap().to_string())
                    }
                    _ => return Err("URL の数字が不正です".into()),
                }
                if cells.len() > width * height {
                    return Err("ヒントが盤面を超えています".into());
                }
            }
            Self::from_cells(width, height, cells)
        } else if !legacy_input.starts_with('-') {
            Self::parse_nikoli(input)
        } else {
            let rows: Vec<_> = legacy_input
                .lines()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .collect();
            if rows.len() < 3
                || rows[0].is_empty()
                || !rows[0].bytes().all(|b| b == b'-')
                || rows.last() != Some(&rows[0])
            {
                return Err("上下を同じ数の - で囲んでください".into());
            }
            let width = rows[0].len();
            let height = rows.len() - 2;
            let mut cells = Vec::new();
            for row in &rows[1..rows.len() - 1] {
                let values: Vec<String> = if width == 1 || row.chars().any(char::is_whitespace) {
                    row.split_whitespace().map(str::to_owned).collect()
                } else {
                    row.chars().map(|c| c.to_string()).collect()
                };
                if values.len() != width {
                    return Err(
                        "行の幅が一致しません（複数桁の数字は空白で区切ってください）".into(),
                    );
                }
                cells.extend(values);
            }
            Self::from_cells(width, height, cells)
        }
    }

    /// In Nikoli text, a comma introduces exactly two digits. Braces extend
    /// that notation to larger labels without making adjacent cells ambiguous.
    pub fn parse_nikoli(input: &str) -> Result<Self, String> {
        let mut cells = Vec::new();
        let mut width = None;
        let mut height = 0;
        let mut has_blanks = false;
        for (line, row) in input.lines().enumerate() {
            let error = |message: &str| format!("{} 行目: {message}", line + 1);
            let bytes = row.as_bytes();
            let mut x = 0;
            let mut i = 0;
            while i < bytes.len() {
                let value = match bytes[i] {
                    b'.' => {
                        has_blanks = true;
                        i += 1;
                        String::new()
                    }
                    b'1'..=b'9' => {
                        let value = char::from(bytes[i]).to_string();
                        i += 1;
                        value
                    }
                    b',' => {
                        i += 1;
                        let digits = if bytes.get(i) == Some(&b'{') {
                            i += 1;
                            let start = i;
                            while bytes.get(i).is_some_and(u8::is_ascii_digit) {
                                i += 1;
                            }
                            if bytes.get(i) != Some(&b'}') {
                                return Err(error("複数桁の数字を閉じる } がありません"));
                            }
                            let digits = &row[start..i];
                            i += 1;
                            digits
                        } else {
                            let digits = bytes
                                .get(i..i + 2)
                                .filter(|digits| digits.iter().all(u8::is_ascii_digit))
                                .ok_or_else(|| error("カンマの後には 2 桁の数字が必要です"))?;
                            i += 2;
                            std::str::from_utf8(digits).unwrap()
                        };
                        let number = digits
                            .parse::<u16>()
                            .ok()
                            .filter(|n| (10..=4095).contains(n))
                            .ok_or_else(|| error("カンマの後の数字は 10〜4095 です"))?;
                        number.to_string()
                    }
                    _ => return Err(error("数字・カンマ・空マスの . 以外が含まれています")),
                };
                cells.push(value);
                x += 1;
                if x > 64 {
                    return Err(error("幅は 1〜64 です"));
                }
            }
            if x == 0 || width.is_some_and(|width| width != x) {
                return Err(error("行の幅が一致しません"));
            }
            width = Some(x);
            height += 1;
            if height > 64 {
                return Err(error("高さは 1〜64 です"));
            }
        }
        let width = width.ok_or("入力が空です")?;
        if !has_blanks {
            let mut endpoints: std::collections::BTreeMap<String, Vec<usize>> =
                std::collections::BTreeMap::new();
            for (i, value) in cells.iter().enumerate() {
                let adjacent = crate::links::neighbors(i, width, height)
                    .iter()
                    .filter_map(|&(_, next, _)| next)
                    .filter(|&next| cells[next] == *value)
                    .count();
                let ends = endpoints.entry(value.clone()).or_default();
                if adjacent == 1 {
                    ends.push(i);
                }
            }
            for (value, ends) in &endpoints {
                if ends.len() != 2 {
                    return Err(format!(
                        "数字 {value} の端点はちょうど 2 個必要です（{} 個）",
                        ends.len()
                    ));
                }
            }
            let mut hints = vec![String::new(); cells.len()];
            for (value, ends) in endpoints {
                for i in ends {
                    hints[i] = value.clone();
                }
            }
            cells = hints;
        }
        Self::from_cells(width, height, cells)
    }

    fn format_nikoli(&self, pairs: &[u16]) -> String {
        let numeric: Option<Vec<u16>> =
            self.labels.iter().map(|label| label.parse().ok()).collect();
        pairs
            .chunks(self.puzzle.width)
            .map(|row| {
                row.iter()
                    .map(|&id| {
                        if id == 0 {
                            return ".".into();
                        }
                        // Legacy alphabetic labels use the same dense numbering as URL export.
                        let number = numeric
                            .as_ref()
                            .map_or(id, |values| values[id as usize - 1]);
                        match number {
                            1..=9 => number.to_string(),
                            10..=99 => format!(",{number}"),
                            _ => format!(",{{{number}}}"),
                        }
                    })
                    .collect::<String>()
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    pub fn to_nikoli(&self) -> String {
        self.format_nikoli(&self.puzzle.cells)
    }

    pub fn answer_nikoli(&self, links: &[u8]) -> Result<String, String> {
        Ok(self.format_nikoli(&crate::links::pair_ids(&self.puzzle, links)?))
    }

    pub fn to_url(&self) -> String {
        let numeric: Option<Vec<u16>> = self.labels.iter().map(|s| s.parse().ok()).collect();
        encode_url(
            self.puzzle.width,
            self.puzzle.height,
            self.puzzle.cells.iter().map(|&id| {
                if id == 0 {
                    0
                } else {
                    numeric
                        .as_ref()
                        .map_or(id, |values| values[id as usize - 1])
                }
            }),
        )
    }

    pub fn to_text(&self) -> String {
        let spaced = self.labels.iter().any(|label| label.len() > 1);
        let frame = "-".repeat(self.puzzle.width);
        let mut rows = vec![frame.clone()];
        for y in 0..self.puzzle.height {
            rows.push(
                (0..self.puzzle.width)
                    .map(|x| {
                        let label = self.label(y * self.puzzle.width + x);
                        if label.is_empty() {
                            "."
                        } else {
                            label
                        }
                    })
                    .collect::<Vec<_>>()
                    .join(if spaced { " " } else { "" }),
            );
        }
        rows.push(frame);
        rows.join("\n")
    }

    pub fn answer_text(&self, links: &[u8]) -> Result<String, String> {
        self.pair_ids(links)?;
        const GLYPHS: [char; 16] = [
            ' ', '│', '─', '└', '│', '│', '┌', '├', '─', '┘', '─', '┴', '┐', '┤', '┬', '┼',
        ];
        let width = self.labels.iter().map(String::len).max().unwrap_or(1);
        Ok((0..self.puzzle.height)
            .map(|y| {
                (0..self.puzzle.width)
                    .map(|x| {
                        let i = y * self.puzzle.width + x;
                        let label = self.label(i);
                        let value = if label.is_empty() {
                            GLYPHS[links[i] as usize].to_string()
                        } else {
                            label.to_owned()
                        };
                        format!("{value:>width$}")
                    })
                    .collect::<Vec<_>>()
                    .join(" ")
            })
            .collect::<Vec<_>>()
            .join("\n"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nikoli_roundtrips_numeric_drafts_and_answers() {
        let mut board = Board::empty(4, 3).unwrap();
        for (index, value) in [
            (0, "10"),
            (3, "10"),
            (4, "2"),
            (7, "2"),
            (8, "4095"),
            (11, "4095"),
        ] {
            board.set_label(index, value.into()).unwrap();
        }
        assert_eq!(board.to_nikoli(), ",10..,10\n2..2\n,{4095}..,{4095}");
        let other = Board::parse(&board.to_nikoli()).unwrap();
        assert_eq!(other.puzzle, board.puzzle);
        assert_eq!(other.labels, board.labels);
        let answer = board
            .answer_nikoli(&[2, 10, 10, 8, 2, 10, 10, 8, 2, 10, 10, 8])
            .unwrap();
        let other = Board::parse(&answer).unwrap();
        assert_eq!(other.to_nikoli(), board.to_nikoli());
        let sparse = Board::parse("1.1\n...").unwrap();
        assert_eq!(
            sparse.answer_nikoli(&[2, 10, 8, 0, 0, 0]).unwrap(),
            "111\n..."
        );
        assert!(sparse.answer_nikoli(&[0; 6]).is_err());
        assert_eq!(
            Board::parse_draft("...\n...").unwrap().to_nikoli(),
            "...\n..."
        );
    }

    #[test]
    fn nikoli_extracts_endpoints_and_reads_adjacent_two_digit_cells() {
        let board = Board::parse("112\n,10,102\n332").unwrap();
        assert_eq!((board.puzzle.width, board.puzzle.height), (3, 3));
        assert_eq!(board.to_nikoli(), "112\n,10,10.\n332");
        let other = Board::parse("111\n222\n333").unwrap();
        assert_eq!(other.to_nikoli(), "1.1\n2.2\n3.3");
        // A bent path has two endpoints as well.
        assert_eq!(
            Board::parse("111\n221\n221").unwrap_err(),
            "数字 2 の端点はちょうど 2 個必要です（0 個）"
        );
        assert!(Board::parse("11\n11").is_err());
        assert!(Board::parse("12\n21").is_err());
        // A dotted board is already a problem, including incomplete editor drafts.
        assert_eq!(Board::parse_draft("1..\n...").unwrap().label(0), "1");
        assert!(Board::parse("1..\n...").is_err());
    }

    #[test]
    fn nikoli_errors_include_the_line_number() {
        for (text, line) in [
            ("1.1\n..", 2),
            ("1.1\n. x", 2),
            ("1.1\n.0.", 2),
            ("...\n,1", 2),
            ("...\n,09.", 2),
            ("...\n,{4096}..", 2),
            ("...\n,{123..", 2),
            ("...\n\n...", 2),
            ("...\n.é.", 2),
            ("...\n\n", 2),
        ] {
            assert!(
                Board::parse_draft(text)
                    .unwrap_err()
                    .starts_with(&format!("{line} 行目:")),
                "{text:?}"
            );
        }
        assert_eq!(
            Board::parse_draft("\u{feff}1.1\r\n2.2\r\n3.3\r\n")
                .unwrap()
                .to_nikoli(),
            "1.1\n2.2\n3.3"
        );
    }

    #[test]
    fn preserves_text_clue_symbols() {
        let board = Board::parse("---\nZ.Z\n7.7\na.a\n---").unwrap();
        assert_eq!(board.labels, ["Z", "7", "a"]);
        assert_eq!(board.puzzle.cells, [1, 0, 1, 2, 0, 2, 3, 0, 3]);
        assert_eq!(Board::parse(&board.to_url()).unwrap().puzzle, board.puzzle);
    }

    #[test]
    fn draft_and_multi_digit_roundtrips() {
        for (width, height) in [(1, 3), (2, 2), (64, 64), (3, 4)] {
            let mut board = Board::empty(width, height).unwrap();
            for label in ["", "1", "15", "16", "255", "256", "4095"] {
                board.set_label(0, label.into()).unwrap();
                for input in [board.to_url(), board.to_text()] {
                    let other = Board::parse_draft(&input).unwrap();
                    assert_eq!(other.puzzle, board.puzzle);
                    assert_eq!(other.labels, board.labels);
                }
            }
        }
        assert!(Board::empty(0, 2).is_err());
        assert!(Board::empty(65, 2).is_err());
        assert!(Board::parse("--\n..\n..\n--").is_err());
        assert!(Board::parse_draft("--\n4096 .\n. .\n--").is_err());
        assert!(Board::parse_draft("p?numlin/2/2/zz").is_err());
        assert!(Board::parse_draft("p?numlin/2/2/+f").is_err());
    }

    #[test]
    fn preserves_url_numeric_labels() {
        let board = Board::parse("p?numlin/3/3/aga2g23g3").unwrap();
        assert_eq!(board.labels, ["10", "2", "3"]);
        assert_eq!(board.puzzle.cells, [1, 0, 1, 2, 0, 2, 3, 0, 3]);
        assert_eq!(Board::parse(&board.to_text()).unwrap().labels, board.labels);
        assert_eq!(
            board.answer_text(&[2, 10, 8, 2, 10, 8, 2, 10, 8]).unwrap(),
            "10  ─ 10\n 2  ─  2\n 3  ─  3"
        );
    }
    #[test]
    fn solver_pair_limit_is_checked_before_search() {
        let valid = encode_url(64, 8, (1..=254).chain(1..=254).chain([0; 4]));
        assert!(Board::parse(&valid).is_ok());
        let draft = encode_url(64, 8, (1..=256).chain(1..=256));
        assert!(Board::parse_draft(&draft).is_ok());
        assert!(Board::parse(&draft).unwrap_err().contains("254"));
    }
}
