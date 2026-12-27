use memoquay::{Query, Save, Store};

fn main() -> memoquay::Result<()> {
    let directory = tempfile::tempdir().map_err(|e| e.to_string())?;
    let writer = Store::isolated(directory.path())?;
    let reader = Store::isolated(directory.path())?;
    let note = writer.save(Save {
        title: "Quote review".into(),
        content: "A manager approves discounts before a quote is sent.".into(),
        project: Some("Pilot".into()),
        category: Some("decision".into()),
        occurred_on: Some("2026-02-12".into()),
        ..Default::default()
    })?;
    let page = reader.query(&Query {
        project: Some("Pilot".into()),
        query: "discount".into(),
        ..Default::default()
    })?;
    let hit = page.items.first().ok_or("Expected the saved note")?;
    let original = reader.read(&hit.slug)?;
    assert_eq!(hit.revision, note.meta.revision);
    assert!(original.content.contains("manager"));
    println!("{} · {}\n{}", hit.occurred_on, hit.title, original.content);
    Ok(())
}
