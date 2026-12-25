use std::path::PathBuf;

#[derive(Default)]
pub struct Tree {
    pub rows: Vec<Row>,
    pub visible: Vec<usize>,
    pub query: String,
    pub count: usize,
}

pub struct Row {
    pub name: String,
    name_lower: String,
    pub depth: usize,
    pub expanded: bool,
    pub selected: bool,
    pub partial: bool,
    // Index of a representative original path, including for implicit folders.
    pub source: usize,
    entry: Option<usize>,
    parent: Option<usize>,
    end: usize,
}

impl Row {
    pub fn folder(&self, index: usize) -> bool {
        self.end > index + 1
    }
}

impl Tree {
    pub fn new(paths: &[PathBuf]) -> Self {
        let mut order: Vec<_> = (0..paths.len()).collect();
        order.sort_unstable_by_key(|&i| &paths[i]);
        let mut tree = Self {
            count: paths.len(),
            ..Default::default()
        };
        let mut stack: Vec<usize> = Vec::new();
        for source in order {
            let mut common = 0;
            for (depth, part) in paths[source].iter().enumerate() {
                let name = part.to_string_lossy();
                if common == depth && stack.get(depth).is_some_and(|&i| tree.rows[i].name == name) {
                    common += 1;
                    continue;
                }
                for index in stack.drain(depth..) {
                    tree.rows[index].end = tree.rows.len();
                }
                let parent = stack.last().copied();
                stack.push(tree.rows.len());
                let owned = name.into_owned();
                let name_lower = owned.to_lowercase();
                tree.rows.push(Row {
                    name: owned,
                    name_lower,
                    depth,
                    source,
                    parent,
                    entry: None,
                    end: 0,
                    expanded: true,
                    selected: true,
                    partial: false,
                });
            }
            if let Some(&index) = stack.last() {
                tree.rows[index].entry = Some(source);
            }
        }
        for index in stack {
            tree.rows[index].end = tree.rows.len();
        }
        tree.filter();
        tree
    }

    pub fn filter(&mut self) {
        self.visible.clear();
        let query = self.query.trim().to_lowercase();
        if query.is_empty() {
            let mut i = 0;
            while i < self.rows.len() {
                self.visible.push(i);
                i = if self.rows[i].expanded {
                    i + 1
                } else {
                    self.rows[i].end
                };
            }
            return;
        }
        let mut matches = vec![false; self.rows.len()];
        for (i, row) in self.rows.iter().enumerate() {
            matches[i] = row.parent.is_some_and(|p| matches[p]) || row.name_lower.contains(&query);
        }
        for (i, row) in self.rows.iter().enumerate().rev() {
            if matches[i]
                && let Some(parent) = row.parent
            {
                matches[parent] = true;
            }
        }
        self.visible
            .extend((0..matches.len()).filter(|&i| matches[i]));
    }

    pub fn select(&mut self, index: Option<usize>, selected: bool) {
        match index {
            None => {
                self.count = 0;
                for row in &mut self.rows {
                    row.selected = selected;
                    row.partial = false;
                    if selected && row.entry.is_some() {
                        self.count += 1;
                    }
                }
            }
            Some(root) => {
                let end = self.rows[root].end;
                for row in &mut self.rows[root..end] {
                    if row.entry.is_some() && row.selected != selected {
                        if selected {
                            self.count += 1;
                        } else {
                            self.count -= 1;
                        }
                    }
                    row.selected = selected;
                    row.partial = false;
                }
                // A partially selected explicit directory must never request its whole subtree.
                // Only ancestors of `root` can change state.
                let mut cur = self.rows[root].parent;
                while let Some(i) = cur {
                    let mut child = i + 1;
                    let mut all = true;
                    let mut any = false;
                    while child < self.rows[i].end {
                        let row = &self.rows[child];
                        all &= row.selected;
                        any |= row.selected || row.partial;
                        child = row.end;
                    }
                    let prev = self.rows[i].selected;
                    self.rows[i].selected = all;
                    self.rows[i].partial = any && !all;
                    if self.rows[i].entry.is_some() && prev != all {
                        if all {
                            self.count += 1;
                        } else {
                            self.count -= 1;
                        }
                    }
                    cur = self.rows[i].parent;
                }
            }
        }
    }

    pub fn selection(&self, paths: &[PathBuf]) -> Option<Vec<PathBuf>> {
        if self.count == paths.len() {
            return None;
        }
        let mut selected = vec![false; paths.len()];
        for row in &self.rows {
            if let Some(i) = row.entry {
                selected[i] = row.selected;
            }
        }
        Some(
            paths
                .iter()
                .enumerate()
                .filter(|(i, _)| selected[*i])
                .map(|(_, p)| p.clone())
                .collect(),
        )
    }
}

#[test]
fn search_expands_ancestors_without_changing_selection() {
    let paths = [
        "包 (2)/b.txt",
        "包 (2)/a/中.txt",
        "包 (2)/a",
        "包 (2)/a/C.JPG",
    ]
    .map(PathBuf::from);
    let mut tree = Tree::new(&paths);
    tree.rows[0].expanded = false;
    tree.filter();
    assert_eq!(tree.visible, [0]);
    tree.query = "jpg".into();
    tree.filter();
    assert_eq!(tree.visible, [0, 1, 2]);
    tree.select(Some(2), false);
    assert!(tree.rows[1].partial);
    assert_eq!(tree.selection(&paths), Some(paths[..2].to_vec()));
    tree.select(None, false);
    assert_eq!(tree.count, 0);
    tree.select(Some(1), true);
    assert_eq!(tree.selection(&paths), Some(paths[1..].to_vec()));
    tree.select(None, true);
    assert!(tree.selection(&paths).is_none());
}
