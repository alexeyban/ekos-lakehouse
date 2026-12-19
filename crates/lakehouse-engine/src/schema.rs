//! A table's columns changed (EKOS RFC 0308 §6, RFC 0194): field ids kept, so rows already written keep
//! their values.

use crate::catalog::{LakeCatalog, Outcome};
use crate::commit::Staged;
use anyhow::{Result, bail};
use iceberg::spec::{NestedField, NestedFieldRef, PrimitiveType, Schema, Type};
use iceberg::table::Table;
use iceberg::{TableRequirement, TableUpdate};
use std::collections::HashMap;
use std::sync::Arc;

/// Whether a column of type `from` can become `to` with the files it has (Iceberg's promotions).
pub fn promotes(from: &Type, to: &Type) -> bool {
    let (Type::Primitive(a), Type::Primitive(b)) = (from, to) else {
        return from == to;
    };
    match (a, b) {
        (PrimitiveType::Int, PrimitiveType::Long)
        | (PrimitiveType::Float, PrimitiveType::Double) => true,
        (
            PrimitiveType::Decimal {
                precision: p1,
                scale: s1,
            },
            PrimitiveType::Decimal {
                precision: p2,
                scale: s2,
            },
        ) => s1 == s2 && p2 >= p1,
        _ => a == b,
    }
}

/// Field ids of a nested type are its own: a list's element takes the next free one.
fn renumber(t: &Type, next: &mut i32) -> Type {
    let Type::List(l) = t else { return t.clone() };
    let e = &l.element_field;
    *next += 1;
    let id = *next;
    let inner = renumber(&e.field_type, next);
    Type::List(iceberg::spec::ListType::new(
        NestedField::list_element(id, inner, e.required).into(),
    ))
}

/// `want`'s columns, in its order, as the table's next schema: a column the table has keeps its id when
/// its type is the same or a promotion; any other column is a new one. `None`: nothing changes.
pub fn next(table: &Table, want: &Schema) -> Result<Option<Schema>> {
    let now = table.metadata().current_schema();
    let mut last = table.metadata().last_column_id();
    let mut fields: Vec<NestedFieldRef> = vec![];
    for f in want.as_struct().fields() {
        let same = now.field_by_name_case_insensitive(&f.name);
        let nested = |a: &Type, b: &Type| match (a, b) {
            (Type::List(a), Type::List(b)) => {
                a.element_field.field_type == b.element_field.field_type
            }
            _ => false,
        };
        fields.push(match same {
            Some(o) if nested(&o.field_type, &f.field_type) => o.clone(),
            Some(o) if promotes(&o.field_type, &f.field_type) => Arc::new(NestedField::optional(
                o.id,
                &o.name,
                (*f.field_type).clone(),
            )),
            _ => {
                last += 1;
                let id = last;
                let t = renumber(&f.field_type, &mut last);
                Arc::new(NestedField::optional(id, &f.name, t))
            }
        });
    }
    if fields == now.as_struct().fields() {
        return Ok(None);
    }
    Ok(Some(Schema::builder().with_fields(fields).build()?))
}

/// The table as it will be under `schema`, in memory, and the updates that make it so.
pub(crate) fn with(table: &Table, schema: Schema) -> Result<(Table, Vec<TableUpdate>)> {
    let updates = vec![
        TableUpdate::AddSchema { schema },
        // The last one added.
        TableUpdate::SetCurrentSchema { schema_id: -1 },
    ];
    let at = table.metadata_location_result()?.to_string();
    let mut b = table.metadata().clone().into_builder(Some(at.clone()));
    for u in &updates {
        b = u.clone().apply(b)?;
    }
    let after = Table::builder()
        .file_io(table.file_io().clone())
        .identifier(table.identifier().clone())
        .metadata(b.build()?.metadata)
        .metadata_location(at)
        .runtime(iceberg::Runtime::try_current()?)
        .build()?;
    Ok((after, updates))
}

/// What `evolve` is asked for. Approved changes only: a column is never dropped or narrowed here.
#[derive(Debug, Clone, Default)]
pub struct Evolution {
    /// `(from, to)`, oldest first. One already done is skipped.
    pub renames: Vec<(String, String)>,
    /// Every column the table should have. Missing ones are added, wider types taken.
    pub columns: Vec<(String, Type)>,
}

/// Brings an existing table's schema to `want`, in one commit of its own; the same table when nothing
/// changes. Columns the table has and `want` lacks stay.
pub async fn evolve(catalog: &dyn LakeCatalog, table: &Table, want: &Evolution) -> Result<Table> {
    let id = table.identifier();
    let mut fields: Vec<NestedFieldRef> = table
        .metadata()
        .current_schema()
        .as_struct()
        .fields()
        .to_vec();
    let mut last = table.metadata().last_column_id();
    let at =
        |fs: &[NestedFieldRef], n: &str| fs.iter().position(|f| f.name.eq_ignore_ascii_case(n));
    for (from, to) in &want.renames {
        if let (Some(i), None) = (at(&fields, from), at(&fields, to)) {
            let mut f = (*fields[i]).clone();
            f.name = to.to_lowercase();
            fields[i] = Arc::new(f);
        }
    }
    for (name, t) in &want.columns {
        match at(&fields, name) {
            None => {
                last += 1;
                let new = last;
                let t = renumber(t, &mut last);
                fields.push(Arc::new(NestedField::optional(new, name.to_lowercase(), t)));
            }
            Some(i) if matches!(t, Type::List(_)) => {
                if !matches!(*fields[i].field_type, Type::List(_)) {
                    bail!("{id}.{name}: {} cannot become {t}", fields[i].field_type);
                }
            }
            Some(i) if promotes(&fields[i].field_type, t) => {
                let mut f = (*fields[i]).clone();
                f.field_type = Box::new(t.clone());
                fields[i] = Arc::new(f);
            }
            Some(i) => bail!(
                "{id}.{name} is {} and the plan says {t}: the rows already loaded cannot take it. Reload \
                 the table",
                fields[i].field_type
            ),
        }
    }
    if fields == table.metadata().current_schema().as_struct().fields() {
        return Ok(table.clone());
    }
    let schema = Schema::builder().with_fields(fields).build()?;
    let (_, updates) = with(table, schema)?;
    let change = Staged {
        snapshot_id: 0,
        written: vec![],
        updates,
        requirements: vec![
            TableRequirement::UuidMatch {
                uuid: table.metadata().uuid(),
            },
            TableRequirement::CurrentSchemaIdMatch {
                current_schema_id: table.metadata().current_schema_id(),
            },
        ],
    };
    match catalog.commit(table, &change).await? {
        Outcome::Committed => catalog.load(id).await,
        Outcome::Conflict(why) | Outcome::Unknown(why) => {
            bail!("{id}: its columns were not changed ({why}): run the step again")
        }
    }
}

/// An Iceberg type by its name in a plan (Trino's spelling).
pub fn type_named(name: &str) -> Result<Type> {
    let n = name.trim().to_lowercase();
    let inside = |p: &str| n.strip_prefix(p).and_then(|r| r.strip_suffix(')'));
    let p = match n.as_str() {
        "boolean" => PrimitiveType::Boolean,
        "integer" | "int" => PrimitiveType::Int,
        "bigint" => PrimitiveType::Long,
        "real" => PrimitiveType::Float,
        "double" => PrimitiveType::Double,
        "varchar" => PrimitiveType::String,
        "varbinary" => PrimitiveType::Binary,
        "date" => PrimitiveType::Date,
        "time(6)" => PrimitiveType::Time,
        "timestamp(6)" => PrimitiveType::Timestamp,
        "timestamp(6) with time zone" => PrimitiveType::Timestamptz,
        "uuid" => PrimitiveType::Uuid,
        _ => {
            if let Some(e) = inside("array(") {
                let e = NestedField::list_element(0, type_named(e)?, false);
                return Ok(Type::List(iceberg::spec::ListType::new(e.into())));
            }
            let d = inside("decimal(").and_then(|d| {
                let (p, s) = d.split_once(',')?;
                Some((p.trim().parse().ok()?, s.trim().parse().ok()?))
            });
            match d {
                Some((precision, scale)) => PrimitiveType::Decimal { precision, scale },
                None => bail!("`{name}` is not a type bronze holds"),
            }
        }
    };
    Ok(Type::Primitive(p))
}

/// A new table's schema, its ids from 1.
pub fn of(columns: &[(String, Type)]) -> Result<Schema> {
    let mut seen = HashMap::new();
    let mut last = 0;
    let mut fields = vec![];
    for (name, t) in columns {
        let name = name.to_lowercase();
        if seen.insert(name.clone(), ()).is_some() {
            bail!("two columns are named `{name}` once their case is folded");
        }
        last += 1;
        let id = last;
        let t = renumber(t, &mut last);
        fields.push(Arc::new(NestedField::optional(id, name, t)));
    }
    Ok(Schema::builder().with_fields(fields).build()?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn types_are_read_by_their_trino_names() {
        for (n, want) in [
            ("bigint", "long"),
            ("decimal(38,10)", "decimal(38,10)"),
            ("timestamp(6) with time zone", "timestamptz"),
            ("varbinary", "binary"),
        ] {
            assert_eq!(type_named(n).unwrap().to_string().replace(", ", ","), want);
        }
        assert!(matches!(
            type_named("array(varchar)").unwrap(),
            Type::List(_)
        ));
        assert!(type_named("timestamp(3)").is_err());
        assert!(type_named("json").is_err());
    }

    #[test]
    fn only_a_wider_type_is_a_promotion() {
        let t = |n| type_named(n).unwrap();
        assert!(promotes(&t("integer"), &t("bigint")));
        assert!(promotes(&t("decimal(10,2)"), &t("decimal(12,2)")));
        for (a, b) in [
            ("bigint", "integer"),
            ("decimal(10,2)", "decimal(12,3)"),
            ("integer", "varchar"),
            ("timestamp(6)", "timestamp(6) with time zone"),
        ] {
            assert!(!promotes(&t(a), &t(b)), "{a} -> {b}");
        }
    }

    #[test]
    fn a_list_has_an_id_of_its_own() {
        let s = of(&[
            ("A".into(), type_named("array(bigint)").unwrap()),
            ("b".into(), type_named("bigint").unwrap()),
        ])
        .unwrap();
        assert_eq!(s.field_by_name("a").unwrap().id, 1);
        assert_eq!(s.field_by_name("b").unwrap().id, 3);
        assert!(
            of(&[
                ("A".into(), type_named("bigint").unwrap()),
                ("a".into(), type_named("bigint").unwrap())
            ])
            .is_err()
        );
    }
}
