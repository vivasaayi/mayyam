use std::collections::BTreeMap;

/// Keep tables with the same name in different schemas separate while
/// retaining the column ordering returned by the collector.
pub fn group_columns<T>(rows: Vec<(String, String, T)>) -> BTreeMap<(String, String), Vec<T>> {
    let mut tables = BTreeMap::new();
    for (schema, name, column) in rows {
        tables
            .entry((schema, name))
            .or_insert_with(Vec::new)
            .push(column);
    }
    tables
}

#[cfg(test)]
mod tests {
    use super::group_columns;

    #[test]
    fn separates_schemas_and_preserves_column_order() {
        let tables = group_columns(vec![
            ("public".into(), "orders".into(), "id"),
            ("public".into(), "orders".into(), "total"),
            ("other".into(), "orders".into(), "id"),
        ]);
        assert_eq!(tables.len(), 2);
        assert_eq!(
            tables[&("public".into(), "orders".into())],
            vec!["id", "total"]
        );
        assert_eq!(tables[&("other".into(), "orders".into())], vec!["id"]);
        assert!(group_columns::<()>(vec![]).is_empty());
    }
}
