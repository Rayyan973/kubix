use cube_core::Move;

/// The two move-ordering rules every searcher in this crate shares.
///
/// Turning the same face twice in a row is always a single different move
/// (or a no-op), so it's pure waste to explore. Opposite faces commute
/// (`U D` and `D U` reach the same state), so only one of the two orderings
/// is explored — canonically, the lower face index first.
///
/// Together these cut the branching factor from 18 to roughly 13.3.
#[inline]
pub fn allowed_after(mv: &Move, prev: Option<&Move>) -> bool {
    match prev {
        None => true,
        Some(prev) => {
            if mv.face == prev.face {
                return false;
            }
            if mv.face == prev.opposite_face && mv.face > prev.face {
                return false;
            }
            true
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cube_core::moves;

    #[test]
    fn same_face_is_forbidden() {
        let table = moves();
        // R, R', R2 all share a face index.
        let r = &table[3];
        let r_prime = &table[4];
        assert!(!allowed_after(r_prime, Some(r)));
    }

    #[test]
    fn opposite_face_only_explored_one_way() {
        let table = moves();
        let u = table.iter().find(|m| m.index == 9).unwrap();
        let d = table.iter().find(|m| m.index == 6).unwrap();
        // U and D are opposite faces; exactly one ordering should be allowed.
        assert_ne!(allowed_after(u, Some(d)), allowed_after(d, Some(u)));
    }

    #[test]
    fn unrelated_faces_are_always_allowed() {
        let table = moves();
        let u = table.iter().find(|m| m.index == 9).unwrap();
        let f = table.iter().find(|m| m.index == 12).unwrap();
        assert!(allowed_after(f, Some(u)));
        assert!(allowed_after(u, Some(f)));
    }
}
