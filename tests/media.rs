use memoquay::{Import, Query, Store};
use std::fs;

fn atom(tag: &[u8; 4], body: &[u8]) -> Vec<u8> {
    let mut bytes = ((body.len() + 8) as u32).to_be_bytes().to_vec();
    bytes.extend(tag);
    bytes.extend(body);
    bytes
}

fn movie_header(duration: u32, fragmented: bool) -> Vec<u8> {
    let mut movie = [0; 100];
    movie[12..16].copy_from_slice(&1_000u32.to_be_bytes());
    movie[16..20].copy_from_slice(&duration.to_be_bytes());
    let mut track = [0; 84];
    track[3] = 3;
    track[12..16].copy_from_slice(&1u32.to_be_bytes());
    track[20..24].copy_from_slice(&duration.to_be_bytes());
    track[76..78].copy_from_slice(&320u16.to_be_bytes());
    track[80..82].copy_from_slice(&180u16.to_be_bytes());
    let mut media = [0; 24];
    media[12..16].copy_from_slice(&30_000u32.to_be_bytes());
    media[16..20].copy_from_slice(&1_200u32.to_be_bytes());
    let mut handler = [0; 25];
    handler[8..12].copy_from_slice(b"vide");
    let mdia = atom(
        b"mdia",
        &[atom(b"mdhd", &media), atom(b"hdlr", &handler)].concat(),
    );
    let trak = atom(b"trak", &[atom(b"tkhd", &track), mdia].concat());
    let mut fields = vec![atom(b"mvhd", &movie), trak];
    if fragmented {
        fields.push(atom(b"mvex", &[]));
    }
    atom(b"moov", &fields.concat())
}

#[test]
fn mp4_presentation_duration_uses_the_correct_clock() {
    let tmp = tempfile::tempdir().unwrap();
    let s = Store::profile(tmp.path().join("library")).unwrap();
    let path = tmp.path().join("timer.mp4");
    for (duration, fragmented, expected) in [
        (1200, true, Some("1.20 秒")),
        (0, false, Some("0.04 秒")),
        (0, true, None),
        (u32::MAX, true, None),
    ] {
        fs::write(&path, movie_header(duration, fragmented)).unwrap();
        let item = s
            .import(
                Import {
                    path: path.clone(),
                    ..Default::default()
                },
                &[tmp.path().into()],
            )
            .unwrap();
        let entry = s.read(&item.meta.slug).unwrap();
        assert!(entry.content.contains("320 × 180"));
        if let Some(text) = expected {
            assert!(entry.content.contains(text), "{}", entry.content);
        } else {
            assert!(!entry.content.contains(" 秒"), "{}", entry.content);
        }
    }
}

#[test]
fn changing_or_corrupt_assets_cannot_be_previewed_or_overwritten() {
    let tmp = tempfile::tempdir().unwrap();
    let inbox = tmp.path().join("inbox");
    fs::create_dir(&inbox).unwrap();
    let s = Store::isolated(tmp.path().join("data")).unwrap();
    let path = inbox.join("preview.png");
    image::RgbImage::from_pixel(16, 32, image::Rgb([0, 255, 1]))
        .save(&path)
        .unwrap();
    let import = || {
        s.import(
            Import {
                path: path.clone(),
                ..Default::default()
            },
            std::slice::from_ref(&inbox),
        )
    };
    let entry = import().unwrap();
    let asset = s.read(&entry.meta.slug).unwrap().asset_path.unwrap();
    fs::write(&asset, b"modified").unwrap();
    assert!(s.preview(&entry.meta.slug).is_err());
    assert!(import().is_err());
    assert_eq!(fs::read(&asset).unwrap(), b"modified");
    assert_eq!(s.query(&Query::default()).unwrap().items.len(), 1);
}

#[test]
fn audio_and_office_files_keep_originals_and_searchable_transcripts() {
    let tmp = tempfile::tempdir().unwrap();
    let s = Store::isolated(tmp.path().join("isolated")).unwrap();
    for (name, kind) in [
        ("meeting.wav", "audio"),
        ("slides.pptx", "document"),
        ("outline.pdf", "document"),
    ] {
        let path = tmp.path().join(name);
        fs::write(&path, b"opaque placeholder").unwrap();
        let change = s
            .import(
                Import {
                    path,
                    transcript: Some("Shared planning transcript".into()),
                    ..Default::default()
                },
                &[tmp.path().into()],
            )
            .unwrap();
        assert_eq!(change.meta.kind, kind);
        assert_eq!(change.meta.category, "reference");
        assert!(s
            .read(&change.meta.slug)
            .unwrap()
            .asset_path
            .unwrap()
            .starts_with(s.root().join(".assets")));
    }
    let search = |query: &str| {
        s.query(&Query {
            query: query.into(),
            ..Default::default()
        })
        .unwrap()
        .items
    };
    assert_eq!(search("planning").len(), 3);
    assert!(search("opaque").is_empty());
    assert!(s.context("transcript", false).unwrap().index.is_empty());
}
