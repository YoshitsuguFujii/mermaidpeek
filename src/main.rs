use std::io::Write;
use std::process::ExitCode;

use clap::Parser;

use mermaidpeek::cli::{self, Args};
use mermaidpeek::render::{self, FontConfig, Preview};
use mermaidpeek::source::{self, Selector};
use mermaidpeek::window::{self, Mode, ViewOptions};

/// 使い方や図の指定の誤り。
const EXIT_USAGE: u8 = 2;

fn main() -> ExitCode {
    let args = Args::parse();
    match run(&args) {
        Ok(code) => code,
        Err(e) => {
            eprintln!("mermaidpeek: {e:#}");
            ExitCode::FAILURE
        }
    }
}

fn run(args: &Args) -> anyhow::Result<ExitCode> {
    let input = match cli::load_input(args, &mut std::io::stdin(), cli::stdin_is_terminal()) {
        Ok(input) => input,
        Err(e) => {
            eprintln!("mermaidpeek: {e:#}");
            return Ok(ExitCode::from(EXIT_USAGE));
        }
    };

    if args.list {
        print!("{}", source::format_list(&input.diagrams));
        std::io::stdout().flush()?;
        return Ok(if input.diagrams.is_empty() {
            ExitCode::from(EXIT_USAGE)
        } else {
            ExitCode::SUCCESS
        });
    }

    let diagram = match source::select(&input.diagrams, input.selector) {
        Ok(d) => d,
        Err(e) => {
            eprint!("mermaidpeek: {e}");
            if !e.to_string().ends_with('\n') {
                eprintln!();
            }
            return Ok(ExitCode::from(EXIT_USAGE));
        }
    };

    let fonts = render::load_fonts(&FontConfig {
        fonts: args.font.clone(),
        language: args.lang.clone(),
    })?;
    let preview = Preview::new(fonts, args.check)?;
    // ウィンドウを出す前に描き終える。描けない図ではウィンドウも Dock アイコンも出さない。
    let raster = preview.render_raster(&diagram.source, args.scale)?;

    if args.check {
        let (w, h) = raster.logical_size();
        println!(
            "ok\t{}\t{}-{}\t{}\t{:.0}x{:.0}",
            diagram.index,
            diagram.start_line,
            diagram.end_line,
            diagram.summary(),
            w,
            h
        );
        return Ok(ExitCode::SUCCESS);
    }

    let title = args.title.clone().unwrap_or_else(|| {
        let mut t = format!("{} — {}", input.label(), diagram.summary());
        if input.diagrams.len() > 1 || input.selector != Selector::Only {
            t.push_str(&format!(" (#{}, line {})", diagram.index, diagram.start_line));
        }
        t
    });
    let mode = if args.transient { Mode::Transient } else { Mode::Normal };
    let source = diagram.source.clone();
    let rerender: window::Rerender = Box::new(move |scale| preview.render_raster(&source, scale));
    window::run(raster, rerender, ViewOptions { mode, title })?;
    Ok(ExitCode::SUCCESS)
}
