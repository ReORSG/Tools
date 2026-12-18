//! Native filesystem and ZIP adapter for the shared public data plan.
use crate::{dictionary, other_documents};
use std::{
    collections::BTreeMap,
    fs,
    io::{Read, Write},
    path::Path,
};
use tools_core::{
    public_data::{self, Options, Plan},
    quest, tool_catalog,
};
use tools_platform::{path, read, write};
use zip::{CompressionMethod, ZipArchive, ZipWriter, write::SimpleFileOptions};

fn load(
    root: &Path,
    input: &mut BTreeMap<String, Vec<u8>>,
    relative: &str,
    limit: usize,
    optional: bool,
) -> Result<(), String> {
    let file = path::resolve(root, relative, false).map_err(|e| e.to_string())?;
    if optional && !file.exists() {
        return Ok(());
    }
    let bytes = read::read_at(root, relative, limit).map_err(|e| format!("{relative}: {e}"))?;
    input.insert(relative.to_owned(), bytes);
    Ok(())
}

fn inputs(root: &Path, options: &Options) -> Result<BTreeMap<String, Vec<u8>>, String> {
    let mut input = BTreeMap::new();
    for kind in ["skill", "ability", "tactics", "offline_item", "character"] {
        load(
            root,
            &mut input,
            &tool_catalog::default_master_path(kind)?,
            if kind == "character" {
                tools_core::csv::MAX_BYTES
            } else {
                tools_core::masters::MAX_BYTES
            },
            false,
        )?;
    }
    load(
        root,
        &mut input,
        "out/data/formation/formation.csv",
        read::MAX_READ,
        false,
    )?;
    for kind in ["character", "skill"] {
        load(
            root,
            &mut input,
            &format!("out/data/{kind}/{kind}_quest_display.json"),
            quest::MAX_BYTES,
            true,
        )?;
    }
    if options.include_gacha {
        for kind in ["rare", "normal"] {
            load(
                root,
                &mut input,
                &tool_catalog::gacha_path(kind, 0)?,
                tools_core::gacha::MAX_TABLE_BYTES,
                false,
            )?;
        }
    }
    if options.include_quests {
        let folder = path::resolve(root, "out/quest", false).map_err(|e| e.to_string())?;
        for entry in fs::read_dir(folder).map_err(|e| e.to_string())? {
            let entry = entry.map_err(|e| e.to_string())?;
            let name = entry.file_name();
            let name = name.to_str().ok_or("Non-UTF8 Quest filename")?;
            if name.ends_with(".json") {
                load(
                    root,
                    &mut input,
                    &format!("out/quest/{name}"),
                    quest::MAX_BYTES,
                    false,
                )?;
            }
        }
        load(
            root,
            &mut input,
            other_documents::ROUTES,
            quest::MAX_BYTES,
            true,
        )?;
        if let Some(raw) = input.get(other_documents::ROUTES) {
            let routes = tools_core::quest_routes::parse(raw)?;
            if routes
                .as_object()
                .is_some_and(|entries| !entries.is_empty())
            {
                load(
                    root,
                    &mut input,
                    other_documents::ROUTE_SCENE,
                    read::MAX_READ,
                    false,
                )?;
                other_documents::validate_route_scene(
                    &input[other_documents::ROUTE_SCENE],
                    &routes,
                )?;
            }
        }
    }
    Ok(input)
}

pub fn plan(root: &Path, options: &Options) -> Result<Plan, String> {
    let input = inputs(root, options)?;
    let assets = if options.include_dictionaries {
        dictionary::metadata(root)?
    } else {
        Vec::new()
    };
    let plan = public_data::collect(&input, options, &assets, true)?;
    let current = plan
        .sources
        .keys()
        .map(|file| {
            Ok((
                file.clone(),
                read::hash_at(root, file).map_err(|e| format!("{file}: {e}"))?,
            ))
        })
        .collect::<Result<BTreeMap<_, _>, String>>()?;
    public_data::check_revisions(&plan, &current)?;
    Ok(plan)
}

fn write_archive(file: &mut fs::File, plan: &Plan) -> Result<(), String> {
    let mut archive = ZipWriter::new(&mut *file);
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    for (name, bytes) in &plan.outputs {
        archive
            .start_file(name, options)
            .map_err(|e| e.to_string())?;
        archive.write_all(bytes).map_err(|e| e.to_string())?;
    }
    archive.finish().map_err(|e| e.to_string())?;
    file.sync_all().map_err(|e| e.to_string())?;
    let mut archive = ZipArchive::new(file).map_err(|e| e.to_string())?;
    if archive.len() != plan.outputs.len() {
        return Err("ZIP entry count mismatch".into());
    }
    for (name, expected) in &plan.outputs {
        let entry = archive.by_name(name).map_err(|e| e.to_string())?;
        let mut bytes = Vec::new();
        entry
            .take(expected.len() as u64 + 1)
            .read_to_end(&mut bytes)
            .map_err(|e| e.to_string())?;
        if bytes != *expected {
            return Err(format!("ZIP verification failed: {name}"));
        }
    }
    Ok(())
}

pub fn export(root: &Path, destination: &Path, options: &Options) -> Result<usize, String> {
    if !destination
        .extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| ext.eq_ignore_ascii_case("zip"))
    {
        return Err("Select a new ZIP file".into());
    }
    let plan = plan(root, options)?;
    write::publish_new_file(destination, |file| {
        write_archive(file, &plan).map_err(std::io::Error::other)
    })
    .map_err(|e| e.to_string())?;
    Ok(plan.outputs.len())
}

pub fn export_command(mut args: impl Iterator<Item = std::ffi::OsString>) -> Result<usize, String> {
    let root = args.next().ok_or("Missing workspace path")?;
    let destination = args.next().ok_or("Missing destination ZIP")?;
    let mut options = Options::default();
    for arg in args {
        match arg.to_str() {
            Some("--include-quests") => options.include_quests = true,
            Some("--include-gacha") => options.include_gacha = true,
            Some("--include-dictionaries") => options.include_dictionaries = true,
            _ => return Err("Unknown public export option".into()),
        }
    }
    export(Path::new(&root), Path::new(&destination), &options)
}
