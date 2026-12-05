//! Groups flat key names into a collapsible tree using a separator.
//!
//! `user:42:name` with separator `:` becomes `user/ 42/ user:42:name`.
//! Leaves keep the full key name so the list stays greppable.

use std::collections::{BTreeMap, BTreeSet, HashSet};

#[derive(Debug, Default)]
struct Node {
    folders: BTreeMap<String, Node>,
    keys: BTreeSet<String>,
    /// Total keys below this node.
    count: usize,
}

#[derive(Debug)]
pub struct KeyTree {
    root: Node,
    separator: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RowKind {
    Folder {
        /// Folder path joined with the separator, e.g. `user:session`.
        path: String,
        count: usize,
        expanded: bool,
    },
    Key {
        name: String,
    },
}

/// One visible line of the tree.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    pub depth: usize,
    pub label: String,
    pub kind: RowKind,
}

impl Row {
    /// Stable identity used to keep the selection across rebuilds.
    pub fn id(&self) -> String {
        match &self.kind {
            RowKind::Folder { path, .. } => format!("f\u{0}{path}"),
            RowKind::Key { name } => format!("k\u{0}{name}"),
        }
    }
}

impl KeyTree {
    pub fn new(separator: impl Into<String>) -> Self {
        Self {
            root: Node::default(),
            separator: separator.into(),
        }
    }

    pub fn from_keys<'a>(separator: &str, keys: impl IntoIterator<Item = &'a str>) -> Self {
        let mut tree = Self::new(separator);
        for key in keys {
            tree.insert(key);
        }
        tree
    }

    pub fn len(&self) -> usize {
        self.root.count
    }

    pub fn is_empty(&self) -> bool {
        self.root.count == 0
    }

    /// Inserts a key. Inserting the same key twice is a no-op.
    pub fn insert(&mut self, key: &str) {
        if self.contains(key) {
            return;
        }
        let folders = folder_segments(key, &self.separator);
        let mut node = &mut self.root;
        node.count += 1;
        for segment in folders {
            node = node.folders.entry(segment.to_string()).or_default();
            node.count += 1;
        }
        node.keys.insert(key.to_string());
    }

    pub fn contains(&self, key: &str) -> bool {
        let mut node = &self.root;
        for segment in folder_segments(key, &self.separator) {
            match node.folders.get(segment) {
                Some(child) => node = child,
                None => return false,
            }
        }
        node.keys.contains(key)
    }

    /// Folder paths that must be expanded for `key` to be visible.
    pub fn ancestors(&self, key: &str) -> Vec<String> {
        let segments = folder_segments(key, &self.separator);
        (1..=segments.len())
            .map(|n| segments[..n].join(&self.separator))
            .collect()
    }

    /// Flattens the visible part of the tree. Folders come before keys.
    pub fn rows(&self, expanded: &HashSet<String>, expand_all: bool) -> Vec<Row> {
        let mut out = Vec::new();
        self.walk(&self.root, None, 0, expanded, expand_all, &mut out);
        out
    }

    fn walk(
        &self,
        node: &Node,
        prefix: Option<&str>,
        depth: usize,
        expanded: &HashSet<String>,
        expand_all: bool,
        out: &mut Vec<Row>,
    ) {
        for (name, child) in &node.folders {
            let path = match prefix {
                Some(prefix) => format!("{prefix}{}{name}", self.separator),
                None => name.clone(),
            };
            let is_expanded = expand_all || expanded.contains(&path);
            out.push(Row {
                depth,
                label: if name.is_empty() {
                    "(empty)".into()
                } else {
                    name.clone()
                },
                kind: RowKind::Folder {
                    path: path.clone(),
                    count: child.count,
                    expanded: is_expanded,
                },
            });
            if is_expanded {
                self.walk(child, Some(&path), depth + 1, expanded, expand_all, out);
            }
        }
        for key in &node.keys {
            out.push(Row {
                depth,
                label: key.clone(),
                kind: RowKind::Key { name: key.clone() },
            });
        }
    }
}

/// All segments but the last one (the last is the key itself).
fn folder_segments<'a>(key: &'a str, separator: &str) -> Vec<&'a str> {
    if separator.is_empty() {
        return Vec::new();
    }
    let mut parts: Vec<&str> = key.split(separator).collect();
    parts.pop();
    parts
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> KeyTree {
        KeyTree::from_keys(
            ":",
            [
                "user:1",
                "user:2",
                "user:session:a",
                "config",
                "cache:x",
                "user:1",
            ],
        )
    }

    fn labels(rows: &[Row]) -> Vec<String> {
        rows.iter()
            .map(|r| format!("{}{}", "  ".repeat(r.depth), r.label))
            .collect()
    }

    #[test]
    fn collapsed_view() {
        let tree = sample();
        assert_eq!(tree.len(), 5, "duplicates are ignored");
        let rows = tree.rows(&HashSet::new(), false);
        assert_eq!(labels(&rows), ["cache", "user", "config"]);
        assert!(matches!(
            rows[1].kind,
            RowKind::Folder {
                count: 3,
                expanded: false,
                ..
            }
        ));
    }

    #[test]
    fn expanded_view() {
        let tree = sample();
        let expanded: HashSet<String> = ["user".to_string(), "user:session".to_string()].into();
        let rows = tree.rows(&expanded, false);
        assert_eq!(
            labels(&rows),
            [
                "cache",
                "user",
                "  session",
                "    user:session:a",
                "  user:1",
                "  user:2",
                "config"
            ]
        );
    }

    #[test]
    fn expand_all() {
        let rows = sample().rows(&HashSet::new(), true);
        assert_eq!(rows.len(), 8);
    }

    #[test]
    fn ancestors_and_contains() {
        let tree = sample();
        assert_eq!(tree.ancestors("user:session:a"), ["user", "user:session"]);
        assert!(tree.ancestors("config").is_empty());
        assert!(tree.contains("user:session:a"));
        assert!(!tree.contains("user:3"));
    }

    #[test]
    fn empty_separator_is_flat() {
        let tree = KeyTree::from_keys("", ["a:b", "c"]);
        let rows = tree.rows(&HashSet::new(), false);
        assert_eq!(labels(&rows), ["a:b", "c"]);
    }

    #[test]
    fn empty_segments() {
        let tree = KeyTree::from_keys(":", [":lead", "a::b"]);
        let rows = tree.rows(&HashSet::new(), true);
        assert_eq!(
            labels(&rows),
            ["(empty)", "  :lead", "a", "  (empty)", "    a::b"]
        );
    }
}
