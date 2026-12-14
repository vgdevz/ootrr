mod actors;
mod air;
mod age;
mod api;
mod args;
mod attach;
mod ask;
mod audit;
mod audit_facts;
#[cfg(test)]
mod audit_probe;
mod bin;
mod body;
mod boxes;
mod check_actor;
mod cli;
mod cross;
mod cut;
mod deps;
mod diff;
mod drops;
mod editor;
mod enemies;
mod export;
mod eventflow;
mod files;
mod fills;
mod flags;
mod graph;
mod gs;
mod gs_map;
mod help;
mod land;
mod library;
mod links;
mod live;
mod logic_edit;
mod maps;
mod mat;
mod mesh;
mod mods;
mod movers;
mod moving;
mod names;
mod need;
mod opts;
mod origin;
#[cfg(test)]
mod oracle;
mod page;
mod pit;
mod copy_age;
mod place;
mod gates;
mod placements;
mod ray;
mod recolor;
mod records;
mod reshuffle;
mod respot;
mod rules;
mod search;
mod seeds;
mod seek;
mod serve;
mod shape;
mod show;
mod silver_live;
mod silver_rooms;
mod solid;
mod spots;
mod surf;
mod tables;
mod tag;
mod target;
mod tile;
mod told;
mod tree;
mod version_flag;
mod versions;
mod warp;
mod water;
mod words;
mod world_logic;
mod zone;

use std::net::TcpListener;
use std::process::ExitCode;
use std::sync::Arc;

use ootrr_core::error::Res;

use crate::api::Api;
use crate::args::Args;

fn run(a: &Args) -> Res<()> {
    let tools: Option<std::path::PathBuf> = a.playtest.clone().or_else(|| std::env::var_os(warp::ENV).filter(|v| !v.is_empty()).map(std::path::PathBuf::from));
    let api: Api = Api::new(!a.stdio, !a.stdio && !a.no_live).with_tools(tools).with_modkit(a.modkit.clone()).with_data_dir(a.data.clone()).with_gs_data(a.gs_data.clone()).with_export_to(a.export_to.clone());
    if let Some(g) = &a.game
        && let Err(e) = api.open(g, a.update.as_deref(), &a.mods)
    {
        if !a.stdio {
            return Err(e);
        }
        api.note(&e.to_string());
    }
    if a.stdio {
        let token: String = std::env::var(serve::TOKEN_ENV).unwrap_or_default();
        return serve::stdio(std::io::stdin().lock(), &mut std::io::stdout().lock(), &api, &token);
    }
    let l: TcpListener = serve::listen(a.port)?;
    let url: String = format!("http://127.0.0.1:{}/", l.local_addr()?.port());
    println!("{url}");
    if !a.quiet {
        ootrr_web::opener::browser(&url);
    }
    serve::run(l, Arc::new(api))
}

fn main() -> ExitCode {
    let v: Vec<String> = std::env::args().skip(1).collect();
    if opts::is_command(&v) {
        return cli::run(&v);
    }
    let done: Res<()> = Args::parse(v.into_iter()).and_then(|a| run(&a));
    match done {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}
