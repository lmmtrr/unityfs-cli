mod raw;

use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::time::Duration;

use clap::Parser;
use indicatif::{ProgressBar, ProgressStyle};
use unspiv_core::env::glb::build_glb_from_paths;
use unspiv_core::export::glb::write_glbs;
use unspiv_core::export::{ExportPlan, UnityOnly, export_folder};
use unspiv_core::unity::KIND_MODEL3D;
use unspiv_core::unity::detect::UNITY_VIEW_ORDER;
use unspiv_core::workspace::{Workspace, canonical};
use unspiv_core::{CatalogEntry, FileRecord};

#[derive(Parser, Debug)]
#[command(author, version, about, long_about = None)]
struct Args {
    #[arg(value_name = "PATH")]
    inputs: Vec<String>,
    #[arg(short, long)]
    input: Option<String>,
    #[arg(short, long, default_value = "./out")]
    output: PathBuf,
    #[arg(long = "name", short = 'n', help = "Export only items whose name contains this text")]
    filter_name: Option<String>,
    #[arg(long = "type", short = 't', help = "Export only items whose kind or Unity class contains this text, e.g. live2d, image, texture2d")]
    filter_type: Option<String>,
    #[arg(long, help = "Save HDR textures as EXR")]
    hdr: bool,
    #[arg(long, help = "Leave normal, occlusion, emission and metallic maps out of GLB files")]
    no_maps: bool,
    #[arg(short, long, help = "Also dump GameObjects, Transforms, Materials, MonoBehaviours and AnimationClips as JSON")]
    metadata: bool,
    #[arg(long = "by-file", short = 'b', help = "Extract every asset of each bundle into a folder named after it, without assembling models")]
    by_file: bool,
    #[arg(long = "live2d", short = 'l', hide = true)]
    live2d: bool,
}

struct Filter {
    name: Option<String>,
    kind: Option<String>,
}

impl Filter {
    fn has_name(&self, name: &str) -> bool {
        self.name.as_ref().is_none_or(|wanted| name.to_lowercase().contains(wanted))
    }

    fn has_class(&self, class: &str) -> bool {
        self.kind.as_ref().is_none_or(|wanted| class.to_lowercase().contains(wanted))
    }

    fn wants(&self, entry: &CatalogEntry, record: &FileRecord) -> bool {
        let folder = export_folder(entry, record);
        let is_class = || match &entry.object {
            Some(object) => UNITY_VIEW_ORDER.iter().any(|(id, class, _)| *id == object.class_id && self.has_class(class)),
            None => UNITY_VIEW_ORDER.iter().any(|(_, class, media)| *media == folder && self.has_class(class)),
        };
        self.has_name(&entry.name) && (self.has_class(folder) || is_class())
    }
}

fn progress_bar(message: &'static str) -> ProgressBar {
    let bar = ProgressBar::new(0).with_message(message);
    let style = "{spinner:.green} {msg:<9} [{elapsed_precise}] [{bar:40.cyan/blue}] {pos}/{len} ({percent}%)";
    bar.set_style(ProgressStyle::with_template(style).unwrap().progress_chars("#>-"));
    bar.enable_steady_tick(Duration::from_millis(50));
    bar
}

fn report_on(bar: &ProgressBar) -> impl Fn(usize, usize) + Sync {
    move |done, total| {
        bar.set_length(total as u64);
        bar.set_position(bar.position().max(done as u64));
    }
}

fn export_items(workspace: &mut Workspace, args: &Args, filter: &Filter) -> usize {
    let records = &workspace.graph.index.records;
    let wanted: Vec<&CatalogEntry> = workspace.listed().filter(|e| filter.wants(e, &records[e.root])).collect();
    let (models, others): (Vec<&CatalogEntry>, Vec<&CatalogEntry>) = wanted.into_iter().partition(|e| e.kind == KIND_MODEL3D);
    let models: Vec<(String, String)> = models.into_iter().map(|e| (e.id.clone(), workspace.glb_name(e))).collect();
    let others: Vec<String> = others.into_iter().map(|e| e.id.clone()).collect();
    let cancel = AtomicBool::new(false);
    let mut written = 0;
    if !others.is_empty() {
        let bar = progress_bar("Assets");
        written += ExportPlan::new(workspace, &others).run(&args.output, args.hdr, &UnityOnly, &report_on(&bar), &cancel);
        bar.finish();
    }
    if !models.is_empty() {
        let bar = progress_bar("3D models");
        let mut jobs = Vec::new();
        for (id, name) in models {
            workspace.link_shapes(&id);
            match workspace.model_files(&id) {
                Ok(files) => jobs.push((name, files)),
                Err(error) => eprintln!("{}: {}", name, error),
            }
        }
        let build = |files: &unspiv_core::workspace::ModelFiles| build_glb_from_paths(&files.paths, &files.parts, !args.no_maps);
        match write_glbs(&jobs, &args.output.join(KIND_MODEL3D), &build, &report_on(&bar), &cancel) {
            Ok((count, _)) => written += count,
            Err(error) => eprintln!("{}", error),
        }
        bar.finish();
    }
    written
}

fn export_paths(paths: &[PathBuf], args: &Args, filter: &Filter) {
    let bar = progress_bar("Scanning");
    let paths: Vec<PathBuf> = paths.iter().map(|p| canonical(p).unwrap_or_else(|| p.clone())).collect();
    let opened = Workspace::open_unity(&paths, &report_on(&bar));
    bar.finish_and_clear();
    let Some((mut workspace, stats)) = opened.filter(|(workspace, _)| !workspace.graph.index.records.is_empty()) else {
        println!("No Unity files found to export.");
        return;
    };
    for record in workspace.graph.index.records.iter() {
        if let Some(error) = &record.error {
            eprintln!("{}: {}", record.path, error);
        }
    }
    let files: Vec<PathBuf> = workspace.graph.index.records.iter().map(|r| workspace.graph.index.abs_path(r)).collect();
    let mut written = if args.by_file { raw::extract_by_file(&files, &args.output, args.hdr, filter) } else { export_items(&mut workspace, args, filter) };
    if args.metadata {
        written += raw::dump_metadata(&files, &args.output.join("metadata"), args.by_file, filter);
    }
    println!("{} files written from {} Unity files to {}", written, stats.files, args.output.display());
}

fn clean_drag_drop_path(input: &str) -> &str {
    let input = input.trim();
    let quoted = ['"', '\''].iter().find_map(|&q| input.strip_prefix(q)?.strip_suffix(q));
    quoted.unwrap_or(input).trim()
}

fn run_interactive_mode(args: &Args, filter: &Filter) {
    println!("=========================================");
    println!("  Asset Tool CLI - Drag & Drop Extractor ");
    println!("=========================================");
    println!("Please drag & drop a file or folder here, then press Enter to extract.");
    println!("(Or type 'exit' or 'q' to quit)\n");
    loop {
        print!("Path: ");
        let _ = io::stdout().flush();
        let mut input = String::new();
        if io::stdin().read_line(&mut input).map_or(true, |read| read == 0) {
            break;
        }
        let path = clean_drag_drop_path(&input);
        if path.is_empty() {
            continue;
        }
        if path.eq_ignore_ascii_case("exit") || path.eq_ignore_ascii_case("q") {
            println!("Exiting...");
            break;
        }
        if !Path::new(path).exists() {
            eprintln!("Error: Path '{}' does not exist. Please try again.\n", path);
            continue;
        }
        export_paths(&[PathBuf::from(path)], args, filter);
        println!("\nReady for next input. Drag & drop another file/folder, or 'q' to quit.");
    }
}

fn main() {
    let args = Args::parse();
    let lower = |text: &Option<String>| text.as_ref().map(|t| t.to_lowercase());
    let filter = Filter { name: lower(&args.filter_name), kind: lower(&args.filter_type) };
    let mut inputs: Vec<&String> = args.inputs.iter().chain(&args.input).collect();
    inputs.dedup();
    if inputs.is_empty() {
        run_interactive_mode(&args, &filter);
        return;
    }
    let (found, missing): (Vec<PathBuf>, Vec<PathBuf>) = inputs.into_iter().map(PathBuf::from).partition(|p| p.exists());
    for path in &missing {
        eprintln!("Error: Path '{}' does not exist.", path.display());
    }
    if !found.is_empty() {
        export_paths(&found, &args, &filter);
    }
    if !missing.is_empty() {
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::{Filter, clean_drag_drop_path};
    use unspiv_core::{CatalogEntry, FileRecord};

    fn entry(kind: &str, name: &str) -> CatalogEntry {
        CatalogEntry { id: name.into(), name: name.into(), kind: kind.into(), engine: "unity".into(), root: 0, file_count: 1, missing_count: 0, category: None, parts: Vec::new(), object: None, unlisted: false, scene: None, variants: Vec::new(), piece: false, beside_model: false }
    }

    #[test]
    fn filters_match_kinds_classes_and_names() {
        let wants = |name: Option<&str>, kind: Option<&str>, entry: &CatalogEntry, record: &FileRecord| Filter { name: name.map(str::to_string), kind: kind.map(str::to_string) }.wants(entry, record);
        let image = FileRecord { engine: "unity".into(), types: vec![("Texture2D".into(), 1)], ..Default::default() };
        let (asset, model) = (entry("assets", "Fox_Body"), entry("live2d", "fox"));
        assert!(wants(None, Some("texture2d"), &asset, &image));
        assert!(wants(Some("fox"), Some("image"), &asset, &image));
        assert!(!wants(None, Some("audio"), &asset, &image));
        assert!(!wants(Some("owl"), None, &asset, &image));
        assert!(wants(None, Some("live2d"), &model, &image));
        assert!(!wants(None, Some("texture2d"), &model, &image));
    }

    #[test]
    fn dropped_paths_lose_their_quotes() {
        assert_eq!(["\"a b\"\n", " 'c' ", "d", "\""].map(clean_drag_drop_path), ["a b", "c", "d", "\""]);
    }
}
