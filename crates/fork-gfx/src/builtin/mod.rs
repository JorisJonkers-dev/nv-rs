// SPDX-License-Identifier: GPL-3.0-only
//! The engine's graphics modules as data, and its built-in presets (`presets/*.toml`).
//!
//! The schemas live here, not with the code that applies them, so a program that edits the
//! settings (raul) reads them without linking the engine. The engine's side (`host::gfx`) holds a
//! test that every module here is applied and nothing else is.
//!
//! One file per module (`builtin/<module>.rs`, `post` one file per setting): its schema, its rows of
//! the graphics atlas and its tests. A new module is a new file plus one line in [`specs`] and
//! [`atlas`].

pub mod ao;
pub mod display;
pub mod light;
pub mod post;
pub mod shaders;
pub mod shadows;
pub mod textures;
pub mod water;
pub mod world;

use crate::schema::ModuleSpec;
use crate::settings::{Preset, Presets, SettingsFile};

/// The engine's modules, in the order the overlay shows them.
pub fn specs() -> Vec<&'static ModuleSpec> {
    vec![
        &ao::AO,
        &shadows::SHADOWS,
        &light::LIGHT,
        &water::WATER,
        &world::WORLD,
        &textures::TEXTURES,
        &post::POST,
        &display::DISPLAY,
        &shaders::SHADERS,
    ]
}

/// The built-in presets' files: id, label, text.
pub const PRESET_FILES: [(&str, &str, &str); 2] = [
    (
        "modern",
        "Modern",
        include_str!("../../presets/modern.toml"),
    ),
    (
        "performance",
        "Performance",
        include_str!("../../presets/performance.toml"),
    ),
];

/// `original`, then the built-in presets.
pub fn presets() -> Presets {
    Presets::new(
        PRESET_FILES
            .iter()
            .map(|(id, label, text)| Preset {
                id: id.to_string(),
                label: label.to_string(),
                file: SettingsFile::parse(text),
            })
            .collect(),
    )
    .expect("the built-in presets have distinct names")
}

/// The capabilities of the atlas that are built only in part (the catalogue's status `partial`), from
/// the modules that declare some (`pub const PARTIAL`).
pub fn partial() -> Vec<&'static str> {
    shaders::PARTIAL.to_vec()
}

/// Every module's rows of the graphics atlas (`crate::atlas::ATLAS`), in the order of [`specs`].
pub fn atlas() -> Vec<(&'static str, &'static [&'static str])> {
    let parts: Vec<&[(&str, &[&str])]> = vec![
        ao::ATLAS,
        shadows::ATLAS,
        light::ATLAS,
        water::ATLAS,
        world::ATLAS,
        textures::ATLAS,
    ];
    let post = post::ATLAS.iter().copied();
    let after: Vec<&[(&str, &[&str])]> = vec![display::ATLAS, shaders::ATLAS];
    parts
        .into_iter()
        .chain(post)
        .chain(after)
        .flat_map(|p| p.iter().copied())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::{resolve, Inputs, Place};

    #[test]
    fn the_modules_pass_the_check() {
        crate::schema::check(&specs()).unwrap();
    }

    #[test]
    fn every_preset_file_is_read_without_a_note_and_uses_only_known_settings() {
        let specs = specs();
        let presets = presets();
        for (id, ..) in PRESET_FILES {
            let p = presets.get(id).unwrap();
            assert!(p.file.notes.is_empty(), "{id}: {:?}", p.file.notes);
            let r = resolve(
                &Inputs {
                    specs: &specs,
                    presets: &presets,
                    file: None,
                    override_preset: Some(id),
                    overrides: None,
                },
                &Place::default(),
            );
            assert_eq!(r.preset, id);
            assert!(r.notes.is_empty(), "{id}: {:?}", r.notes);
            assert!(!r.is_original(), "{id} changes something");
        }
    }

    #[test]
    fn original_is_every_module_off() {
        let specs = specs();
        let presets = presets();
        let r = resolve(
            &Inputs {
                specs: &specs,
                presets: &presets,
                file: None,
                override_preset: None,
                overrides: None,
            },
            &Place::default(),
        );
        assert_eq!(r.preset, "original");
        assert!(r.is_original());
        assert!(!r.module("ao").unwrap().toggle("enabled"));
        assert!(!r.module("shadows").unwrap().toggle("enabled"));
    }

    #[test]
    fn the_presets_say_what_they_set() {
        let specs = specs();
        let presets = presets();
        let at = |id: &str| {
            resolve(
                &Inputs {
                    specs: &specs,
                    presets: &presets,
                    file: None,
                    override_preset: Some(id),
                    overrides: None,
                },
                &Place::default(),
            )
        };
        let modern = at("modern");
        let (ao, sh) = (
            modern.module("ao").unwrap(),
            modern.module("shadows").unwrap(),
        );
        assert!(ao.toggle("enabled") && sh.toggle("enabled"));
        assert_eq!(
            (ao.choice("quality"), sh.choice("quality")),
            ("medium", "medium")
        );
        let perf = at("performance");
        let (ao, sh) = (perf.module("ao").unwrap(), perf.module("shadows").unwrap());
        assert!(ao.toggle("enabled") && !sh.toggle("enabled"));
        assert_eq!(ao.choice("quality"), "low");
        // nv-rs#829: Modern forces 16x anisotropic filtering; the others keep the game's.
        assert_eq!(
            modern.module("textures").unwrap().choice("anisotropy"),
            "x16"
        );
        assert_eq!(
            perf.module("textures").unwrap().choice("anisotropy"),
            "game"
        );
        assert_eq!(
            at("original")
                .module("textures")
                .unwrap()
                .choice("anisotropy"),
            "game"
        );
        // nv-rs#830: Modern shows the frame through the dithered last step; the others keep the
        // game's 8-bit back buffers.
        assert!(modern.module("textures").unwrap().toggle("dither"));
        assert!(!perf.module("textures").unwrap().toggle("dither"));
        assert!(!at("original").module("textures").unwrap().toggle("dither"));
        // Modern shows a far view's light points by night; the others keep the game's far view.
        assert!(modern.module("light").unwrap().toggle("far_lights"));
        for preset in ["original", "performance"] {
            assert!(
                !at(preset).module("light").unwrap().toggle("far_lights"),
                "{preset}"
            );
        }
    }

    /// `docs/fork/GRAPHICS.md` lists every module's page (`docs/fork/graphics/<module>.md`, in the
    /// order of [`specs`], titled by the page's first line), and every page there is a module's.
    /// `NV_BLESS=1 cargo test -p fork-gfx the_graphics_doc_index` writes the list.
    #[test]
    fn the_graphics_doc_index_lists_every_module_s_page() {
        let docs = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/fork");
        let (open, close) = ("<!-- graphics-index -->", "<!-- end graphics-index -->");
        let mut want = format!("{open}\n");
        for m in specs() {
            let text = std::fs::read_to_string(docs.join(format!("graphics/{}.md", m.id)))
                .unwrap_or_else(|_| {
                    panic!("docs/fork/graphics/{}.md: every module has a page", m.id)
                });
            let title = text
                .lines()
                .next()
                .and_then(|l| l.strip_prefix("# "))
                .unwrap_or_else(|| panic!("graphics/{}.md starts with its title", m.id));
            want.push_str(&format!("- [{title}](graphics/{}.md)\n", m.id));
        }
        want.push_str(close);
        let ids: Vec<&str> = specs().iter().map(|m| m.id).collect();
        for e in std::fs::read_dir(docs.join("graphics")).unwrap() {
            let name = e.unwrap().file_name().to_string_lossy().to_string();
            let id = name.strip_suffix(".md").unwrap_or(&name).to_string();
            assert!(
                ids.contains(&id.as_str()),
                "graphics/{name} is no module's page"
            );
        }
        let path = docs.join("GRAPHICS.md");
        let doc = std::fs::read_to_string(&path).unwrap();
        let a = doc
            .find(open)
            .expect("GRAPHICS.md holds the index's markers");
        let b = doc
            .find(close)
            .expect("GRAPHICS.md holds the index's markers")
            + close.len();
        if doc[a..b] != want {
            if std::env::var_os("NV_BLESS").is_some() {
                std::fs::write(&path, format!("{}{want}{}", &doc[..a], &doc[b..])).unwrap();
            } else {
                panic!("GRAPHICS.md's list of module pages is stale: NV_BLESS=1 cargo test -p fork-gfx the_graphics_doc_index");
            }
        }
    }
}
