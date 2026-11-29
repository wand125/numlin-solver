//! Alternative Numberlink routes, ported from cspuz_solver_backend's
//! `find_another_answer` (MIT, Copyright (c) 2021- semiexp).

use crate::links::neighbors;
use std::collections::VecDeque;

/// Return the first alternative route, including both cells on the original path.
/// Starts are tried in row order and neighbors in up, right, down, left order.
pub fn find_detour(width: usize, height: usize, links: &[u8]) -> Option<Vec<usize>> {
    if width.checked_mul(height)? != links.len() {
        return None;
    }
    let mut path = vec![None; links.len()];
    let mut stack = Vec::new();
    for (seed, &mask) in links.iter().enumerate() {
        if mask == 0 || path[seed].is_some() {
            continue;
        }
        path[seed] = Some(seed);
        stack.push(seed);
        while let Some(at) = stack.pop() {
            for (bit, to, _) in neighbors(at, width, height) {
                let Some(to) = to else { continue };
                if links[at] & bit != 0 && path[to].is_none() {
                    path[to] = Some(seed);
                    stack.push(to);
                }
            }
        }
    }

    let mut queue = VecDeque::new();
    let mut previous = vec![0; links.len()];
    let mut seen_from = vec![usize::MAX; links.len()];
    for (start, &id) in path.iter().enumerate() {
        let Some(id) = id else { continue };
        queue.push_back(start);
        seen_from[start] = start;
        while let Some(at) = queue.pop_front() {
            for (bit, to, _) in neighbors(at, width, height) {
                let Some(to) = to else { continue };
                if seen_from[to] == start || links[at] & bit != 0 {
                    continue;
                }
                match path[to] {
                    Some(other) if other != id => continue,
                    Some(_) => {
                        let mut route = vec![to, at];
                        let mut cell = at;
                        while cell != start {
                            cell = previous[cell];
                            route.push(cell);
                        }
                        route.reverse();
                        return Some(route);
                    }
                    None => {
                        seen_from[to] = start;
                        previous[to] = at;
                        queue.push_back(to);
                    }
                }
            }
        }
    }
    None
}

/// Check a worker's route against the already validated paths on this board.
pub(crate) fn is_valid_detour(
    width: usize,
    height: usize,
    links: &[u8],
    pairs: &[u16],
    route: &[usize],
) -> bool {
    let &[start, .., end] = route else {
        return false;
    };
    if route.len() > links.len()
        || pairs
            .get(start)
            .is_none_or(|&id| id == 0 || pairs.get(end) != Some(&id))
    {
        return false;
    }
    let mut seen = vec![false; links.len()];
    seen[start] = true;
    route.windows(2).all(|step| {
        let (from, to) = (step[0], step[1]);
        if to >= links.len() || seen[to] || (to != end && links[to] != 0) {
            return false;
        }
        seen[to] = true;
        neighbors(from, width, height)
            .iter()
            .any(|&(bit, next, _)| next == Some(to) && links[from] & bit == 0)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn returns_the_first_reconnection_in_row_order() {
        let links = [2, 10, 8, 0, 0, 0, 0, 0];
        assert_eq!(find_detour(4, 2, &links), Some(vec![0, 4, 5, 1]));
        assert_eq!(find_detour(4, 1, &[2, 8, 2, 8]), None);
    }

    #[test]
    fn an_unused_edge_can_reconnect_a_path_even_on_a_full_board() {
        assert_eq!(find_detour(2, 2, &[4, 4, 3, 9]), Some(vec![0, 1]));
    }

    #[test]
    fn worker_route_must_rejoin_its_own_path_via_unused_edges() {
        let valid = |route: &[usize]| is_valid_detour(2, 2, &[4, 0, 3, 8], &[1, 0, 1, 1], route);
        assert!(valid(&[0, 1, 3]));
        for route in [
            &[0][..],
            &[0, 2],
            &[0, 1, 0],
            &[0, 1, 2],
            &[0, 4, 3],
            &[1, 3],
        ] {
            assert!(!valid(route), "{route:?}");
        }
        assert!(!is_valid_detour(
            2,
            2,
            &[2, 8, 2, 8],
            &[1, 1, 2, 2],
            &[0, 2]
        ));
    }
}
