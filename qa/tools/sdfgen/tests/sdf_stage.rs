//! Integration test of `sdfgen stage`: the committed field bank is copied into
//! a remaster root and merged into `remaster-manifest.json`, and the runtime
//! loader (`max_assets::remaster::RemasterCache`) resolves the field from that
//! single root/manifest (G3 of `docs/graphics/sdf-pipeline-design.md`).

use std::path::PathBuf;

use max_assets::remaster::RemasterCache;
use sdfgen::Layout;

fn temp_dir(tag: &str) -> PathBuf {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_nanos())
        .unwrap_or(0);
    let dir = std::env::temp_dir().join(format!(
        "max_brh_sdf_stage_{tag}_{}_{stamp}",
        std::process::id()
    ));
    std::fs::create_dir_all(&dir).expect("temp dir");
    dir
}

#[test]
fn staging_makes_the_field_resolvable_from_the_runtime_root() {
    let layout = Layout::new(sdfgen::find_root(&[]).expect("repository root"));
    let remaster = temp_dir("root");
    let summary = sdfgen::stage::run(&layout.bank(), &remaster).expect("stage");

    assert_eq!(summary.fields, 1354);
    assert_eq!(summary.manifest, remaster.join("remaster-manifest.json"));
    assert!(summary.manifest.is_file());

    let cache = RemasterCache::open(&remaster);
    let field = cache
        .resolve_field("sdf_sprite_TANK_000_x1")
        .expect("the staged field resolves through the runtime loader");

    assert_eq!((field.width(), field.height()), (44, 45));
    assert_eq!(field.distance().len(), 44 * 45);
    assert_eq!(
        cache.resolve_field("sdf_sprite_NO_SUCH_000_x1"),
        None,
        "an unknown tag still falls back per asset"
    );

    std::fs::remove_dir_all(remaster).ok();
}
