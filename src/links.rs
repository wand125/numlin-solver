use rowscan_dfs::Puzzle;

/// Masks are in original row order: up=1, right=2, down=4, left=8.
pub fn neighbors(index: usize, width: usize, height: usize) -> [(u8, Option<usize>, u8); 4] {
    let x = index % width;
    let y = index / width;
    [
        (1, (y > 0).then(|| index - width), 4),
        (2, (x + 1 < width).then_some(index + 1), 8),
        (4, (y + 1 < height).then_some(index + width), 1),
        (8, (x > 0).then(|| index - 1), 2),
    ]
}

/// Validate topology and assign every used cell its clue-pair color ID.
pub fn pair_ids(puzzle: &Puzzle, links: &[u8]) -> Result<Vec<u16>, String> {
    if links.len() != puzzle.cells.len() {
        return Err("Invalid answer length".into());
    }
    for (i, &mask) in links.iter().enumerate() {
        let degree = mask.count_ones();
        if mask > 15
            || (puzzle.cells[i] != 0 && degree != 1)
            || (puzzle.cells[i] == 0 && degree != 0 && degree != 2)
        {
            return Err("Invalid answer cell degree".into());
        }
        for (bit, next, opposite) in neighbors(i, puzzle.width, puzzle.height) {
            if mask & bit != 0 && next.is_none_or(|j| links[j] & opposite == 0) {
                return Err("Answer contains a nonreciprocal or out-of-bounds edge".into());
            }
        }
    }
    let mut colors = vec![0; links.len()];
    for (seed, &pair) in puzzle.cells.iter().enumerate() {
        if pair == 0 || colors[seed] != 0 {
            continue;
        }
        let mut stack = vec![seed];
        let mut endpoints = 0;
        colors[seed] = pair;
        while let Some(i) = stack.pop() {
            if puzzle.cells[i] != 0 {
                if puzzle.cells[i] != pair {
                    return Err("Answer joins different clue pairs".into());
                }
                endpoints += 1;
            }
            for (bit, next, _) in neighbors(i, puzzle.width, puzzle.height) {
                if links[i] & bit != 0 {
                    let j = next.ok_or("Answer leaves the board")?;
                    if colors[j] == 0 {
                        colors[j] = pair;
                        stack.push(j);
                    }
                }
            }
        }
        if endpoints != 2 {
            return Err("Answer does not connect both clues".into());
        }
    }
    if links
        .iter()
        .zip(&colors)
        .any(|(&mask, &pair)| mask != 0 && pair == 0)
    {
        return Err("Answer contains a disconnected loop".into());
    }
    Ok(colors)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_broken_edges_and_wrong_pairs() {
        let puzzle = Puzzle::parse("---\n1.1\n2.2\n3.3\n---").unwrap();
        assert!(pair_ids(&puzzle, &[2, 10, 8, 2, 10, 8, 2, 10, 8]).is_ok());
        assert!(pair_ids(&puzzle, &[2, 8, 8, 2, 10, 8, 2, 10, 8]).is_err());
        assert!(pair_ids(&puzzle, &[4, 0, 4, 1, 0, 1, 2, 10, 8]).is_err());
        assert!(pair_ids(&puzzle, &[0; 9]).is_err());
        assert!(pair_ids(&puzzle, &[0; 8]).is_err());
    }
}
