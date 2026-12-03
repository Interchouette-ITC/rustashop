//! AOT Host panels needed for SSG HTML bodies.

use std::fs;
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};

use rangular_build::{build, Config, HeadComponentAdapter};

const AOT_PANELS: &[&str] = &[
    "product_card",
    "product_list",
    "product_detail",
    "cart_page",
    "discover_page",
];

fn main() {
    let manifest = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    let template_root = rustashop_template_shop_default::root();
    println!("cargo:rerun-if-changed={}", template_root.display());

    let generated = manifest.join("generated");
    fs::create_dir_all(&generated).expect("create generated");

    let stage = generated.join("aot");
    stage_panels(&stage, &template_root, AOT_PANELS);

    write_global_scss(&generated.join("global.scss"), &template_root);

    let head = template_root.join("head.html");
    println!("cargo:rerun-if-changed={}", head.display());

    build(
        Config::new("generated/aot", "generated/components.css")
            .global_scss("generated/global.scss")
            .head(head)
            .head_adapter(HeadComponentAdapter::new(
                "serenade_view::ManagedTitle",
                "serenade_view::ManagedMeta",
                "serenade_view::ManagedLink",
            )),
    );
}

fn stage_panels(stage: &Path, template_root: &Path, panels: &[&str]) {
    let _ = fs::remove_dir_all(stage);
    fs::create_dir_all(stage).unwrap_or_else(|err| {
        panic!("create {}: {err}", stage.display());
    });
    for panel in panels {
        let target = template_root.join(panel);
        let link = stage.join(panel);
        if link.exists() || link.symlink_metadata().is_ok() {
            let _ = fs::remove_file(&link);
            let _ = fs::remove_dir_all(&link);
        }
        symlink(&target, &link).unwrap_or_else(|err| {
            panic!("symlink {} -> {}: {err}", link.display(), target.display());
        });
    }
}

fn write_global_scss(path: &Path, template_root: &Path) {
    let mut css = String::from("/* Generated global SCSS for shop SSG prerender. */\n");
    for name in ["tokens", "chrome"] {
        let file = template_root.join(format!("{name}.scss"));
        let body = fs::read_to_string(&file).unwrap_or_else(|err| {
            panic!("read {}: {err}", file.display());
        });
        css.push('\n');
        css.push_str(&body);
        css.push('\n');
    }
    fs::write(path, css).unwrap_or_else(|err| {
        panic!("write {}: {err}", path.display());
    });
}
