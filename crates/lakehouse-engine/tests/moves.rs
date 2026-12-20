//! Tables from one catalog to another and back, offline: two embedded catalogs over one warehouse.

use ekos_lakehouse_engine::catalog::{Embedded, LakeCatalog};
use ekos_lakehouse_engine::config::LakeConfig;
use ekos_lakehouse_engine::moves::{Mover, State};
use ekos_lakehouse_engine::session::{Engine, columns};
use ekos_lakehouse_engine::write::{append, schema_of};
use iceberg::TableIdent;
use std::path::Path;

fn config(dir: &Path, file: &str, name: Option<&str>) -> LakeConfig {
    let name = name.map_or(String::new(), |n| format!("name = \"{n}\"\n"));
    toml::from_str(&format!(
        "[catalog]\nkind = \"embedded\"\n{name}path = \"{0}/{file}.db\"\nwarehouse = \"{0}/wh\"\n",
        dir.display()
    ))
    .unwrap()
}

fn id() -> TableIdent {
    TableIdent::from_strs(["s", "t"]).unwrap()
}

async fn add(c: &LakeConfig, n: i64) -> anyhow::Result<()> {
    let e = Engine::open(c).await?;
    let df = e.query(&format!("SELECT {n} AS n")).await?;
    if e.catalog.find(&id()).await?.is_none() {
        let schema = schema_of(&columns(&df).await?)?;
        e.catalog.create(&id(), schema, None).await?;
    }
    let t = e.catalog.load(&id()).await?;
    append(e.catalog.as_ref(), &t, df.execute_stream().await?).await?;
    Ok(())
}

async fn sum(c: &LakeConfig) -> i64 {
    let e = Engine::open(c).await.unwrap();
    let df = e.query("SELECT sum(n) FROM iceberg.s.t").await.unwrap();
    let rows = ekos_lakehouse_engine::text::rows(&df.collect().await.unwrap()).unwrap();
    rows[0][0].as_deref().unwrap().parse().unwrap()
}

#[tokio::test]
async fn a_table_goes_there_and_back_and_has_one_owner() {
    let d = tempfile::tempdir().unwrap();
    let (old, new) = (
        config(d.path(), "old", None),
        config(d.path(), "new", Some("new")),
    );
    add(&old, 1).await.unwrap();
    let m = Mover::open(&old, &new, false).await.unwrap();

    // A dry run writes to neither.
    let r = m.table("s.t", false).await.unwrap().unwrap();
    assert_eq!(r.state, State::WouldMove);
    add(&old, 2).await.unwrap();
    assert!(
        Engine::open(&new)
            .await
            .unwrap()
            .catalog
            .find(&id())
            .await
            .unwrap()
            .is_none()
    );

    let r = m.table("s.t", true).await.unwrap().unwrap();
    assert_eq!(r.state, State::Moved);
    assert!(r.snapshot_id.is_some());
    add(&new, 10).await.unwrap();
    let e = format!("{:#}", add(&old, 100).await.unwrap_err());
    assert!(
        e.contains("was moved to the catalog `new`") && e.contains("one without a name"),
        "{e}"
    );
    // The right place under the wrong name is refused too: a name is what tells them apart.
    assert!(
        add(&config(d.path(), "new", Some("other")), 100)
            .await
            .is_err()
    );
    assert_eq!((sum(&new).await, sum(&old).await), (13, 3));
    assert_eq!(
        m.table("s.t", true).await.unwrap().unwrap().state,
        State::AlreadyThere
    );

    // Back: the old catalog has a name now, or the table could not say whose it is.
    let back = config(d.path(), "old", Some("old"));
    let e = Mover::open(&new, &old, false)
        .await
        .err()
        .unwrap()
        .to_string();
    assert!(e.contains("needs a `name`"), "{e}");
    let m = Mover::open(&new, &back, false).await.unwrap();
    let r = m.table("s.t", true).await.unwrap().unwrap();
    assert_eq!((r.state, sum(&back).await), (State::Moved, 13));
    add(&back, 4).await.unwrap();
    assert!(add(&new, 100).await.is_err() && add(&old, 100).await.is_err());
}

/// Both named from the start: the stale name that a move leaves is taken over on the way back.
#[tokio::test]
async fn the_way_back_replaces_the_name_left_behind() {
    let d = tempfile::tempdir().unwrap();
    let (a, b) = (
        config(d.path(), "a", Some("a")),
        config(d.path(), "b", Some("b")),
    );
    add(&a, 1).await.unwrap();
    let there = Mover::open(&a, &b, false).await.unwrap();
    there.table("s.t", true).await.unwrap().unwrap();
    add(&b, 2).await.unwrap();
    let back = Mover::open(&b, &a, false).await.unwrap();
    assert_eq!(
        back.table("s.t", true).await.unwrap().unwrap().state,
        State::Moved
    );
    add(&a, 4).await.unwrap();
    assert_eq!(sum(&a).await, 7);
    assert!(add(&b, 8).await.is_err());
    // Not from a catalog that has only the old name.
    let third = config(d.path(), "c", Some("c"));
    let wrong = Mover::open(&b, &third, false).await.unwrap();
    let e = wrong.table("s.t", true).await.unwrap_err().to_string();
    assert!(e.contains("belongs to the catalog `a`"), "{e}");
    back.forget("s.t").await.unwrap();
    assert!(
        Engine::open(&b)
            .await
            .unwrap()
            .catalog
            .find(&id())
            .await
            .unwrap()
            .is_none()
    );
    assert_eq!(sum(&a).await, 7);
}

#[tokio::test]
async fn another_table_of_the_name_is_not_replaced_and_a_failure_gives_the_table_back() {
    let d = tempfile::tempdir().unwrap();
    let (a, b) = (
        config(d.path(), "a", None),
        config(d.path(), "b", Some("b")),
    );
    add(&a, 1).await.unwrap();
    add(&b, 5).await.unwrap();
    let m = Mover::open(&a, &b, false).await.unwrap();
    let e = m.table("s.t", true).await.unwrap_err().to_string();
    assert!(e.contains("another table of this name"), "{e}");
    assert_eq!((sum(&a).await, sum(&b).await), (1, 5));

    // Files in a directory have their place in every path, so they do not go to another storage: the
    // table was marked by then, and is the old catalog's again.
    let c = config(d.path(), "c", Some("c"));
    let m = Mover::open(&a, &c, true).await.unwrap();
    let e = m.table("s.t", true).await.unwrap_err().to_string();
    assert!(e.contains("only those at a storage service"), "{e}");
    add(&a, 2).await.unwrap();
    assert_eq!(sum(&a).await, 3);
    assert_eq!(m.table("s.nothing", true).await.unwrap(), None);
}

/// `EKOS_LAKE_TEST_PG` is an empty PostgreSQL database's URL: the same catalog, for several machines.
#[tokio::test]
async fn the_names_may_be_in_postgresql() {
    if std::env::var_os("EKOS_LAKE_TEST_PG").is_none() {
        eprintln!("skipped: set EKOS_LAKE_TEST_PG");
        return;
    }
    let d = tempfile::tempdir().unwrap();
    let text = format!(
        "[catalog]\nkind = \"embedded\"\nurl-env = \"EKOS_LAKE_TEST_PG\"\nwarehouse = \"{}/wh\"\n",
        d.path().display()
    );
    let c: LakeConfig = toml::from_str(&text).unwrap();
    let e = Engine::open(&c).await.unwrap();
    e.catalog.forget(&id()).await.unwrap();
    add(&c, 0).await.unwrap();
    // Four writers with a connection each: every row is there, so no commit was lost.
    let all = (1..=4).map(|n| {
        let c = c.clone();
        tokio::spawn(async move { add(&c, n).await })
    });
    for r in futures::future::join_all(all).await {
        r.unwrap().unwrap();
    }
    assert_eq!(sum(&c).await, 10);
    assert_eq!(e.catalog.namespaces().await.unwrap(), ["s"]);
    assert_eq!(e.catalog.tables("s").await.unwrap(), ["t"]);
    assert!(e.catalog.register(&id(), "x").await.is_err());
}

#[test]
fn the_catalog_can_be_shared_between_threads() {
    fn shared<T: Send + Sync>() {}
    shared::<Embedded>();
    shared::<Box<dyn LakeCatalog>>();
}
