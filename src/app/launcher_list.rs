use super::support_panel::fold_accents;
use crate::device::Launcher;
use std::collections::BTreeSet;

/// Mantém índices da busca enquanto a lista e o texto não mudam.
#[derive(Default)]
pub(super) struct LauncherList {
    entries: Vec<Launcher>,
    indices: Vec<usize>,
    query: String,
    valid: bool,
    favorites: BTreeSet<usize>,
    favorites_only: bool,
    descending: bool,
}

impl LauncherList {
    pub(super) fn replace(&mut self, entries: Vec<Launcher>) {
        if !self.favorites.is_empty() {
            // O Android pode devolver outra posição e várias atividades por pacote.
            let previous: BTreeSet<_> = self.favorites.iter().map(|&i| &self.entries[i]).collect();
            self.favorites = entries
                .iter()
                .enumerate()
                .filter_map(|(i, app)| previous.contains(app).then_some(i))
                .collect();
        }
        self.entries = entries;
        self.indices.clear();
        self.valid = false;
    }

    pub(super) fn clear(&mut self) {
        // Não retenha identificadores de aplicativos de uma sessão encerrada.
        *self = Self::default();
    }

    pub(super) fn len(&self) -> usize {
        self.entries.len()
    }

    pub(super) fn favorite_count(&self) -> usize {
        self.favorites.len()
    }

    pub(super) fn favorites_only(&self) -> bool {
        self.favorites_only
    }

    pub(super) fn set_favorites_only(&mut self, enabled: bool) {
        if self.favorites_only != enabled {
            self.favorites_only = enabled;
            self.valid = false;
        }
    }

    pub(super) fn toggle_favorite(&mut self, index: usize) {
        if index >= self.entries.len() {
            return;
        }
        if !self.favorites.remove(&index) {
            self.favorites.insert(index);
        }
        if self.favorites_only {
            self.valid = false;
        }
    }

    pub(super) fn descending(&self) -> bool {
        self.descending
    }

    pub(super) fn reverse_order(&mut self) {
        self.descending = !self.descending;
        self.indices.reverse();
    }

    pub(super) fn filtered(&mut self, query: &str) -> (&[Launcher], &[usize], &BTreeSet<usize>) {
        if !self.valid || self.query != query {
            let folded = fold_accents(query);
            let mut terms: Vec<_> = folded.split_whitespace().map(str::as_bytes).collect();
            terms.sort_unstable();
            terms.dedup();
            self.indices.clear();
            let matches = |&index: &usize| {
                let component = self.entries[index].component().as_bytes();
                // Componentes validados são ASCII; não aloque uma String por aplicativo.
                terms.iter().all(|term| {
                    component
                        .windows(term.len())
                        .any(|part| part.eq_ignore_ascii_case(term))
                })
            };
            if self.favorites_only {
                self.indices
                    .extend(self.favorites.iter().copied().filter(matches));
            } else {
                self.indices.extend((0..self.entries.len()).filter(matches));
            }
            if self.descending {
                self.indices.reverse();
            }
            self.query.clear();
            self.query.push_str(query);
            self.valid = true;
        }
        (&self.entries, &self.indices, &self.favorites)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn terms_match_package_and_activity_in_any_order_with_accents() {
        let mut list = LauncherList::default();
        list.replace(vec![
            Launcher::parse("org.camera/.Edicao").unwrap(),
            Launcher::parse("org.camera/.Main").unwrap(),
            Launcher::parse("net.editor/.Edicao").unwrap(),
        ]);
        assert_eq!(list.filtered("  EDIÇÃO   ca\u{302}mera ").1, &[0]);
        assert_eq!(list.filtered("org.camera /").1, &[0, 1]);
        assert!(list.filtered("orgcamera").1.is_empty());
        assert_eq!(list.filtered("  ").1, &[0, 1, 2]);
    }

    #[test]
    fn favorites_follow_the_component_and_are_forgotten_on_removal_or_session_end() {
        let mut list = LauncherList::default();
        let first = Launcher::parse("com.example/.First").unwrap();
        let second = Launcher::parse("com.example/.Second").unwrap();
        list.replace(vec![first.clone(), second.clone()]);
        list.toggle_favorite(1);
        list.set_favorites_only(true);
        assert_eq!(list.filtered("").1, &[1]);
        list.replace(vec![second.clone()]);
        assert_eq!(list.filtered("").1, &[0]);
        list.replace(vec![first.clone()]);
        list.replace(vec![first.clone(), second.clone()]);
        assert!(list.filtered("").1.is_empty());
        list.toggle_favorite(0);
        list.toggle_favorite(1);
        list.reverse_order();
        assert_eq!(list.filtered("example").1, &[1, 0]);
        list.toggle_favorite(1);
        assert_eq!(list.filtered("example").1, &[0]);
        list.clear();
        list.replace(vec![first, second]);
        assert_eq!(list.favorite_count(), 0);
        assert_eq!(list.filtered("").1, &[0, 1]);
    }

    #[test]
    fn search_preserves_case_folding_order_and_invalidates_replaced_lists() {
        let mut list = LauncherList::default();
        list.replace(vec![
            Launcher::parse("com.exemplo.Alfa/.Main").unwrap(),
            Launcher::parse("com.android.K/.Settings").unwrap(),
        ]);
        assert_eq!(list.filtered("").1, &[0, 1]);
        assert_eq!(list.filtered("EXEMPLO.alfa").1, &[0]);
        assert_eq!(list.filtered("EXEMPLO.alfa").1, &[0]);
        assert_eq!(list.filtered("K").1, &[1]);
        assert!(list.filtered("inexistente").1.is_empty());
        list.replace(vec![Launcher::parse("com.exemplo.Beta/.Main").unwrap()]);
        assert_eq!(list.filtered("EXEMPLO").1, &[0]);
        list.replace(vec![Launcher::parse("com.android.Beta/.Main").unwrap()]);
        assert!(list.filtered("EXEMPLO").1.is_empty());
        list.clear();
        assert!(list.query.is_empty() && list.entries.is_empty() && list.indices.is_empty());
    }
}
