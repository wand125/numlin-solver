use crate::Problem;

/// Names of the 8 symmetry transforms (dihedral group of the square).
/// k in 0..4 rotates clockwise by 90*k degrees; k in 4..8 additionally mirrors horizontally first.
pub const TRANSFORM_NAMES: [&str; 8] = [
    "id",
    "rot90",
    "rot180",
    "rot270",
    "flip",
    "flip+rot90",
    "flip+rot180",
    "flip+rot270",
];

fn rotate90(p: &Problem) -> Problem {
    let h = p.height();
    let w = p.width();
    let mut out = Problem::new(w, h, None);
    for y in 0..h {
        for x in 0..w {
            out[(x, h - 1 - y)] = p[(y, x)];
        }
    }
    out
}

fn flip_horizontal(p: &Problem) -> Problem {
    let h = p.height();
    let w = p.width();
    let mut out = Problem::new(h, w, None);
    for y in 0..h {
        for x in 0..w {
            out[(y, w - 1 - x)] = p[(y, x)];
        }
    }
    out
}

/// Apply transform number `k` (0..8) to the problem.
pub fn transform_problem(p: &Problem, k: usize) -> Problem {
    assert!(k < 8);
    let mut q = if k >= 4 {
        flip_horizontal(p)
    } else {
        p.clone()
    };
    for _ in 0..(k % 4) {
        q = rotate90(&q);
    }
    q
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rotate_four_times_is_identity() {
        let mut p = Problem::new(3, 2, None);
        p[(0, 0)] = Some(1);
        p[(2, 1)] = Some(2);
        let mut q = p.clone();
        for _ in 0..4 {
            q = rotate90(&q);
        }
        assert_eq!(p, q);
    }

    #[test]
    fn all_transforms_preserve_clue_count() {
        let mut p = Problem::new(4, 3, None);
        p[(0, 0)] = Some(1);
        p[(3, 2)] = Some(1);
        p[(1, 1)] = Some(2);
        for k in 0..8 {
            let q = transform_problem(&p, k);
            let mut n = 0;
            for y in 0..q.height() {
                for x in 0..q.width() {
                    if q[(y, x)].is_some() {
                        n += 1;
                    }
                }
            }
            assert_eq!(n, 3, "transform {k}");
        }
    }
}
