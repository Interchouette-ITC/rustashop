//! Stage Host-dialect panels and compile them with `rangular-build`.

use std::fs;
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};

use rangular_build::{Config, HeadComponentAdapter, build};

const AOT_PANELS: &[&str] = &[
    "orders_page",
    "products_page",
    "agents_page",
    "sandbox_page",
];

const STYLE_ONLY_PANELS: &[&str] = &["admin_shell"];

fn main() {
    let manifest = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    let template_root = rustashop_template_admin_default::root();
    println!("cargo:rerun-if-changed={}", template_root.display());

    let generated = manifest.join("generated");
    fs::create_dir_all(&generated).expect("create generated");

    let stage = generated.join("aot");
    stage_panels(&stage, &template_root, AOT_PANELS);

    write_global_scss(
        &generated.join("global.scss"),
        &template_root,
        STYLE_ONLY_PANELS,
    );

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
            panic!(
                "symlink {} -> {}: {err}",
                link.display(),
                target.display()
            );
        });
    }
}

fn write_global_scss(path: &Path, template_root: &Path, extra_panel_scss: &[&str]) {
    let mut css = String::from("/* Generated global SCSS for Leptos admin host. */\n");
    for name in ["tokens", "chrome"] {
        append_file(&mut css, &template_root.join(format!("{name}.scss")));
    }
    for panel in extra_panel_scss {
        append_file(
            &mut css,
            &rustashop_template_admin_default::component_file(panel, "scss"),
        );
    }
    // Also fold page SCSS that ships beside AOT panels.
    for panel in AOT_PANELS {
        let scss = rustashop_template_admin_default::component_file(panel, "scss");
        if scss.is_file() {
            append_file(&mut css, &scss);
        }
    }
    fs::write(path, css).unwrap_or_else(|err| {
        panic!("write {}: {err}", path.display());
    });
}

fn append_file(out: &mut String, path: &Path) {
    let body = fs::read_to_string(path).unwrap_or_else(|err| {
        panic!("read {}: {err}", path.display());
    });
    out.push('\n');
    out.push_str(&body);
    out.push('\n');
}
