use anyhow::Result;
use clap::{Parser, Subcommand};
use std::path::PathBuf;
use swb_catalog::Catalog;

#[derive(Parser)]
#[command(name = "swb", about = "Stormworks build suite")]
struct Cli {
    /// Catalog file (default: $SWB_CATALOG or catalog/catalog.json found upwards)
    #[arg(long, global = true)]
    catalog: Option<PathBuf>,
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Compile SWBL to game XML: <out>/vehicles/<name>.xml, <out>/microprocessors/<name>.xml
    Build {
        file: PathBuf,
        #[arg(short, long, default_value = "out")]
        out: PathBuf,
    },
    /// Turn a vehicle XML file into SWBL (microcontrollers are written next to it as XML)
    Decompile {
        file: PathBuf,
        #[arg(short, long)]
        out: Option<PathBuf>,
    },
    /// Compile SWBL and report problems without writing files
    Check { file: PathBuf },
    /// Summarise a vehicle XML file and check its wiring against the catalog
    Inspect {
        file: PathBuf,
        /// Also list every resolved wire
        #[arg(long)]
        wires: bool,
    },
    /// Part catalog
    Catalog {
        #[command(subcommand)]
        cmd: CatalogCmd,
    },
}

#[derive(Subcommand)]
enum CatalogCmd {
    /// Build the catalog once from a game install (or its rom/data/definitions folder)
    Import {
        game_dir: PathBuf,
        #[arg(short, long, default_value = "catalog/catalog.json")]
        out: PathBuf,
    },
    /// Learn part properties from saved vehicles (files or folders), updating the catalog
    Learn { paths: Vec<PathBuf> },
    /// Search parts by id, title or tag
    Search { query: String },
    /// Show one part: size, mass, logic nodes
    Show { id: String },
}

fn load_catalog(p: &Option<PathBuf>) -> Result<Catalog> {
    match p {
        Some(p) => Catalog::load(p),
        None => Catalog::load_default(),
    }
}

fn main() -> Result<()> {
    let cli = Cli::parse();
    match cli.cmd {
        Cmd::Build { file, out } => {
            let cat = load_catalog(&cli.catalog)?;
            let o = compile(&file, &cat)?;
            for (name, v) in &o.vehicles {
                let p = out.join("vehicles").join(format!("{}.xml", safe_name(name)));
                std::fs::create_dir_all(p.parent().unwrap())?;
                std::fs::write(&p, v.to_xml())?;
                println!("vehicle {name}: {} parts, {} bodies, {} wires -> {}", v.component_count(), v.bodies.len(), v.links.len(), p.display());
            }
            for (name, m) in &o.microcontrollers {
                let p = out.join("microprocessors").join(format!("{}.xml", safe_name(name)));
                std::fs::create_dir_all(p.parent().unwrap())?;
                std::fs::write(&p, m.to_xml())?;
                println!("microcontroller {name}: {} components -> {}", m.components.len() + m.bridges.len(), p.display());
            }
        }
        Cmd::Inspect { file, wires } => {
            let cat = load_catalog(&cli.catalog)?;
            let v = swb_vehicle::Vehicle::load(&file)?;
            let mut counts: std::collections::BTreeMap<&str, usize> = Default::default();
            let mut mass = 0.0;
            for (_, c) in v.components() {
                *counts.entry(c.part.as_str()).or_default() += 1;
                mass += cat.part(&c.part).map(|p| p.mass).unwrap_or(0.0);
            }
            println!("{}: {} parts on {} bodies, mass {mass}", file.display(), v.component_count(), v.bodies.len());
            for (k, n) in &counts {
                let title = cat.part(k).map(|p| p.title.as_str()).unwrap_or("UNKNOWN PART");
                println!("  {n:5} x {k} ({title})");
            }
            for (_, c) in v.components() {
                if let Some(m) = &c.microcontroller {
                    println!("  microcontroller \"{}\" {}x{}: {} components, ports: {}", m.name, m.width, m.length, m.components.len(),
                        m.nodes.iter().map(|n| format!("{} {} {}", if n.input { "in" } else { "out" }, n.ty.name(), n.label)).collect::<Vec<_>>().join(", "));
                }
            }
            let (ok, bad) = v.resolve_links(&cat);
            println!("wires: {} resolved, {} unresolved", ok.len(), bad.len());
            for b in &bad {
                println!("  ! {b}");
            }
            if wires {
                for l in &ok {
                    let name = |r: swb_vehicle::NodeRef| {
                        let c = v.component(r.comp);
                        let label = c.microcontroller.as_ref().map(|m| m.nodes[r.node].label.clone())
                            .or_else(|| cat.part(&c.part).map(|p| p.nodes[r.node].label.clone())).unwrap_or_default();
                        format!("{}@{:?}.{}", c.part, c.vp, label)
                    };
                    println!("  {:9} {} -- {}", l.ty.name(), name(l.a), name(l.b));
                }
            }
        }
        Cmd::Decompile { file, out } => {
            let cat = load_catalog(&cli.catalog)?;
            let v = swb_vehicle::Vehicle::load(&file)?;
            let name = file.file_stem().unwrap().to_string_lossy().to_string();
            let d = swbl::decompile::decompile(&v, &cat, &name);
            let out = out.unwrap_or_else(|| file.with_extension("swbl"));
            let dir = out.parent().unwrap_or(std::path::Path::new("."));
            std::fs::create_dir_all(dir)?;
            for (f, xml) in &d.microcontrollers {
                std::fs::write(dir.join(f), xml)?;
            }
            std::fs::write(&out, &d.source)?;
            for n in &d.notes {
                eprintln!("note: {n}");
            }
            println!("{} -> {} ({} lines, {} microcontrollers)", file.display(), out.display(), d.source.lines().count(), d.microcontrollers.len());
        }
        Cmd::Check { file } => {
            let cat = load_catalog(&cli.catalog)?;
            let o = compile(&file, &cat)?;
            println!("ok: {} vehicles, {} microcontrollers", o.vehicles.len(), o.microcontrollers.len());
        }
        Cmd::Catalog { cmd } => match cmd {
            CatalogCmd::Import { game_dir, out } => {
                let c = swb_catalog::import(&game_dir)?;
                c.save(&out)?;
                println!("{} parts, {} constants -> {}", c.parts.len(), c.constants.len(), out.display());
            }
            CatalogCmd::Learn { paths } => {
                let path = cli.catalog.clone().unwrap_or_else(Catalog::default_path);
                let mut c = Catalog::load(&path)?;
                let mut files = vec![];
                for p in &paths {
                    collect_xml(p, &mut files);
                }
                let vehicles: Vec<_> = files.iter().filter_map(|f| swb_vehicle::Vehicle::load(f).ok()).collect();
                let n = swb_vehicle::learn::learn_props(&mut c, &vehicles);
                c.save(&path)?;
                println!("learned properties for {n} parts from {} vehicles -> {}", vehicles.len(), path.display());
            }
            CatalogCmd::Search { query } => {
                let c = load_catalog(&cli.catalog)?;
                for p in c.search(&query) {
                    println!("{:32} {}", p.id, p.title);
                }
            }
            CatalogCmd::Show { id } => {
                let c = load_catalog(&cli.catalog)?;
                let p = c.part(&id).ok_or_else(|| anyhow::anyhow!("no part `{id}`"))?;
                println!("{} — {}\n  {}", p.id, p.title, p.short_description);
                println!("  mass {}  voxels {}  bounds {:?}..{:?}", p.mass, p.voxels.len(), p.voxel_min, p.voxel_max);
                if let Some(ch) = &p.child {
                    println!("  child part {} at {:?}", ch.part, ch.voxel_location);
                }
                for (k, sp) in &p.props {
                    println!("  prop {k} ({:?}) default {:?}", sp.kind, sp.default.as_deref().or(sp.template.as_deref()).unwrap_or(""));
                }
                for n in &p.nodes {
                    println!(
                        "  {:>3} {:9} {:24} at {:?} face {}",
                        if n.input { "in" } else { "out" },
                        n.ty.name(),
                        n.label,
                        n.pos,
                        n.orientation
                    );
                }
            }
        },
    }
    Ok(())
}

fn collect_xml(p: &std::path::Path, out: &mut Vec<PathBuf>) {
    if p.is_dir() {
        if let Ok(rd) = std::fs::read_dir(p) {
            for e in rd.flatten() {
                collect_xml(&e.path(), out);
            }
        }
    } else if p.extension().is_some_and(|x| x == "xml") {
        out.push(p.to_path_buf());
    }
}

fn compile(file: &std::path::Path, cat: &Catalog) -> Result<swbl::Output> {
    match swbl::compile_file(file, cat) {
        Ok(o) => {
            for w in &o.warnings {
                eprintln!("{w}\n");
            }
            Ok(o)
        }
        Err(d) => {
            eprintln!("{d}");
            std::process::exit(1);
        }
    }
}

fn safe_name(n: &str) -> String {
    n.chars().map(|c| if c.is_alphanumeric() || c == '_' || c == '-' { c } else { '_' }).collect()
}
