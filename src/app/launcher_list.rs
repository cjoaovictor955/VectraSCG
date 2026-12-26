use crate::device::Launcher;

/// Mantém índices da busca enquanto a lista e o texto não mudam.
#[derive(Default)]
pub(super) struct LauncherList {
    entries: Vec<Launcher>,
    indices: Vec<usize>,
    query: String,
    valid: bool,
}

impl LauncherList {
    pub(super) fn replace(&mut self, entries: Vec<Launcher>) {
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

    pub(super) fn filtered(&mut self, query: &str) -> (&[Launcher], &[usize]) {
        if !self.valid || self.query != query {
            let folded = query.to_lowercase();
            self.indices.clear();
            self.indices
                .extend(self.entries.iter().enumerate().filter_map(|(index, app)| {
                    let component = app.component().as_bytes();
                    // Componentes validados são ASCII; não aloque uma String por aplicativo.
                    (folded.is_empty()
                        || component
                            .windows(folded.len())
                            .any(|part| part.eq_ignore_ascii_case(folded.as_bytes())))
                    .then_some(index)
                }));
            self.query.clear();
            self.query.push_str(query);
            self.valid = true;
        }
        (&self.entries, &self.indices)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
