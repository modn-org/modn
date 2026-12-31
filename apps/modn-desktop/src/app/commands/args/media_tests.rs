use super::tests::strings;
use super::*;

#[test]
fn media_names_the_bucket_and_the_mod_and_refuses_other_text() {
    assert_eq!(
        strings(media("balatro", &listed("community", "lovely")).expect("valid ids")),
        ["--game", "balatro", "media", "community/balatro/lovely"]
    );
    for (game, bucket, mod_id) in [
        ("balatro", "main", "--index"),
        ("Balatro", "main", "lovely"),
        ("balatro", "main", "../x"),
        ("balatro", "--index", "lovely"),
    ] {
        let refused = media(game, &listed(bucket, mod_id));
        assert!(refused.is_err(), "{game} {bucket} {mod_id}");
    }
}

#[test]
fn a_collection_image_names_its_bucket_and_refuses_other_text() {
    assert_eq!(
        strings(collection_image("balatro", "main", "essentials").expect("valid ids")),
        [
            "--game",
            "balatro",
            "media",
            "--collection",
            "main/balatro/essentials"
        ]
    );
    for (game, bucket, collection) in [
        ("--json", "main", "essentials"),
        ("balatro", "a/b", "essentials"),
        ("balatro", "main", "--index"),
    ] {
        assert!(collection_image(game, bucket, collection).is_err());
    }
}

fn listed(bucket: &str, mod_id: &str) -> CatalogMod {
    CatalogMod {
        bucket: bucket.into(),
        mod_id: mod_id.into(),
    }
}

#[test]
fn thumbnails_name_each_mod_by_bucket_and_refuse_other_text() {
    let mods = [listed("main", "lovely"), listed("community", "lovely")];
    assert_eq!(
        strings(thumbnails("balatro", &mods).expect("valid ids")),
        [
            "--game",
            "balatro",
            "media",
            "--thumbnails",
            "main/balatro/lovely",
            "community/balatro/lovely"
        ]
    );
    let one_bad = [listed("main", "a--b"), listed("main", "lovely")];
    let args = strings(thumbnails("balatro", &one_bad).expect("one valid mod"));
    assert_eq!(args[4..], ["main/balatro/lovely"]);
    for refused in [listed("--json", "lovely"), listed("main", "a/b")] {
        assert!(thumbnails("balatro", &[refused]).is_err());
    }
    assert!(thumbnails("balatro", &[]).is_err());
    let many = vec![listed("main", "lovely"); THUMBNAIL_BATCH_LIMIT + 1];
    assert!(thumbnails("balatro", &many).is_err());
}
