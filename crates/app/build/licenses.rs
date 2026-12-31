//! Writes the licenses of everything that ends up in the app and in the command line, so that both can be shared.
//! It is made at each build from the components that are really used, so nothing can be forgotten.

use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::process::Command;
use std::{env, fs};

use serde_json::Value;

/// For the components that only name their license.
const USUAL: [(&str, &str); 4] = [
    ("MIT", include_str!("licenses/MIT.txt")),
    ("BSD-3-Clause", include_str!("licenses/BSD-3-Clause.txt")),
    ("Apache-2.0", include_str!("licenses/Apache-2.0.txt")),
    ("MPL-2.0", include_str!("licenses/MPL-2.0.txt")),
];

struct Component {
    /// With its version.
    name: String,
    license: String,
    texts: Vec<String>,
}

/// `root` is the folder of the whole project.
pub fn write(root: &Path, output: &Path) {
    let read = |name: &str| fs::read_to_string(root.join(name)).unwrap();
    let mut components = components();
    components.push(Component {
        name: "Rust standard library".into(),
        license: "MIT OR Apache-2.0".into(),
        texts: vec![
            USUAL[0]
                .1
                .replace("<authors>", "the Rust Project contributors"),
        ],
    });
    components.sort_by_key(|component| component.name.to_lowercase());

    // Many of them have the same text. The first one is ours.
    let mut texts = vec![(read("LICENSE"), vec!["SleekTwin".to_string()])];
    let mut known = HashMap::new();
    let mut list = String::new();
    for Component {
        name,
        license,
        texts: own,
    } in components
    {
        let mut places = Vec::new();
        for text in own {
            let words = text.split_whitespace().collect::<Vec<_>>().join(" ");
            let place = *known.entry(words).or_insert_with(|| {
                texts.push((text, Vec::new()));
                texts.len() - 1
            });
            texts[place].1.push(name.clone());
            places.push(format!("[{}]", place + 1));
        }
        list += &format!("{name}: {license} {}\n", places.join(" "));
    }

    let line = "=".repeat(100);
    let mut all = format!(
        "{}\nThe text of this license is [1] below.\n\n{line}\n\nSleekTwin is made with the work of many others. Here \
         are the components that it uses, with their\nlicenses. The numbers lead to the texts below.\n\nTheir \
         source code is on https://crates.io, except for the Rust standard library, which is on\n\
         https://github.com/rust-lang/rust.\n\n{list}",
        read("NOTICE")
    );
    for (i, (text, names)) in texts.iter().enumerate() {
        let names = names.join(", ");
        let text = text.trim_matches('\n').trim_end();
        all += &format!("\n{line}\n[{}] {names}\n{line}\n\n{text}\n", i + 1);
    }
    fs::write(output, all).unwrap();
}

/// What the two programs are made with, for the system of this build.
fn components() -> Vec<Component> {
    println!("cargo:rerun-if-changed=../../Cargo.lock");
    let target = env::var("TARGET").unwrap();
    // The other command also lists what is only there for the tests.
    let tree = cargo(&[
        "tree",
        "--package=sleektwin",
        "--package=sleektwin-cli",
        "--edges=normal",
        "--prefix=none",
        "--format={p}",
        "--target",
        &target,
    ]);
    let used: HashSet<(&str, &str)> = tree
        .lines()
        .filter_map(|line| {
            let mut words = line.split_whitespace();
            Some((words.next()?, words.next()?.strip_prefix('v')?))
        })
        .collect();
    let metadata = cargo(&[
        "metadata",
        "--format-version=1",
        "--filter-platform",
        &target,
    ]);
    let metadata: Value = serde_json::from_str(&metadata).unwrap();
    let packages = metadata["packages"].as_array().unwrap().iter();
    let components = packages.filter_map(|package| {
        let text = |key: &str| package[key].as_str();
        let (name, version) = (text("name")?, text("version")?);
        // Ours come from nowhere else.
        text("source")?;
        if !used.contains(&(name, version)) {
            return None;
        }
        let license = match text("license") {
            Some(license) => license.replace(" / ", "/").replace('/', " OR "),
            None => "its own license".into(),
        };
        let folder = Path::new(text("manifest_path")?).parent()?;
        let mut texts = texts(folder, text("license_file"), &license);
        if texts.is_empty() {
            let usual = USUAL.iter().find(|(id, _)| license.contains(id));
            let (_, text) = usual.unwrap_or_else(|| panic!("the license of {name} is not known"));
            texts.push(text.replace("<authors>", &authors(package, name)));
        }
        Some(Component {
            texts,
            name: format!("{name} {version}"),
            license,
        })
    });
    let components: Vec<Component> = components.collect();
    assert!(components.len() > 100, "only {}", components.len());
    components
}

/// Without their addresses.
fn authors(package: &Value, name: &str) -> String {
    let authors = package["authors"].as_array().unwrap().iter();
    let names = authors.filter_map(|author| Some(author.as_str()?.split('<').next()?.trim()));
    let names: Vec<&str> = names.filter(|name| !name.is_empty()).collect();
    match names.is_empty() {
        true => format!("the authors of {name}"),
        false => names.join(", "),
    }
}

/// The texts that come with a component. `own` is the one that it names, which can have any name.
fn texts(folder: &Path, own: Option<&str>, license: &str) -> Vec<String> {
    let starts = [
        "license",
        "licence",
        "copying",
        "copyright",
        "notice",
        "unlicense",
    ];
    let mut paths: Vec<_> = fs::read_dir(folder)
        .unwrap()
        .filter_map(|entry| {
            let path = entry.unwrap().path();
            let name = path.file_name()?.to_string_lossy().to_lowercase();
            // Some have a program with such a name.
            let is_text = !name.ends_with(".rs") && path.is_file();
            (is_text && starts.iter().any(|start| name.starts_with(start))).then_some(path)
        })
        .collect();
    paths.extend(own.map(|own| folder.join(own)));
    paths.sort();
    paths.dedup();
    let read = |path| String::from_utf8_lossy(&fs::read(path).unwrap()).replace("\r\n", "\n");
    let mut texts: Vec<String> = paths.iter().map(read).collect();
    texts.retain(|text| !text.trim().is_empty());
    // One of the two is enough, and this one is much shorter.
    let is_mit = |text: &String| text.contains("Permission is hereby granted, free of charge");
    if license.contains(" OR ") && texts.iter().any(is_mit) {
        texts.retain(|text| {
            let start = text.trim_start();
            !(start.starts_with("Apache License") || start.starts_with("Version 2.0, January 2004"))
        });
    }
    texts
}

fn cargo(words: &[&str]) -> String {
    let done = Command::new(env::var_os("CARGO").unwrap())
        .args(words)
        .arg("--locked")
        .output()
        .unwrap();
    let error = String::from_utf8_lossy(&done.stderr);
    assert!(done.status.success(), "{error}");
    String::from_utf8(done.stdout).unwrap()
}
