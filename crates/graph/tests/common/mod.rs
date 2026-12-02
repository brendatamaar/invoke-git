//! Generators and helpers shared by the graph integration tests.
#![allow(dead_code)]

pub mod bend;

use graph::{Commit, Layout};
use proptest::prelude::*;

/// Random DAGs. Commits are numbered 0..n in topological order (children
/// first): parents of commit `i` have a larger number. Parent numbers `>= n`
/// are outside the loaded pages and never arrive.
pub fn dag() -> impl Strategy<Value = Vec<Commit<u32>>> {
    (1usize..300, 0u32..6).prop_flat_map(|(n, outside)| {
        let total = n as u32 + outside;
        let commits: Vec<_> = (0..n as u32)
            .map(|i| {
                // Mostly near parents (long-lived lanes), sometimes far ones.
                let near = (i + 1)..(i + 8);
                let any = (i + 1)..total.max(i + 2);
                let parent = prop_oneof![3 => near, 1 => any];
                (
                    proptest::collection::vec(parent, 0..5),
                    proptest::bool::weighted(0.05),
                )
                    .prop_map(move |(parents, truncated)| {
                        let mut seen = Vec::new();
                        for p in parents {
                            if p < total && !seen.contains(&p) {
                                seen.push(p);
                            }
                        }
                        Commit {
                            id: i,
                            parents: seen,
                            truncated,
                        }
                    })
            })
            .collect();
        commits
    })
}

/// Lay out `commits` in pages of `page` commits, as the shell's walk does.
pub fn layout_pages(commits: &[Commit<u32>], page: usize) -> Layout<u32> {
    let mut layout = Layout::new();
    for chunk in commits.chunks(page.max(1)) {
        layout.push_page(chunk);
    }
    layout
}
