#![cfg_attr(not(test), windows_subsystem = "windows")]

mod app;
mod canvas;
mod corrective;
mod doc;
mod layout;
mod layout_picker;
mod palette;
mod props;
mod settings;
#[cfg(test)]
mod test_support;
mod theme;
mod tpl;

use std::ffi::OsString;
use std::path::PathBuf;
use std::sync::Arc;

#[derive(Debug, PartialEq, Eq)]
enum CliAction {
    Version,
    Help,
    Run {
        screenshot: Option<PathBuf>,
        open: Option<PathBuf>,
    },
}

fn parse_cli_args(args: impl IntoIterator<Item = OsString>) -> CliAction {
    let mut screenshot: Option<PathBuf> = None;
    let mut open: Option<PathBuf> = None;
    let mut iter = args.into_iter();
    while let Some(a) = iter.next() {
        if a == "--version" || a == "-V" {
            return CliAction::Version;
        }
        if a == "--help" || a == "-h" {
            return CliAction::Help;
        }
        if a == "--screenshot" {
            screenshot = iter.next().map(PathBuf::from);
        } else {
            open = Some(PathBuf::from(a));
        }
    }
    CliAction::Run { screenshot, open }
}

#[cfg(windows)]
fn attach_parent_console_if_needed() {
    const STD_OUTPUT_HANDLE: u32 = (-11i32) as u32;
    const ATTACH_PARENT_PROCESS: u32 = u32::MAX;
    const INVALID_HANDLE_VALUE: isize = -1;

    unsafe extern "system" {
        fn GetStdHandle(n_std_handle: u32) -> isize;
        fn AttachConsole(dw_process_id: u32) -> i32;
    }

    // パイプやファイルへのリダイレクトが無いときだけ親コンソールへ接続する
    let handle = unsafe { GetStdHandle(STD_OUTPUT_HANDLE) };
    if handle == 0 || handle == INVALID_HANDLE_VALUE {
        unsafe {
            let _ = AttachConsole(ATTACH_PARENT_PROCESS);
        }
    }
}

#[cfg(not(windows))]
fn attach_parent_console_if_needed() {}

fn print_cli_message(msg: &str) {
    use std::io::Write;
    attach_parent_console_if_needed();
    let _ = writeln!(std::io::stdout(), "{msg}");
    let _ = std::io::stdout().flush();
}

fn main() -> eframe::Result<()> {
    let (screenshot, open) = match parse_cli_args(std::env::args_os().skip(1)) {
        CliAction::Version => {
            print_cli_message(&format!(
                "{} {}",
                env!("CARGO_PKG_NAME"),
                env!("CARGO_PKG_VERSION")
            ));
            return Ok(());
        }
        CliAction::Help => {
            print_cli_message(&format!(
                "{} {}\n\n使い方:\n  card-template-studio [FILE]\n  card-template-studio --screenshot <PNG> [FILE]\n  card-template-studio --version\n  card-template-studio --help",
                env!("CARGO_PKG_NAME"),
                env!("CARGO_PKG_VERSION")
            ));
            return Ok(());
        }
        CliAction::Run { screenshot, open } => (screenshot, open),
    };

    let mut viewport = egui::ViewportBuilder::default()
        .with_title(app::app_title())
        .with_inner_size([1024.0, 700.0])
        .with_min_inner_size([960.0, 600.0]);
    if let Some(icon) = load_app_icon() {
        viewport = viewport.with_icon(icon);
    }

    let options = eframe::NativeOptions {
        viewport,
        // ウィンドウの大きさ・位置・最大化は、eframe の永続化に任せる（画面外の位置の補正を含む）。
        // 確認用の画面（--screenshot）は、利用者の保存済みの位置を書き換えない
        persist_window: screenshot.is_none(),
        ..Default::default()
    };
    // 名前は、eframe の保存先（%APPDATA%\<名前>\data\app.ron）になる。設定ファイルと同じフォルダに揃える
    eframe::run_native(
        settings::APP_DIR,
        options,
        Box::new(move |cc| {
            install_fonts(&cc.egui_ctx);
            Ok(Box::new(app::StudioApp::new(
                &cc.egui_ctx,
                open,
                screenshot,
                Box::new(settings::FileStore::in_app_data()),
            )))
        }),
    )
}

/// Windows に入っている日本語フォントを読み込む（フォント自体は同梱しない）。
/// カード上の文字は TPL のフォント名に近い書体で描く。
fn install_fonts(ctx: &egui::Context) {
    let dir = std::env::var_os("WINDIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\Windows"))
        .join("Fonts");
    let mut fonts = egui::FontDefinitions::default();
    let mut load = |key: &str, file: &str, index: u32| -> bool {
        match std::fs::read(dir.join(file)) {
            Ok(bytes) => {
                fonts.font_data.insert(
                    key.to_owned(),
                    Arc::new(egui::FontData::from_blob(Arc::new(bytes), index)),
                );
                true
            }
            Err(_) => false,
        }
    };
    let ui_font = if load("ui", "YuGothM.ttc", 0)
        || load("ui", "meiryo.ttc", 0)
        || load("ui", "msgothic.ttc", 0)
    {
        Some("ui")
    } else {
        None
    };
    // ＭＳ ゴシック・ＭＳ 明朝（msgothic.ttc / msmincho.ttc）は egui の描画で字形が出ないため、
    // 画面表示だけ游ゴシック・游明朝で代用する（TPL に保存するフォント名は変えない）。
    // メイリオは字形が出るので、そのまま使う（本体の既定のフォント）
    let faces = [
        ("meiryo", "meiryo.ttc", 0),
        ("pgothic", "YuGothM.ttc", 0),
        ("gothic", "YuGothM.ttc", 0),
        ("pmincho", "yumin.ttf", 0),
        ("mincho", "yumin.ttf", 0),
    ];
    let mut loaded = Vec::new();
    for (key, file, index) in faces {
        if load(key, file, index) {
            loaded.push(key);
        }
    }
    if let Some(ui) = ui_font {
        for family in [egui::FontFamily::Proportional, egui::FontFamily::Monospace] {
            fonts
                .families
                .entry(family)
                .or_default()
                .insert(0, ui.to_owned());
        }
    }
    for key in ["meiryo", "pgothic", "gothic", "pmincho", "mincho"] {
        let mut list = Vec::new();
        if loaded.contains(&key) {
            list.push(key.to_owned());
        }
        if let Some(ui) = ui_font {
            list.push(ui.to_owned());
        }
        list.extend(
            fonts
                .families
                .get(&egui::FontFamily::Proportional)
                .cloned()
                .unwrap_or_default(),
        );
        fonts
            .families
            .insert(egui::FontFamily::Name(key.into()), list);
    }
    ctx.set_fonts(fonts);
}

/// アプリアイコンを読み込む
fn load_app_icon() -> Option<egui::IconData> {
    const ICON_BYTES: &[u8] = include_bytes!("../assets/icon.png");
    match image::load_from_memory(ICON_BYTES) {
        Ok(image) => {
            let rgba = image.to_rgba8();
            let (width, height) = rgba.dimensions();
            Some(egui::IconData {
                rgba: rgba.into_raw(),
                width,
                height,
            })
        }
        Err(_) => None,
    }
}

#[cfg(test)]
mod font_tests {
    use super::*;

    /// Windows のフォントに頼ると、四角になったり端末で変わったりする記号は、同梱のフォントで描く
    #[test]
    fn symbol_icons_are_drawn_with_bundled_fonts() {
        let ctx = egui::Context::default();
        install_fonts(&ctx);
        ctx.run_ui(Default::default(), |_| {})
            .textures_delta
            .clear();
        ctx.fonts_mut(|fonts| {
            for icon in ['⬉', '☰', '🖼', '🗺', '💾', '📂', '🔒'] {
                assert!(
                    fonts.has_glyph(&egui::FontId::proportional(14.0), icon),
                    "同梱のフォントに {icon} が無い"
                );
            }
        });
    }
}

#[cfg(test)]
mod cli_tests {
    use super::*;

    #[test]
    fn parse_cli_args_handles_version_help_screenshot_and_file() {
        let cases: &[(&[&str], CliAction)] = &[
            (
                &[],
                CliAction::Run {
                    screenshot: None,
                    open: None,
                },
            ),
            (&["--version"], CliAction::Version),
            (&["-V"], CliAction::Version),
            (&["--help"], CliAction::Help),
            (&["-h"], CliAction::Help),
            (
                &["--screenshot", "out.png", "sample.TPL"],
                CliAction::Run {
                    screenshot: Some(PathBuf::from("out.png")),
                    open: Some(PathBuf::from("sample.TPL")),
                },
            ),
            (
                &["sample.TPL"],
                CliAction::Run {
                    screenshot: None,
                    open: Some(PathBuf::from("sample.TPL")),
                },
            ),
        ];
        for (input, expected) in cases {
            let actual = parse_cli_args(input.iter().map(OsString::from));
            assert_eq!(&actual, expected, "args = {input:?}");
        }
    }
}
